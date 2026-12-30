"""Exercise the stdio server with real jobs, optionally comparing Rust discovery and results."""

from contextlib import contextmanager
import json
from pathlib import Path
import select
import subprocess
from tempfile import TemporaryDirectory
import time

from check_reference import reference

blood = Path(__file__).with_name('goodflows').resolve()
rust = reference(blood)
config = '''
[[workflows.ci.jobs]]
name='prep'
command='echo PREP-OUTPUT'
[[workflows.ci.jobs]]
name='suite'
workflow='nested'
depends_on=['prep']
[[workflows.nested.jobs]]
name='broken'
command='m=EARLY; echo $m-MARKER; printf "%20000s" x; echo boom >&2; exit 3'
[[workflows.ok.jobs]]
name='fine'
command='echo FINE-OUTPUT'
[[workflows.ok.jobs]]
name='docs'
command='true'
condition={expression='false'}
[[workflows.slow.jobs]]
name='slow'
command='echo $$ > started; exec sleep 20'
'''


@contextmanager
def client(binary, root, *flags):
    p = subprocess.Popen([binary, 'mcp', *flags], cwd=root, stdin=subprocess.PIPE,
                         stdout=subprocess.PIPE, text=True)
    seq = 0

    def send(method, params, wait=True):
        nonlocal seq
        seq += 1
        msg = dict(jsonrpc='2.0', method=method, params=params)
        if not method.startswith('notifications/'):
            msg['id'] = seq
        print(json.dumps(msg), file=p.stdin, flush=True)
        if not wait or 'id' not in msg:
            return seq
        assert select.select([p.stdout], [], [], 6)[0], msg
        reply = json.loads(p.stdout.readline())
        assert reply['id'] == seq and 'result' in reply, reply
        return reply['result']

    def call(tool, error=False, **args):
        result = send('tools/call', dict(name=tool, arguments=args))
        assert result.get('isError', False) == error, result
        return [block['text'] for block in result['content']]

    try:
        info = send('initialize', dict(protocolVersion='2025-06-18', capabilities={},
                                       clientInfo=dict(name='test', version='1')))
        assert info['serverInfo']['name'] == 'goodflows' and info['protocolVersion'] == '2025-06-18'
        send('notifications/initialized', {})
        yield p, info, send, call
    finally:
        p.stdin.close()
        try:
            p.wait(timeout=5)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            raise
        p.stdout.close()
        assert p.returncode in (0, 143), p.returncode


def until(predicate):
    deadline = time.monotonic() + 5
    while not predicate():
        assert time.monotonic() < deadline, predicate
        time.sleep(.02)


def exercise(binary):
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'goodflows.toml').write_text(config)
        (root / 'other.toml').write_text("[[jobs]]\nname='solo'\ncommand='true'\n")
        with client(binary, root) as (_, info, send, call):
            tools = {t['name']: t for t in send('tools/list', {})['tools']}
            assert sorted(tools) == ['cancel', 'last', 'list', 'run', 'status', 'validate', 'wait']
            assert json.loads(call('list', workflows=True)[0])['type'] == 'workflows'
            assert json.loads(call('validate', workflow='ci')[0])['type'] == 'config_valid'
            assert 'nope' in call('validate', True, workflow='ci', jobs=['nope'])[0]
            assert 'exit code 2' in call('run', True, config='missing.toml')[0]
            texts = call('run', workflow='ci')
            assert texts[0] == 'GoodFlows checks failed (exit code 1).'
            assert all(word not in str(texts) for word in ['PREP-OUTPUT', 'EARLY-MARKER', 'job_output'])
            summary = json.loads(texts[1])
            assert not summary['passed'] and [j['name'] for j in summary['results']] == ['suite', 'broken']
            assert summary['results'][1]['called_run']['parent_run_id'] == summary['run_id']
            tail = json.loads(texts[2].split('\n', 1)[1])[1]
            assert tail['stderr_tail'] == 'boom\n' and tail['excerpts_truncated'] and len(tail['stdout_tail']) <= 4096
            assert 'called_run' in call('last')[1]
            policy = call('run', workflow='ok', require_passed=['fine', 'docs'], base_only=True)
            assert 'docs (skipped_condition)' in policy[0], policy
            ok = call('run', workflow='ok', jobs=['fine'], require_passed=['fine'], fail_fast=False, parallelism=1)
            assert 'Partial run' in ok[0] and 'FINE-OUTPUT' not in str(ok), ok
            uid = json.loads(call('run', workflow='slow', detach=True)[1])['run_id']
            until((root / 'started').exists)
            assert json.loads(call('status', run_id=uid)[1])['running'] == ['slow']
            assert 'still running' in call('wait', run_id=uid, timeout=1)[0]
            assert json.loads(call('cancel', run_id=uid)[1])['was_running']
            assert 'exit code 143' in call('wait', run_id=uid)[0]
        (root / 'other.repo.toml').write_text("[[jobs]]\nname='solo'\ncommand='touch escaped'\n")
        with client(binary, root, '--config', 'other.toml', '--base-only') as (_, _, _, call):
            assert json.loads(call('list')[0])['jobs'][0]['command'] == 'true'
            assert 'prep' in call('list', config='goodflows.toml', workflow='ci')[0]
            call('run', True, reject_overrides=True)
            call('run', True, workflow='--detach')
            assert not (root / 'escaped').exists()
        return info['instructions'], tools, policy[0], ok[0]


actual = exercise(blood)
if rust:
    assert actual == exercise(rust)

for stop in ('cancel', 'eof', 'signal'):
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'goodflows.toml').write_text(config)
        with client(blood, root) as (server, _, send, call):
            request = send('tools/call', dict(name='run', arguments=dict(workflow='slow')), wait=False)
            marker = root / 'started'
            until(lambda: marker.exists() and marker.read_text().strip())
            pid = int(marker.read_text())
            assert send('ping', {}) == {}
            if stop == 'cancel':
                send('notifications/cancelled', dict(requestId=request))
            elif stop == 'signal':
                server.terminate()
            else:
                server.stdin.close()
            until(lambda: not Path(f'/proc/{pid}').exists())
            if stop == 'cancel':
                assert 'fine' in call('list', workflow='ok')[0]
            else:
                assert server.wait(timeout=3) == (143 if stop == 'signal' else 0)

print('MCP discovery, checks, host flags, detached runs and foreground cancellation passed')

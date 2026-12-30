"""Exercise the Blood CLI with synthetic credentials and a loopback receiver."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
import time
from uuid import uuid4

from check_reference import reference

binary = Path(__file__).with_name('goodflows').resolve()
repo = Path(__file__).resolve().parents[1]
rust = reference(binary)
requests = []
token = 'demo-auth-value'
secret = 'demo-private-value'


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        raw = self.rfile.read(int(self.headers['Content-Length']))
        body = json.loads(raw)
        requests.append((self.path, self.headers['Authorization'], raw))
        timing = 'report' in body
        if self.server.slow:
            if not timing:
                self.connection.settimeout(3)
                assert self.connection.recv(1) == b''
                return
            time.sleep(.6)
        data = dict(id=str(uuid4()), duplicate=False)
        if timing:
            data.update(report_id=body['report']['report_id'], status='complete')
        else:
            data.update(run_id=body['run_id'])
        status, delay = self.server.responses.pop(0) if self.server.responses else ((503, '120') if self.server.offline else (201, None))
        if status == 0:
            return  # Drop the connection before sending a response.
        if status == 200:
            data.update(duplicate=True)
            if self.server.wrong_id:
                data.update(run_id=str(uuid4()))
        self.send_response(status)
        if delay is not None:
            self.send_header('Retry-After', delay)
        self.end_headers()
        self.wfile.write(json.dumps({'data': data}).encode())


with TemporaryDirectory() as tmp, HTTPServer(('127.0.0.1', 0), Receiver) as server:
    root = Path(tmp)
    server.offline = True
    server.slow = False
    server.wrong_id = False
    server.responses = []
    Thread(target=server.serve_forever, daemon=True).start()
    env = dict(PATH=f'{root}:/usr/bin:/bin', HOME=tmp, PROJECT='demo', AUTH=token,
               ENDPOINT=f'http://127.0.0.1:{server.server_port}', KEY='caller')
    provider = root / 'op'
    provider.write_text(f'''#!/bin/sh
echo "$@" >> reads
test "$*" = 'read --no-newline op://ci/demo/key' || exit 1
printf %s '{secret}'
''')
    provider.chmod(0o700)
    header = dict(event='suite_started', format='test-timings/1', suite_id='demo', report_id='report-1',
                  started_at='2026-11-01T00:00:00Z', runner=dict(name='jest', version='1.0'),
                  partition=None, partition_count=None, seed=None, filters=dict(include=[], exclude=[]),
                  received_offset_us=0)
    (root / 'timings').write_text(json.dumps(header) + '\n')
    config = root / 'goodflows.toml'
    config.write_text(r"""
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
history=true
[settings]
ticket_prefixes=['ABC']
[settings.secrets]
KEY='op://dev/demo/key'
UNUSED='op://dev/demo/unused'
[environments.ci.settings.secrets]
KEY='op://ci/demo/key'
[[jobs]]
name='test'
secrets=['KEY']
condition='test "$KEY" = caller && test -z "$AUTH$GOODFLOWS_REPORT_DIR"'
reports=['test-timings']
command='''set -e
test -z "$AUTH"
test "$KEY" != caller
printf %s "${KEY%%-*}"
sleep .05
printf '%s\n' "-${KEY#*-}"
echo "$KEY" >&2
printf '{"key":"%s"}' "$KEY" > "$GOODFLOWS_OUTPUT"
if test -n "$GOODFLOWS_REPORT_DIR"; then
  cp timings "$GOODFLOWS_REPORT_DIR/report.jsonl"
  sed "s/jest/$KEY/" timings > "$GOODFLOWS_REPORT_DIR/private.jsonl"
fi'''
[[jobs]]
name='plain'
command='test "$KEY" = caller && test -z "$AUTH$GOODFLOWS_REPORT_DIR"'
[[jobs]]
name='skip'
secrets=['KEY']
condition='false'
command='exit 1'
[[workflows.other.jobs]]
name='unreachable'
secrets=['UNUSED']
command='exit 1'
""")

    def run(*args, code=0, cli=binary):
        p = subprocess.run([cli, *args, '--json'], cwd=root, env=env, capture_output=True, text=True, timeout=12)
        for value in [secret, token, 'private-slug']:
            assert value not in p.stdout + p.stderr
        assert p.returncode == code, (p.stdout, p.stderr)
        return [json.loads(line) for line in p.stdout.splitlines()]

    env['CI'] = b'private-slug\xff'
    layer = root / 'goodflows.local.toml'
    layer.write_text('invalid toml')
    run('validate')
    env['PROJECT'] = env['CI']
    invalid = run('validate', code=2)[0]
    assert invalid['code'] == 'config_invalid' and 'PROJECT' in invalid['message']
    layer.unlink()
    del env['CI']
    env['PROJECT'] = 'demo'
    subprocess.run(['git', 'init', '-q', '-b', 'fix/abc-4'], cwd=root, env=env, check=True)
    thread = 'T-12345678-0000-4000-8000-000000000002'
    subprocess.run(['git', '-c', 'user.name=Test', '-c', 'user.email=test@example.org', 'commit',
                    '--no-gpg-sign', '-q', '--allow-empty', '-m', f'Fix ABC-3\n\nAmp-Thread-ID: {thread}'],
                   cwd=root, env=env, check=True)
    for flags in [('--ticket=a,b',), ('--thread-url', 'https://example.org/?secret'), ('--ticket=x',) * 33]:
        assert run('run', *flags, code=2)[0]['code'] == 'usage'
    env.update(GITHUB_ACTIONS='true', GITHUB_EVENT_NAME='pull_request', GITHUB_RUN_ID='123456',
               GITHUB_HEAD_REF='feat/abc-5',
               GITHUB_RUN_ATTEMPT='03', GITHUB_REF='refs/pull/42/merge', RUNNER_NAME='host-1',
               GITHUB_SERVER_URL='https://GITHUB.com/', GITHUB_REPOSITORY='org/demo',
               GOODFLOWS_TICKETS='abc-1,ABC-2', GOODFLOWS_THREAD_URLS='https://example.org/thread')
    events = run('run', '--env=ci', '--log-dir=logs', '--history', '--ticket', 'ABC-1',
                 '--thread-url=https://EXAMPLE.org:443/thread')
    summary = events[-1]
    local = Path(summary['history_file']).read_text()
    assert secret not in local and token not in local
    assert not {'outputs', 'stdout_log', 'stdout_tail', 'stderr_log', 'stderr_tail'} & json.loads(local)['results'][0].keys()
    assert [r['status'] for r in summary['results']] == ['passed', 'passed', 'skipped']
    assert summary['results'][0]['outputs'] == {'key': '[redacted]'}
    for stream in ('stdout_log', 'stderr_log'):
        assert (root / summary['results'][0][stream]).read_bytes() == b'[redacted]\n'
    assert ''.join(e['data'] for e in events if e['type'] == 'job_output').count('[redacted]') == 2
    assert (root / 'reads').read_text().splitlines() == ['read --no-newline op://ci/demo/key']
    assert run('last') == [summary]
    assert events[-2]['status'] == 'pending'
    folder = Path(events[-2]['run_dir'])
    assert folder.name == summary['run_id'] and len(requests) == 2
    for (path, auth, raw), endpoint in zip(requests, ['test-reports', 'workflow-runs']):
        assert path == '/api/v1/projects/demo/' + endpoint and auth == 'Bearer ' + token
        assert secret.encode() not in raw and token.encode() not in raw
        body = json.loads(raw)
        assert body['environment'] == 'ci' and body['workflow'] == 'default'
        assert body.get('run_id', body.get('workflow_run_id')) == folder.name
    assert json.loads(requests[0][2])['report']['records'] == [header]
    saved = json.loads(local)
    assert saved['links'] == body['links'] == dict(tickets=['ABC-1', 'ABC-2', 'ABC-3', 'ABC-4', 'ABC-5'],
        threads=['https://example.org/thread', f'https://ampcode.com/threads/{thread}'])
    assert 'ci' not in saved and 'ci' not in summary
    assert body['ci'] == dict(provider='github_actions', event='pull_request', run_id='123456', attempt=3,
                              pull_request=42, runner='host-1', url='https://github.com/org/demo/actions/runs/123456')
    assert saved['host'] == body['host'] == summary['host']
    costs = body['results'][0]['commands']
    assert costs == saved['results'][0]['commands'] == summary['results'][0]['commands']
    assert [c['kind'] for c in costs] == ['condition', 'command']
    assert all(c['cpu_user_ms'] >= 0 and c['cpu_system_ms'] >= 0 for c in costs)
    assert 'outputs' not in json.loads(requests[1][2])['results'][0]
    retry = ('reports', 'upload', folder)
    snapshot = folder / 'test/pending/000.json'
    snapshot.write_bytes(requests[0][2] + b' ')
    rejected = run(*retry, code=1)
    # The private file was rejected at collection; the edited snapshot fails at replay.
    assert rejected[0]['reason'] == 'invalid_snapshot' and rejected[-1]['invalid'] == 2
    assert requests[2:] == [requests[1]], 'only the intact history record may be sent'
    requests.pop()
    server.offline = False
    snapshot.write_bytes(requests[0][2])
    for args in [('--budget=0',), ('--budget', '3601'), ('--budget=2', '--budget=1')]:
        assert run(*retry, *args, code=2)[0]['code'] == 'usage'
    assert len(requests) == 2
    server.slow = True
    start = time.monotonic()
    timed_out = run('reports', 'upload', '--budget', '1', folder, code=1)[-1]
    assert timed_out['status'] == 'pending' and timed_out['delivery'] == 'error'
    assert time.monotonic() - start < 1.5, 'run record got a fresh budget after timing upload'
    assert requests[2:] == requests[:2]
    server.slow = False
    for args in [('--budget=3600',), ()]:
        saved = run(*retry, *args, code=1)[-1]
        assert saved['invalid'] == saved['acknowledged'] == 1 and saved['run_record'] == 'acknowledged'
    assert requests[4:] == [requests[1]]
    del env['PROJECT']
    unset = run('run', '--env', 'ci')
    assert unset[-2]['reason'] == 'project_unset' and unset[-1]['delivery'] == 'error'
    assert len(requests) == 5 and [d for d in folder.parent.iterdir() if d.is_dir()] == [folder]
    missing = run('run', code=1)[0]
    assert missing['code'] == 'secret_unavailable' and missing['secret'] == 'KEY'
    env['PROJECT'] = 'demo'
    del env['AUTH']
    assert run('run', '--jobs=plain')[-1]['delivery'] == 'error' and len(requests) == 5
    env['AUTH'] = token
    env.update(GITHUB_SERVER_URL='https://example.org/path', GITHUB_RUN_ATTEMPT='9007199254740992',
               GITHUB_REF='refs/pull/0/merge', RUNNER_NAME=token, GOODFLOWS_TICKETS=token)
    server.offline = True
    pending = run('run', '--jobs=plain', '--require-passed=plain', '--require-reporting', code=1)[-1]
    assert pending['delivery'] == 'pending' and pending['success'] and pending['exit_code'] == 1
    assert run('last', code=1) == [pending]
    assert json.loads(requests[-1][2])['requirements'] == pending['requirements']
    invalid = json.loads(requests[-1][2])
    assert invalid['ci'] == dict(provider='github_actions', event='pull_request', run_id='123456')
    assert 'links' not in invalid and token.encode() not in requests[-1][2]
    env['GITHUB_ACTIONS'] = 'TRUE'
    server.offline = False
    assert run('run', '--jobs=plain', '--require-reporting')[-1]['delivery'] == 'acknowledged'
    assert 'ci' not in json.loads(requests[-1][2])

    # Delivery describes the last attempt, not whether the spool is replayable.
    env['AUTH'] = 'test key'
    for status, delivery, attempts in [(422, 'rejected', 1), (413, 'rejected', 1),
                                       (200, 'error', 1), (0, 'error', 3), (409, 'rejected', 1)]:
        requests.clear()
        server.wrong_id = status == 200
        server.responses = [(status, None)] * attempts
        events = run('run', '--jobs=plain') if status == 422 else run('run', '--jobs=plain', '--require-reporting', code=1)
        assert events[-1]['delivery'] == delivery and events[-1]['success']
        notice, = [e for e in events if e['type'] == 'run_upload_pending']
        assert notice['run_id'] == events[-1]['run_id'] and notice['http_status'] == (status or None)
        assert notice.get('terminal', False) == (status == 409)
        directory = Path(events[-2]['run_dir'])
        assert directory.parent == root / '.goodflows/reports'
        assert (directory / 'run-record.json').read_bytes() == requests[0][2]
        assert requests[0][1] == 'Bearer test key'
        assert requests == [requests[0]] * attempts
        if status == 409:
            assert events[-2]['status'] == 'rejected'
            saved = run('reports', 'upload', directory, code=1)[-1]
            assert saved['status'] == saved['delivery'] == 'rejected' and len(requests) == 1
        else:
            assert events[-2]['status'] == 'pending'
            server.wrong_id = False
            server.responses = [(200, None)]
            saved = run('reports', 'upload', directory)[-1]
            assert saved['status'] == saved['delivery'] == 'acknowledged'
            assert requests == [requests[0]] * (attempts + 1)

    env['AUTH'] = token
    server.responses = [(422, None), (201, None)]
    timing_refused = run('run', '--env=ci', '--require-reporting')
    assert timing_refused[-2]['status'] == 'rejected' and timing_refused[-1]['delivery'] == 'acknowledged'

    requests.clear()
    server.responses = [(429, '0'), (503, '0'), (201, None), (408, '0'), (201, None)]
    assert run('run', '--env=ci', '--require-reporting')[-1]['delivery'] == 'acknowledged'
    assert len(requests) == 5 and requests[0] == requests[1] == requests[2] and requests[3] == requests[4]
    assert requests[0][0].endswith('/test-reports') and requests[3][0].endswith('/workflow-runs')
    requests.clear()
    server.responses = [(408, '0'), (503, '0'), (503, '0'), (503, '0')]
    exhausted = run('run', '--env=ci', '--require-reporting', code=1)
    assert exhausted[-1]['delivery'] == 'pending' and len(requests) == 4
    assert requests[0] != requests[1] == requests[2] == requests[3]
    server.responses = [(0, None), (201, None), (401, None)]
    retry = ('reports', 'upload', exhausted[-2]['run_dir'])
    start = time.monotonic()
    refused = run(*retry, code=1)[-1]
    assert refused['status'] == 'pending' and refused['delivery'] == 'rejected'
    assert time.monotonic() - start >= .95 and requests[4:] == [requests[0], requests[0], requests[1]]
    saved = run(*retry, code=1)[-1]
    assert saved['run_record'] == 'acknowledged' and saved['invalid'] == 1 and requests[7:] == [requests[1]]
    requests.clear()
    server.responses = [(503, '20')]
    uid = run('run', '--jobs=plain', '--detach')[0]['run_id']
    deadline = time.monotonic() + 4
    while not requests:
        assert time.monotonic() < deadline
        time.sleep(.02)
    # The job already passed. Cancelling the upload must preserve that result.
    stopped = run('cancel', uid)[0]
    assert stopped['state'] == 'finished' and stopped['passed'] == ['plain'], stopped
    assert run('wait', uid)[0]['delivery'] == 'pending' and len(requests) == 1

    env.update(GOODFLOWS_URL=env['ENDPOINT'], GOODFLOWS_API_KEY=token)
    for case in ['E22', 'E34']:
        scenario = json.loads((repo / f'tests/fixtures/enforcement/cases/{case}.json').read_bytes())['cli']
        config.write_text(scenario['config'])
        requests.clear()
        if case == 'E22':
            server.responses = [(422, None)]
        else:
            env['GOODFLOWS_URL'] = scenario['env']['GOODFLOWS_URL']
        summary = run(*scenario['argv'], code=scenario['expect']['exit'])[-1]
        assert summary['delivery'] == scenario['expect']['delivery']
        directory = root / '.goodflows/reports' / summary['run_id']
        raw = (directory / 'run-record.json').read_bytes()
        assert json.loads(raw)['outcome'] == 'passed' and json.loads(raw)['execution']['scope'] == 'full'
        assert [r[2] for r in requests] == ([raw] if case == 'E22' else [])
        env['GOODFLOWS_URL'] = env['ENDPOINT']
        requests.clear()
        run('reports', 'upload', directory, cli=rust or binary)
        run('reports', 'upload', directory)
        assert [r[2] for r in requests] == [raw]

    for producer, consumer in [(binary, rust), (rust, binary)] if rust else [(binary, binary)]:
        config.write_text('''[reporting]
project = 'demo'
history = true
spool_dir = 'custom/reports'
[[jobs]]
name = 'Test.v1'
reports = ['test-timings']
command = 'cp timings "$GOODFLOWS_REPORT_DIR/report.jsonl"'
''')
        server.responses = [(401, None), (401, None)]
        summary = run('run', cli=producer)[-1]
        directory = root / 'custom/reports' / summary['run_id']
        timing = directory / '%54est%2Ev1/pending/000.json'
        record = directory / 'run-record.json'
        assert (directory / '%54est%2Ev1/reports/report.jsonl').is_file()
        requests.clear()
        run('reports', 'upload', directory, cli=consumer)
        assert [req[2] for req in requests] == [timing.read_bytes(), record.read_bytes()]
        assert (directory / '%54est%2Ev1/acks/000.json').is_file() and (directory / 'run-record.ack.json').is_file()
        run('reports', 'upload', directory, cli=producer)
        assert len(requests) == 2
        if producer == binary:
            legacy = directory.parent / 'blood-reports' / directory.name
            legacy.mkdir(parents=True)
            old = json.loads((directory / 'blood-digests.json').read_bytes())
            old['items'][0]['status'] = 'acknowledged'
            (legacy / 'manifest.json').write_text(json.dumps(old))
            (legacy / '0.json').write_bytes(timing.read_bytes())
            (legacy / '1.json').write_bytes(record.read_bytes())
            requests.clear()
            expected = record.read_bytes()
            directory.rename(root / 'before-migration')
            preview = run('migrate', '--storage', '--dry-run')[0]
            assert not directory.exists() and preview['files'][0]['target'] == str(directory)
            assert run('migrate', '--storage')[0] == dict(preview, dry_run=False)
            assert not requests and (legacy / '1.json').read_bytes() == expected
            run('reports', 'upload', directory, cli=rust or binary)
            run('reports', 'upload', directory)
            assert [req[2] for req in requests] == [expected]
            requests.clear()
            run('reports', 'upload', legacy)
            run('reports', 'upload', legacy)
            assert [req[2] for req in requests] == [record.read_bytes()]

        config.write_text('''[reporting]
project = 'demo'
[[jobs]]
name = 'test'
partitions = 2
reports = ['test-timings']
command = 'sed "s/report-1/report-$GOODFLOWS_PARTITION/" timings > "$GOODFLOWS_REPORT_DIR/report.jsonl"'
''')
        server.responses = [(201, None), (401, None)]
        summary = run('run', cli=producer)[-1]
        directory = root / '.goodflows/reports' / summary['run_id']
        assert json.loads((directory / 'manifest.json').read_bytes())['version'] == 2
        assert (directory / 'test/p1/acks/000.json').exists()
        requests.clear()
        run('reports', 'upload', directory, cli=consumer)
        run('reports', 'upload', directory, cli=producer)
        assert [req[2] for req in requests] == [(directory / 'test/p2/pending/000.json').read_bytes()]
    server.shutdown()

print('Blood secret and reporting checks passed')

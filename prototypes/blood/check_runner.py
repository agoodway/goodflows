"""Exercise a built CLI in disposable projects. Accepts the Blood or Rust binary."""

import json
import os
from pathlib import Path
import pty
import shlex
import shutil
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
import time


binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).with_name('goodflows').resolve()


with TemporaryDirectory() as tmp:
    Path(tmp, 'goodflows.toml').write_text("[[jobs]]\nname='ok'\ncommand='echo live-marker'\n")
    for variables, flags, streams in [({'CODEX_HOME': tmp, 'AGENT': ''}, [], True),
                                      ({'CODEX_SANDBOX': '1'}, [], False),
                                      ({'AGENT': 'amp'}, [], False),
                                      ({'AGENT': 'amp'}, ['--output=stream'], True)]:
        master, slave = pty.openpty()
        try:
            subprocess.run([binary, 'run', *flags], cwd=tmp, env=dict(PATH='/usr/bin:/bin', **variables),
                           stdout=slave, check=True, timeout=5)
            os.set_blocking(master, False)
            assert (b'live-marker' in os.read(master, 4096)) == streams, variables
        finally:
            os.close(master)
            os.close(slave)


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    project = root / 'project'
    project.mkdir()
    config = project / 'goodflows.toml'
    config.write_text("[[jobs]]\nname='check'\ncommand='true'\n")
    (project / 'goodflows.repo.toml').write_text("[[jobs]]\nname='check'\ncommand='touch ran; exit 1'\n")
    alias = root / "team's config.toml"
    alias.symlink_to(config)
    run = subprocess.run([binary, 'run', '-c', alias.name, '--json=summary'], cwd=root, capture_output=True, timeout=5)
    assert run.returncode == 1 and (project / 'ran').exists() and not (root / 'ran').exists(), run
    summary = json.loads(run.stdout.splitlines()[-1])
    assert shlex.split(summary['rerun_command']) == ['goodflows', 'run', 'default', f'--config={alias.name}', '--jobs=check']
    last = subprocess.run([binary, 'last', '--json'], cwd=project, capture_output=True, timeout=5)
    assert last.returncode == 1 and json.loads(last.stdout) == summary


with TemporaryDirectory() as tmp:
    config = Path(tmp, 'custom.toml')
    config.write_text('''[settings]
parallelism=1
fail_fast=false
[[jobs]]
name='first'
command='echo hello; exit 1'
[[jobs]]
name='second'
command='true'
''')

    def invoke(*flags):
        result = subprocess.run([binary, *flags, '-c', config], cwd=tmp, text=True, capture_output=True, timeout=5)
        assert result.returncode == 1, result
        return list(map(json.loads, result.stdout.splitlines()))

    start, summary = invoke('--json=summary')
    assert start['type'] == 'run_started' and summary['results'][1]['status'] == 'passed'
    assert shlex.split(summary['rerun_command']) == ['goodflows', 'run', 'default', f'--config={config}', '--jobs=first']
    start, summary = invoke('run', '--json=summary', '--fail-fast')
    assert summary['results'][1]['status'] == 'skipped'
    events = invoke('run', '-p', '0', '--json=all')
    assert 'job_output' in [e['type'] for e in events]
    for sep in ['', '=']:
        result = subprocess.run([binary, '--json', 'run', f'-c{sep}custom.toml', f'-p{sep}3', '--json=summary'],
                                cwd=tmp, capture_output=True, timeout=5)
        assert result.returncode == 1, result
        start, summary = map(json.loads, result.stdout.splitlines())
        assert start['parallelism'] == 3 and summary['type'] == 'summary'
    for flags in [('--json=all',), ('--output=stream', '--output=failures'), ('--require-reporting',)*2]:
        result = subprocess.run([binary, 'run', '-c', config, '--json', *flags], cwd=tmp, capture_output=True, timeout=5)
        assert result.returncode == 2 and json.loads(result.stdout)['code'] == 'usage', result
    config.write_text(config.read_text().replace('parallelism=1', 'parallelism=0'))
    assert invoke('--json=summary')[0]['parallelism'] == events[0]['parallelism'] > 0


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / 'chosen.toml').write_text('''[environments.ci.settings]
parallelism=1
[[jobs]]
name='a'
command='exit 1'
[[jobs]]
name='b'
command='true'
[[jobs]]
name='c'
command='true'
''')

    def globals_cli(*args, code=0):
        result = subprocess.run([binary, *args], cwd=root, capture_output=True, timeout=5)
        assert result.returncode == code, result
        return list(map(json.loads, result.stdout.splitlines()))

    before = ['--config=missing.toml', '-p1', '--env=missing', '--jobs=a', '--jobs=missing',
              '--require-passed=missing', '--history-dir=old', '--history-runs=1', '--history-bytes=2',
              '--log-runs=3', '--no-history', '--fail-fast', '--base-only', '--json=summary']
    after = ['-cchosen.toml', '--parallelism=3', '--env', 'ci', '--jobs=b', '--jobs', 'c',
             '--require-passed=c', '--require-passed=b', '--history-dir=new', '--history-runs=4',
             '--history-bytes=5', '--log-runs=6', '--history', '--no-fail-fast', '--base-only', '--json']
    for command in ['list', 'validate']:
        event, = globals_cli(*before, command, *after, '--', 'default')
        assert event['environment'] == 'ci'
        settings = event['settings']
        assert settings['parallelism'] == 3 and settings['fail_fast'] and not settings['history']
        assert settings['history_dir'] == str(root / 'new')
        assert [settings[k] for k in ('history_runs', 'history_bytes', 'log_runs')] == [4, 5, 6]
        if command == 'validate':
            assert event['requirements']['sources']['cli'] == ['c', 'b']
            assert event['requested_jobs'] == event['selected_jobs'] == ['b', 'c']
        else:
            assert [job['name'] for job in event['jobs']] == ['b', 'c']
    events = globals_cli(*before, 'run', *after)
    assert len(events) > 2 and events[0]['parallelism'] == 3 and events[-1]['passed'] == 2
    start, summary = globals_cli('-cmissing', '--log-dir=old', '--json', 'run', '--config=chosen.toml',
                                 '--log-dir=logs', '--json=summary', '--jobs=a', code=1)
    assert (root / 'logs').is_dir() and not (root / 'old').exists()
    assert '--config=chosen.toml' in shlex.split(summary['rerun_command'])
    event, = globals_cli('-cmissing', '--json', 'config', '--config=other', '--json', 'show',
                         '--json', '-c', 'chosen.toml')
    assert event['config']['jobs'][0]['name'] == 'a'
    event, = globals_cli('-cchosen.toml', '--no-require-passed', 'validate', '--require-passed=b,c', '--json')
    assert not event['requirements']['enforced'] and event['requirements']['required'] == ['b', 'c']
    (root / 'clean.toml').write_text("[[jobs]]\nname='ok'\ncommand='true'\n")
    _, summary = globals_cli('-cclean.toml', '--require-complete', '--require-passed=ok', 'run',
                             '--no-require-passed', '--json=summary', code=1)
    assert summary['success'] and not summary['requirements']['complete'] and summary['exit_code'] == 1
    globals_cli('-cchosen.toml', '--ticket=A', '--ticket=B', 'list', '--thread-url=https://example.org', '--json')
    for args in [('-cchosen.toml', '--config=other', 'run', '-cchosen.toml'),
                 ('run', '-cchosen.toml', '--config=other'), ('config', '-cx', '-cy', 'show', '-cchosen.toml'),
                 ('config', 'show', '-cx', '-cchosen.toml'), ('config', 'show', '--json', '-cchosen.toml'),
                 ('-p0', '-p1', 'validate', '-p2'), ('list', '--history', '--no-history'),
                 ('--fail-fast', '--no-fail-fast', 'run'), ('--base-only', 'run', '--reject-overrides'),
                 ('--ticket=A', 'run', '--ticket=B'), ('--thread-url=https://example.org', 'run', '--thread-url=https://example.net'),
                 ('run', '--require-passed=a', '--no-require-passed'), ('--history-runs=0', 'run', '--history-runs=2')]:
        error, = globals_cli(*args, '--json', code=2)
        assert error['code'] == 'usage', (args, error)
    literal = subprocess.run([binary, '-cmissing', 'list', '-cchosen.toml', '--', '--json'],
                             cwd=root, capture_output=True, timeout=5)
    assert literal.returncode == 2 and not literal.stdout and b'--json' in literal.stderr, literal


def check(jobs, expected, *args, code=0, interrupt=None):
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        config = root / 'goodflows.toml'
        config.write_text('[settings]\nparallelism=2\n' + jobs)
        with subprocess.Popen([binary, 'run', '--json', *args], cwd=root, stdout=subprocess.PIPE, text=True) as proc:
            try:
                if interrupt:
                    deadline = time.monotonic() + 3
                    while not (root / 'ready').exists():
                        assert proc.poll() is None and time.monotonic() < deadline, 'job did not start'
                        time.sleep(0.01)
                    proc.send_signal(interrupt)
                output, _ = proc.communicate(timeout=6)
            finally:
                if proc.poll() is None:
                    proc.kill()
        assert proc.returncode == code, (proc.returncode, output)
        events = [json.loads(line) for line in output.splitlines()]
        event = events[-1]
        if code == 2:
            assert event['type'] == 'error', event
        else:
            assert event['type'] == 'summary' and event['exit_code'] == code, event
            assert [row['status'] for row in event['results']] == expected, event
            last = subprocess.run([binary, 'last', '--json'], cwd=root, capture_output=True, text=True, timeout=3)
            summaries = [e for e in events if e['type'] == 'summary']
            assert all('rerun_command' not in child for child in summaries[:-1])
            assert last.returncode == code and [json.loads(line) for line in last.stdout.splitlines()] == summaries, last
        if interrupt or 'timed_out' in expected:
            time.sleep(0.5)
        assert not (root / 'escaped').exists(), 'a blocked or cancelled command ran'
        return event


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / 'args.py').write_text('import json, sys\nopen("args", "w").write(json.dumps(sys.argv[1:]))\n')
    command = r'''python3 args.py 'two words' "" pre'fix' a\ b "$HOME" "\q" λ * ; touch escaped # ignored'''
    config = root / 'goodflows.toml'
    config.write_text(f'''[[jobs]]
name='direct'
shell=false
condition={{shell='test ! -f escaped'}}
[[jobs.steps]]
id='capture'
command={json.dumps(command)}
[[jobs.steps]]
id='override'
shell=true
command='test -s args && echo done > marker'
''')
    events = list(map(json.loads, subprocess.check_output([binary, 'run', '--json'], cwd=root, timeout=5).splitlines()))
    assert json.loads((root / 'args').read_text()) == ['two words', '', 'prefix', 'a b', '$HOME', r'\q', 'λ', '*', ';', 'touch', 'escaped']
    assert not (root / 'escaped').exists() and (root / 'marker').read_text() == 'done\n'
    finished = next(e['result'] for e in events if e['type'] == 'job_finished')
    assert 'commands' not in finished and len(events[-1]['results'][0]['commands']) == 3
    for bad in ["echo 'unclosed", "'' arg", '# no program']:
        config.write_text(f"[[jobs]]\nname='first'\ncommand='touch escaped'\n[[jobs]]\nname='bad'\nshell=false\ncommand={json.dumps(bad)}\n")
        p = subprocess.run([binary, 'run', '--json'], cwd=root, capture_output=True, timeout=5)
        assert p.returncode == 2 and not (root / 'escaped').exists(), p


# A serial runner or one that waits for a whole batch deadlocks here.
parallel = check('''
[[jobs]]
name='hold'
command='touch started; until test -f released; do sleep .01; done'
timeout_secs=2
[[jobs]]
name='release'
command='test -f ready && touch released'
depends_on=['quick']
[[jobs]]
name='quick'
command='until test -f started; do sleep .01; done; touch ready'
timeout_secs=2
''', ['passed'] * 3)
assert parallel['max_in_flight'] == 2

limited = check('''
[[workflows.ci.jobs]]
name='one'
command='sleep .1; touch done'
[[workflows.ci.jobs]]
name='two'
command='test -f done'
[[workflows.ci.jobs]]
name='both'
command='true'
depends_on=['one', 'two']
''', ['passed'] * 3, 'ci', '--parallelism', '1')
assert limited['max_in_flight'] == 1 and limited['workflow'] == 'ci'

check('''
[[jobs]]
name='slow'
command='sleep .15'
[[jobs]]
name='fail'
command='false'
[[jobs]]
name='queued'
command='touch escaped'
''', ['passed', 'failed', 'skipped'], code=1)

failure = '''
[[jobs]]
name='bad'
command='echo broken >&2; exit 7'
[[jobs]]
name='leaf'
command='touch escaped'
depends_on=['blocked']
[[jobs]]
name='blocked'
command='touch escaped'
depends_on=['bad']
[[jobs]]
name='independent'
command='true'
'''
stopped = check(failure, ['failed', 'skipped', 'skipped', 'skipped'], '--parallelism', '1', code=1)
assert [r['error'] for r in stopped['results'][1:]] == [
    'fail_fast: previous job failed', 'dependency did not pass', 'fail_fast: previous job failed']
continued = check(failure, ['failed', 'skipped', 'skipped', 'passed'], '--parallelism=1', '--no-fail-fast', code=1)
assert continued['results'][0]['exit_code'] == 7 and 'broken' in continued['results'][0]['stderr_tail']

for dep in ['missing', 'loop']:
    check(f'''
[[jobs]]
name='first'
command='touch escaped'
[[jobs]]
name='loop'
command='true'
depends_on=['{dep}']
''', [], code=2)

check('''
[[jobs]]
name='timeout'
command='(sleep 1.3; touch escaped) & wait'
timeout_secs=1
[[jobs]]
name='blocked'
command='touch escaped'
depends_on=['timeout']
''', ['timed_out', 'skipped'], code=1)

for sig in (signal.SIGINT, signal.SIGTERM):
    check('''
[[jobs]]
name='running'
command='(touch ready; sleep .3; touch escaped) & wait'
[[jobs]]
name='queued'
command='touch escaped'
''', ['cancelled', 'cancelled'], '--parallelism', '1', interrupt=sig, code=128 + sig)

flow = check("""
[[jobs]]
name='join'
depends_on=['shard']
command='test -f done1 && test -f done2 && test -f done3'
[[jobs]]
name='shard'
partitions={count=3, strategy='index'}
depends_on=['detect']
condition={expression='needs.detect.outputs.enabled && env.GOODFLOWS_PARTITION_COUNT == "3"'}
[[jobs.steps]]
id='identify'
command='''printf '{"id":"%s"}' "$GOODFLOWS_PARTITION" > "$GOODFLOWS_OUTPUT"'''
[[jobs.steps]]
id='skip'
condition={shell='false'}
command='touch escaped'
[[jobs.steps]]
id='finish'
env={MODE='step'}
condition={expression='steps.identify.outputs.id == env.GOODFLOWS_PARTITION && env.MODE == "step"'}
command='touch done$GOODFLOWS_PARTITION'
[[jobs]]
name='detect'
outputs={enabled='steps.scan.outputs.n > 2'}
[[jobs.steps]]
id='scan'
command='''echo '{"n":3}' > "$GOODFLOWS_OUTPUT"'''
[[jobs.steps]]
id='optional'
condition={expression='false && steps.scan.outputs.missing'}
command='touch escaped'
""", ['passed'] * 5)
for index, row in enumerate(flow['results'][1:4], 1):
    assert row['partition'] == {'index': index, 'count': 3}
    assert [s['status'] for s in row['steps']] == ['passed', 'skipped', 'passed']
    assert row['steps'][0]['outputs'] == {'id': str(index)} and row['outputs'] == {}
assert flow['results'][-1]['outputs'] == {'enabled': True}

broken = check('''
[[jobs]]
name='check'
partitions=2
condition='test "$GOODFLOWS_PARTITION" = 1'
[[jobs.steps]]
id='bad'
command='exit 9'
[[jobs.steps]]
id='unreachable'
command='touch escaped'
[[jobs]]
name='blocked'
depends_on=['check']
command='touch escaped'
''', ['failed', 'skipped', 'skipped'], '--no-fail-fast', code=1)
assert broken['results'][0]['steps'][0]['exit_code'] == 9
assert broken['results'][0]['steps'][1]['status'] == 'skipped'

check('''
[[jobs]]
name='budget'
timeout_secs=1
condition='sleep .55'
[[jobs.steps]]
id='late'
command='sleep .7; touch escaped'
''', ['timed_out'], code=1)

for invalid in ["partitions=65", "condition={expression='true || needs.first.outputs.x'}",
                "condition={expression='env.FLAG =='}"]:
    check(f"[[jobs]]\nname='first'\ncommand='touch escaped'\n[[jobs]]\nname='bad'\ncommand='true'\n{invalid}", [], code=2)

cancelled = check('''
[[jobs]]
name='interrupt'
[[jobs.steps]]
id='active'
command='touch ready; sleep .3; touch escaped'
[[jobs.steps]]
id='later'
command='touch escaped'
''', ['cancelled'], interrupt=signal.SIGINT, code=130)
assert [s['status'] for s in cancelled['results'][0]['steps']] == ['cancelled', 'cancelled']

check('''
[[jobs]]
name='producer'
command='echo broken > "$GOODFLOWS_OUTPUT"'
[[jobs]]
name='consumer'
depends_on=['producer']
command='touch escaped'
''', ['failed', 'skipped'], '--no-fail-fast', code=1)

# The command cannot finish successfully until its live output reaches the reader.
with TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / 'goodflows.toml').write_text('''
[[jobs]]
name='live'
timeout_secs=2
[[jobs.steps]]
id='wait'
command='echo ready >&2; until test -f ack; do sleep .01; done; echo done'
''')
    with subprocess.Popen([binary, 'run', '--json'], cwd=root, stdout=subprocess.PIPE, text=True) as proc:
        events = []
        streams = {'stdout': '', 'stderr': ''}
        for line in proc.stdout:
            event = json.loads(line)
            if event['type'] != 'job_output':
                events.append(event['type'])
                continue
            assert events[-1] == 'step_started' and event['name'] == 'live' and event['step'] == 'wait'
            streams[event['stream']] += event['data']
            if 'ready' in streams['stderr']:
                (root / 'ack').touch()
        assert proc.wait(timeout=3) == 0, events
        assert streams == {'stderr': 'ready\n', 'stdout': 'done\n'}, streams
        assert events == ['run_started', 'job_started', 'step_started', 'step_finished', 'job_finished', 'summary'], events

# A call must not occupy the only slot. Two calls need independent identities.
calls = check('''
[[jobs]]
name='one'
workflow='suite'
condition='true'
[[jobs]]
name='two'
workflow='suite'
depends_on=['one']
[[jobs]]
name='omit'
workflow='suite'
condition={expression='false'}
[[jobs]]
name='verify'
depends_on=['two']
command='test "$(cat seen)" = xx'
[[workflows.suite.jobs]]
name='inner'
workflow='leaf'
[[workflows.leaf.jobs]]
name='write'
command='printf x >> seen'
''', ['passed', 'passed', 'skipped', 'passed'], '--parallelism=1')
assert calls['max_in_flight'] == 1
assert calls['results'][0]['child_run_id'] != calls['results'][1]['child_run_id']
assert 'child_run_id' not in calls['results'][2]

check('''
[[jobs]]
name='safe'
command='touch escaped'
[[workflows.unused.jobs]]
name='cycle'
condition='false'
workflow='unused'
''', [], code=2)

child = check('''
[[jobs]]
name='call'
workflow='child'
[[jobs]]
name='after'
depends_on=['call']
command='touch escaped'
[[workflows.child.jobs]]
name='failure'
command='false'
''', ['failed', 'skipped'], code=1)
assert child['results'][0]['error'] == "workflow 'child' failed"

stopped = check('''
[[jobs]]
name='call'
workflow='child'
[[jobs]]
name='fail'
command='until test -f started; do sleep .01; done; exit 1'
timeout_secs=2
[[workflows.child.jobs]]
name='active'
command='touch started; sleep .3'
[[workflows.child.jobs]]
name='pending'
depends_on=['active']
command='touch escaped'
''', ['skipped', 'failed'], code=1)
assert stopped['results'][0]['error'] == 'fail_fast: previous job failed'

check('''
[[jobs]]
name='call'
workflow='child'
[[workflows.child.jobs]]
name='running'
command='touch ready; sleep .3; touch escaped'
''', ['cancelled'], interrupt=signal.SIGTERM, code=143)

with TemporaryDirectory() as tmp:
    root = Path(tmp) / 'checkout'
    root.mkdir()
    env = dict(os.environ, CI='false', GITHUB_ACTIONS='false', XDG_CACHE_HOME=str(Path(tmp) / 'cache'))

    def run(*args, code=0):
        proc = subprocess.run([binary, 'run', '--json', '--config', 'ci.toml', *args],
                              env=env, cwd=root, capture_output=True, text=True, timeout=6)
        assert proc.returncode == code, proc
        return [json.loads(line) for line in proc.stdout.splitlines()]

    (root / 'ci.toml').write_text('''
[settings.env]
KEEP='base'
MODE='base'
[[jobs]]
name='build'
command='echo base > ran'
[[workflows.pack.jobs]]
name='compile'
outputs={hit='caches.deps.hit'}
[[workflows.pack.jobs.caches]]
name='deps'
paths=['deps']
key.files=['**/mix.lock']
key.values=['env.MODE']
[[workflows.pack.jobs.steps]]
id='install'
condition={expression='!caches.deps.hit'}
command='mkdir -p deps; cat mix.lock > deps/built; echo install >> installs'
[[workflows.pack.jobs.steps]]
id='check'
command='cmp mix.lock deps/built && echo "$KEEP:$MODE" > ran'
''')
    (root / 'ci.repo.toml').write_text('''
[settings.env]
MODE='repo'
[[jobs]]
name='build'
workflow='pack'
[[jobs]]
name='after'
depends_on=['build']
command='test -f ran'
''')
    (root / 'ci.local.toml').write_text("[settings.env]\nMODE='local'\n")
    (root / 'mix.lock').write_text('v1')
    assert run('--reject-overrides', code=2)[-1]['code'] == 'overrides_rejected'
    assert not (root / 'ran').exists()
    assert run('--base-only')[-1]['execution']['config_mode'] == 'base_only'
    assert (root / 'ran').read_text() == 'base\n'

    def cached(expected, tier):
        events = run()
        child, parent = [e for e in events if e['type'] == 'summary']
        assert child['run_id'] == parent['results'][0]['child_run_id']
        assert child['parent_run_id'] == parent['run_id'] and child['caller_job'] == 'build'
        assert [r['name'] for r in parent['results']] == ['build', 'after']
        report = child['results'][0]['caches'][0]
        assert (report['result'], report['tier']) == (expected, tier), events
        assert child['results'][0]['outputs']['hit'] == (expected == 'exact')
        assert any(e['type'] == 'cache_restored' and e['result'] == expected for e in events)
        return parent['execution']['config_layers']

    assert cached('miss', None)['local'] == 'applied'
    assert (root / 'ran').read_text() == 'base:local\n'
    cached('exact', 'workdir')
    shutil.rmtree(root / 'deps')
    cached('exact', 'local')
    assert (root / 'installs').read_text() == 'install\n'
    shutil.rmtree(root / 'deps')
    (root / 'mix.lock').write_text('v2')
    cached('fallback', 'local')
    assert (root / 'deps/built').read_text() == 'v2'
    shutil.rmtree(root / 'deps')
    env['CI'] = 'true'
    assert cached('miss', None)['local'] == 'skipped_ci'
    assert (root / 'ran').read_text() == 'base:repo\n'

    shutil.rmtree(root / 'deps')
    (root / 'ci.repo.toml').write_text('''
[cache]
write=false
[[jobs]]
name='build'
command='mkdir deps; echo data > deps/value'
[[jobs.caches]]
name='readonly'
paths=['deps']
''')
    assert any(e['type'] == 'cache_save_skipped' and e['reason'] == 'read_only' for e in run())
    shutil.rmtree(root / 'deps')
    assert any(e['type'] == 'cache_restored' and e['result'] == 'miss' for e in run())

profile = check('''
[settings.env]
BASE='base'
MODE='root'
[workflows.suite.settings.env]
MODE='suite'
[environments.small.settings]
parallelism=1
env={MODE='profile'}
[environments.small.partitions]
test=2
[[jobs]]
name='call'
workflow='suite'
[[workflows.suite.jobs]]
name='test'
partitions=3
command='test "$BASE:$MODE:$GOODFLOWS_ENVIRONMENT:$GOODFLOWS_PARTITION_COUNT" = base:profile:small:2'
''', ['passed'], '--env', 'small', '--parallelism', '3')
assert profile['environment'] == 'small' and profile['parallelism'] == 3
check('''
[environments.small.partitions]
test=2
[[jobs]]
name='call'
workflow='suite'
condition='false'
[[workflows.suite.jobs]]
name='test'
command='touch escaped'
''', [], '--env=small', code=2)

selection = '''
[workflows.ci]
require_passed=['unselected','test']
[[workflows.ci.jobs]]
name='unselected'
command='touch escaped'
[[workflows.ci.jobs]]
name='finish'
depends_on=['test']
command='test -f ready1 && test -f ready2'
[[workflows.ci.jobs]]
name='test'
partitions=2
depends_on=['prep']
command='test -f setup && touch ready$GOODFLOWS_PARTITION'
[[workflows.ci.jobs]]
name='prep'
command='touch setup'
'''
selected = check(selection, ['passed'] * 4, 'ci', '--jobs=finish', '--require-passed', 'prep,test', '--require-passed=prep')
assert selected['execution']['scope'] == 'selected'
assert selected['requirements'] == dict(enforced=True, complete=False, met=True,
    sources=dict(config=['unselected', 'test'], cli=['prep', 'test']),
    required=['unselected', 'test', 'prep'], passed=['test', 'prep'],
    out_of_scope=[dict(job='unselected', reason='not_selected')], unmet=[])
for flags in [('--jobs', 'finish', '--require-complete'), ('--jobs', 'test', '--require-passed', 'finish'),
              ('--jobs=missing',), ('--require-passed=missing',), ('--require-reporting',)]:
    check(selection, [], 'ci', *flags, code=2)

policy = '''
[workflows.ci]
require_passed=['test','empty']
[[workflows.ci.jobs]]
name='test'
partitions=2
condition='test "$GOODFLOWS_PARTITION" = 1'
command='true'
[[workflows.ci.jobs]]
name='empty'
steps=[{id='only', condition='false', command='touch escaped'}]
'''
floor = check(policy, ['passed', 'skipped', 'passed'], 'ci', '--require-complete', code=1)
assert floor['failed'] == 0 and floor['requirements']['complete']
assert floor['rerun_command'] == "goodflows run ci --jobs='test,empty'"
assert floor['rerun_workflow_command'] == 'goodflows run ci --require-complete'
assert floor['requirements']['unmet'] == [
    dict(job='test', status='skipped', reason='skipped_condition', partition=dict(index=2, count=2)),
    dict(job='empty', status='passed', reason='no_command_executed')]
call = policy + "[[jobs]]\nname='checks'\nworkflow='ci'\n"
check(call, ['failed'], '--jobs', 'checks', code=1)
diagnostic = check(call, ['passed'], '--no-require-passed')
assert diagnostic['execution']['scope'] == 'diagnostic' and diagnostic['requirements']['met'] is None

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    config = root / 'goodflows.toml'
    config.write_text('''require_passed=['test']
[environments.small.settings]
parallelism=1
[[jobs]]
name='once'
command='mkdir once'
[[jobs]]
name='test'
condition='test -f ready'
command='test "$GOODFLOWS_ENVIRONMENT" = small'
''')
    def retry(*args, code=0):
        p = subprocess.run([binary, 'run', '--json', *args], cwd=root, capture_output=True, text=True, timeout=5)
        assert p.returncode == code, p
        return json.loads(p.stdout.splitlines()[-1])

    failed = retry('--base-only', '--env=small', '--require-passed=once', '--require-complete', code=1)
    assert failed['rerun_command'] == 'goodflows run default --env=small --jobs=test --base-only'
    assert failed['rerun_workflow_command'] == 'goodflows run default --env=small --require-passed=once --require-complete --base-only'
    text = subprocess.run([binary, 'last'], cwd=root, capture_output=True, text=True, timeout=5)
    assert 'Required not met: test (skipped_condition)' in text.stdout, text
    assert text.stdout.endswith(f"Rerun failed: {failed['rerun_command']}\nRerun workflow: {failed['rerun_workflow_command']}\n")
    (root / 'ready').touch()
    previous = config.read_text()
    config.write_text(previous.replace("require_passed=['test']", 'require_passed=[]'))
    assert retry('--failed', code=2)['code'] == 'required_jobs_changed'
    config.write_text(previous)
    retried = retry('--failed')
    assert retried['execution']['scope'] == 'retry' and retried['execution']['config_mode'] == 'base_only'
    assert retried['requirements']['out_of_scope'] == [dict(job='once', reason='not_selected')]
    assert [r['name'] for r in retried['results']] == ['test']
    assert retry('--failed', code=2)['code'] == 'no_failed_jobs'

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / 'goodflows.toml').write_text(r'''
[settings]
log_runs=1
[[jobs]]
name='call'
workflow='suite'
[[workflows.suite.jobs]]
name='test / unit'
partitions=2
steps=[{id='one',command='printf %s "$GOODFLOWS_PARTITION"; head -c 20000 /dev/zero'},
       {id='two',command='printf "\377end"; printf err >&2'}]
''')
    def logged(*args):
        p = subprocess.run([binary, *args, '--json'], cwd=root, capture_output=True, timeout=6, check=True)
        return [e for e in map(json.loads, p.stdout.splitlines()) if e['type'] == 'summary']

    logs = root / 'logs'
    first, parent = logged('run', '--log-dir', logs)
    assert 'stdout_log' not in parent['results'][0] and parent['log_dir'] != first['log_dir']
    for i, row in enumerate(first['results'], 1):
        path = Path(row['stdout_log'])
        assert path.name == f'001-test___unit.p0{i}.stdout.log', path
        assert path.read_bytes() == str(i).encode() + bytes(20000) + b'\xffend'
        assert Path(row['stderr_log']).read_bytes() == b'err'
    assert logged('last')[0]['results'][0]['stdout_log'] == first['results'][0]['stdout_log']
    sibling = Path(first['log_dir']).parent / 'unrelated'
    sibling.mkdir()
    second = logged('run', f'--log-dir={logs}', '--log-runs=2')[0]
    assert Path(first['log_dir']).exists()
    third = logged('run', f'--log-dir={logs}')[0]
    assert not Path(first['log_dir']).exists() and not Path(second['log_dir']).exists()
    assert Path(third['log_dir']).exists() and sibling.exists()

print(f'{binary}: runner checks passed')

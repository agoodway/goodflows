"""Exercise a built CLI in disposable projects. Accepts the Blood or Rust binary."""

import json
from pathlib import Path
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
import time


binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).with_name('goodflows').resolve()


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
        event = json.loads(output.splitlines()[-1])
        if code == 2:
            assert event['type'] == 'error', event
        else:
            assert event['type'] == 'summary' and event['exit_code'] == code, event
            assert [row['status'] for row in event['results']] == expected, event
            last = subprocess.run([binary, 'last', '--json'], cwd=root, capture_output=True, text=True, timeout=3)
            assert last.returncode == code and json.loads(last.stdout) == event, last
        if interrupt or 'timed_out' in expected:
            time.sleep(0.5)
        assert not (root / 'escaped').exists(), 'a blocked or cancelled command ran'
        return event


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
check(failure, ['failed', 'skipped', 'skipped', 'skipped'], '--parallelism', '1', code=1)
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

print(f'{binary}: runner checks passed')

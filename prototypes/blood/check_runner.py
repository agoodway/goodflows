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

print(f'{binary}: runner checks passed')

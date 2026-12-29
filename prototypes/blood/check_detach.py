"""Drive detached runs with either the Blood or Rust CLI."""

import json
import os
from pathlib import Path
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
import time
from uuid import uuid4


binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).with_name('goodflows').resolve()

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    config = root / 'goodflows.toml'
    release = root / 'release'
    config.write_text('''
[[jobs]]
name='prep'
command='echo ready'
[[jobs]]
name='slow'
depends_on=['prep']
command='for i in $(seq 300); do test -f release && break; sleep .05; done; exit 1'
[[jobs]]
name='after'
depends_on=['slow']
command='touch escaped'
''')

    def run(*args, code=0, text=False):
        cmd = [binary, *args]
        if not text:
            cmd.append('--json')
        p = subprocess.run(cmd, cwd=root, capture_output=True, text=True, timeout=6)
        assert p.returncode == code, p
        return p.stdout.strip() if text else json.loads(p.stdout)

    def start(*args):
        event = run('run', '--detach', *args)
        assert event['type'] == 'run_detached' and Path(event['run_dir']).name == event['run_id']
        return event['run_id']

    def until(uid, condition):
        deadline = time.monotonic() + 4
        while True:
            status = run('status', uid)
            assert status['type'] == 'run_status' and status['run_id'] == uid
            if condition(status):
                return status
            assert time.monotonic() < deadline, status
            time.sleep(.02)

    assert run('run', '--detach', '--jobs=missing', code=2)['type'] == 'error'
    for action in ('status', 'wait', 'cancel'):
        assert run(action, str(uuid4()), code=2)['code'] == 'unknown_run'
        assert run(action, '../bad', code=2)['type'] == 'error'
    uid = start()
    status = until(uid, lambda s: s['running'] == ['slow'])
    assert status['jobs'] == 3 and status['passed'] == ['prep']
    assert 'Running: slow' in run('status', uid, text=True)
    assert run('wait', uid, '--timeout', '0', code=75)['state'] == 'running'
    assert 'Still running' in run('wait', uid, '--timeout=0', code=75, text=True)
    other = start('--jobs=prep')
    passed = run('wait', other, '--timeout=5')
    assert passed['run_id'] == other and passed['success']
    release.touch()
    failed = run('wait', uid, code=1)
    assert failed['run_id'] == uid and failed['outcome'] == 'failed'
    assert failed['rerun_command'] == "goodflows run default --jobs='slow,after'"
    assert run('last', code=1) == failed and run('wait', other) == passed
    status = run('status', uid)
    assert status['failed'] == ['slow'] and status['skipped'] == ['after']
    assert status['exit_code'] == 1 and status['outcome'] == 'failed'
    release.unlink()

    uid = run('run', '--detach', text=True)
    until(uid, lambda s: s['running'] == ['slow'])
    stopped = run('cancel', uid)
    assert stopped['was_running'] and stopped['exit_code'] == 143 and stopped['state'] == 'finished'
    assert stopped['cancelled'] == ['slow', 'after'] and stopped['passed'] == ['prep']
    assert not run('cancel', uid)['was_running']
    assert run('wait', uid, code=143)['outcome'] == 'cancelled'
    assert not (root / 'escaped').exists()

    worker = run('run', '--detach')
    uid = worker['run_id']
    until(uid, lambda s: s['running'] == ['slow'])
    os.kill(worker['pid'], signal.SIGKILL)
    release.touch()
    until(uid, lambda s: s['state'] == 'lost')
    assert run('wait', uid, code=1)['code'] == 'runtime'

    custom = root / 'other file.toml'
    custom.write_text("[[jobs]]\nname='docs'\ncondition='false'\ncommand='true'\n")
    uid = start('--config', custom, '--base-only', '--require-passed=docs')
    done = run('wait', uid, '--config', custom, code=1)
    assert done['execution']['config_mode'] == 'base_only'
    assert done['requirements']['unmet'][0]['job'] == 'docs'
    assert run('status', uid, '--config', custom)['skipped'] == ['docs']

    config.write_text('''
[settings]
parallelism=2
[[jobs]]
name='a'
workflow='suite'
[[jobs]]
name='b'
workflow='suite'
[[workflows.suite.jobs]]
name='test'
command='sleep 8'
''')
    uid = start()
    status = until(uid, lambda s: len(s['running']) == 4)
    children = [name for name in status['running'] if name.startswith('suite [')]
    assert len(set(children)) == 2 and all(name.endswith('] test') for name in children)
    assert set(run('cancel', uid)['cancelled']) == set(status['running'])

    config.write_text("[[jobs]]\nname='quick'\ncommand='true'\n")
    ids = []
    for _ in range(11):
        ids.append(start())
        assert run('wait', ids[-1])['run_id'] == ids[-1]
    assert run('status', ids[0], code=2)['code'] == 'unknown_run'
    assert run('status', ids[1])['state'] == 'finished'

print(f'{binary}: detached run checks passed')

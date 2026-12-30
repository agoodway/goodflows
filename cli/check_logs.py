"""Exercise retained local logs from real Blood runs, without a server."""

import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).with_name('goodflows').resolve()

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    op = root / 'op'
    op.write_text('#!/bin/sh\nprintf fake-test-secret\n')
    op.chmod(0o700)
    env = dict(os.environ, PATH=f"{root}:{os.environ['PATH']}")
    config = root / 'goodflows.toml'
    config.write_text(r'''
[settings.secrets]
TOKEN='op://test/demo/token'
[[jobs]]
name='test / unit'
partitions=2
secrets=['TOKEN']
command='printf "first\n%s\npart %s\n" "$TOKEN" "$GOODFLOWS_PARTITION"; printf "\033[31merr\r!" >&2'
[[jobs]]
name='test___unit'
command='printf other'
[[workflows.suite.jobs]]
name='simple'
command='printf "abc\377end"'
''')

    def cli(*args, code=0, json_mode=True):
        cmd = [binary, *args] + (['--json'] if json_mode else [])
        p = subprocess.run(cmd, cwd=root, env=env, capture_output=True, timeout=8)
        assert p.returncode == code, (cmd, p.returncode, p.stdout[:500], p.stderr[:500])
        assert b'fake-test-secret' not in p.stdout and b'\x1b' not in p.stdout
        return p.stdout.decode()

    def run(*args):
        output = cli('run', *args, '--log-dir', 'logs', '--log-runs', '1')
        return next(row for row in map(json.loads, output.splitlines()) if row['type'] == 'summary')

    first = run()
    suite = run('suite')
    directory = root / first['log_dir']
    assert directory.parent == root / 'logs' and directory.name.endswith('-' + first['run_id'])
    config.write_text(r'''
[settings]
fail_fast=false
[settings.secrets]
TOKEN='op://test/demo/token'
[[jobs]]
name='steps'
secrets=['TOKEN']
condition={shell='printf before >&2'}
[[jobs.steps]]
id='first'
command='printf fake-test-; sleep 0.05; printf secret'
[[jobs.steps]]
id='last'
command='printf after >&2; exit 1'
[[jobs]]
name='gap'
secrets=['TOKEN']
command='printf "%04095dét%s%0100000dé%04095d" 0 "$TOKEN" 0 0; exit 1'
[[jobs]]
name='contiguous'
command='printf "%04095dé-end" 0; exit 1'
[[jobs]]
name='lossy'
command='head -c 4106 /dev/zero | tr "\000" "\377"; exit 1'
[[jobs]]
name='timeout'
timeout_secs=1
command='printf waiting; sleep 5'
[[jobs]]
name='skip'
condition={shell='printf hidden; exit 1'}
command='true'
''')
    events = list(map(json.loads, cli('run', code=1).splitlines()))
    summary = next(row for row in events if row['type'] == 'summary')
    jobs = {r['name']: r for r in summary['results']}
    fields = {'stdout_tail', 'stderr_tail', 'stdout_truncated', 'stderr_truncated',
              'output_head', 'output_tail', 'output_truncated', 'output_omitted_bytes'}
    for row in [*first['results'], jobs['skip'], *jobs['steps']['steps']]:
        assert fields.isdisjoint(row)
    for event in events:
        if event['type'] == 'job_finished':
            result = event['result']
            job = jobs[result['name']]
            assert {k: result[k] for k in fields & result.keys()} == {k: job[k] for k in fields & job.keys()}
    steps = jobs['steps']
    assert steps['stdout_tail'] == '[redacted]' and steps['stderr_tail'] == 'beforeafter'
    assert steps['output_head'] == 'before[redacted]after' and steps['output_tail'] == ''
    assert steps['output_omitted_bytes'] == 0 and steps['output_truncated'] is False
    assert steps['stdout_truncated'] is False and steps['stderr_truncated'] is False
    gap = jobs['gap']
    assert gap['output_head'] == gap['output_tail'] == gap['stdout_tail'] == '0' * 4095
    assert gap['stdout_truncated'] and gap['output_truncated'] and not gap['stderr_truncated']
    assert gap['stderr_tail'] == '' and gap['output_omitted_bytes'] == 100013
    whole = jobs['contiguous']
    assert whole['output_head'] == '0' * 4095 and whole['output_tail'] == 'é-end'
    assert whole['stdout_truncated'] and not whole['output_truncated']
    lossy = jobs['lossy']
    assert lossy['output_head'] == lossy['output_tail'] == lossy['stdout_tail'] == '�' * 1365
    assert lossy['output_omitted_bytes'] == 3 * (4106 - 2 * 1365)
    assert jobs['timeout']['status'] == 'timed_out' and jobs['timeout']['output_head'] == 'waiting'
    config.unlink()  # No dependency on current configuration, last run, or secret provider.
    op.unlink()

    def logs(*args, run_id=first['run_id'], base='logs', code=0):
        return json.loads(cli('logs', run_id, '--log-dir', base, *args, code=code))

    report = logs()
    assert report['type'] == 'local_logs'
    assert report['run_id'] == first['run_id'] and report['workflow'] == 'default'
    assert len(report['logs']) == 6
    assert report['logs'][0]['text'] == 'first\n[redacted]\npart 1\n'
    assert report['logs'][-1]['text'] == ''
    selected = ('--job', 'test / unit', '--stream', 'stdout')
    rows = logs(*selected, '--tail', '1')['logs']
    assert [(r['partition'], r['text']) for r in rows] == [(1, 'part 1\n'), (2, 'part 2\n')]
    assert [r['text'] for r in logs('--job=test___unit', '--stream=stdout')['logs']] == ['other']
    assert logs('--job', 'test ? unit', code=2)['code'] == 'missing_logs'
    text = cli('logs', first['run_id'], '--log-dir', 'logs', '--stream', 'stderr', json_mode=False)
    assert r'\x1b[31merr\r!' in text and 'part 1' not in text
    suite_id = suite['run_id']
    assert logs(run_id=suite_id, code=2)['code'] == 'missing_logs'
    assert logs('--workflow', 'suite', run_id=suite_id)['logs'][0]['text'] == 'abc�end'
    assert logs(run_id='../outside', code=2)['code'] == 'usage'

    # A sparse multi-gigabyte file must only need a small read at the end.
    path = root / first['results'][0]['stdout_log']
    with path.open('wb') as f:
        f.seek(1 << 32)
        f.write(b'\n' + b'x' * 17000 + b'\nend')
    assert logs(*selected, '--tail=2')['logs'][0]['text'] == 'x' * 17000 + '\nend'
    assert logs(*selected, code=2)['code'] == 'logs_too_large'
    assert logs(*selected, '--tail=3', code=2)['code'] == 'logs_too_large'
    path.unlink()
    outside = root / 'outside'
    outside.write_text('fake-test-secret')
    path.symlink_to(outside)
    assert logs(code=2)['code'] == 'missing_logs'
    path.unlink()
    path.hardlink_to(outside)
    assert logs(code=2)['code'] == 'missing_logs'
    path.unlink()
    os.mkfifo(path)
    assert logs(code=2)['code'] == 'missing_logs'
    path.unlink()
    path.write_text('restored')
    (root / 'linked').symlink_to(root / 'logs', target_is_directory=True)
    logs(base='linked', code=2)
    with (directory / '.goodflows.lock').open() as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        assert logs(code=2)['code'] == 'missing_logs'
    assert not list(directory.glob('*.job'))
    index = directory / '.goodflows.lock'
    index.write_text(json.dumps(['../outside']))
    assert logs(code=2)['code'] == 'missing_logs'
    index.write_bytes(b'')
    meta = directory / '001-test___unit.p01.job'
    meta.write_text('test / unit')
    assert logs(*selected)['logs'][0]['partition'] == 1
    meta.unlink()
    assert len(logs()['logs']) == 6  # Legacy names are display-only when ambiguous.
    assert logs('--job', 'test___unit', code=2)['code'] == 'missing_logs'
    config.write_text("[[jobs]]\nname='replacement'\ncommand='true'\n")
    run()
    assert not directory.exists() and 'pruned' in logs(code=2)['message']

    config.write_text('''
[[jobs]]
name='seed'
command='for d in planted/*/; do ln -s ../../outside "${d}002-io.stdout.log"; done'
[[jobs]]
name='io'
depends_on=['seed']
command='echo overwritten; touch ran'
''')
    output = cli('run', '--log-dir', 'planted', code=1)
    seed, io = json.loads(output.splitlines()[-1])['results']
    assert seed['status'] == 'passed' and io['status'] == 'failed'
    assert 'failed to create log' in io['error'] and '002-io.stdout.log' in io['error']
    assert outside.read_text() == 'fake-test-secret' and not (root / 'ran').exists()

    # Ignore SIGXFSZ so a log write returns an error while the command is still running.
    config.write_text("[[jobs]]\nname='io'\ncommand='head -c 200000 /dev/zero >&2; sleep 5; touch escaped'\n")
    script = 'trap "" XFSZ; ulimit -f 50; exec "$0" --log-dir limited --json'
    limited = subprocess.run(['sh', '-c', script, binary], cwd=root, env=env, capture_output=True, timeout=3)
    assert limited.returncode == 1 and not (root / 'escaped').exists()
    io = json.loads(limited.stdout.splitlines()[-1])['results'][0]
    assert io['status'] == 'failed' and 'output' in io['error']

print(f'{binary}: log checks passed')

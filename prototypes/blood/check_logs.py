"""Exercise retained local logs from real Blood runs, without a server."""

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
    directory = Path(first['log_dir'])
    config.unlink()  # No dependency on current configuration, last run, or secret provider.
    op.unlink()

    def logs(*args, run_id=directory.name, base='logs', code=0):
        return json.loads(cli('logs', run_id, '--log-dir', base, *args, code=code))

    report = logs()
    assert report['type'] == 'local_logs'
    assert report['run_id'] == directory.name and report['workflow'] == 'default'
    assert len(report['logs']) == 6
    assert report['logs'][0]['text'] == 'first\n[redacted]\npart 1\n'
    assert report['logs'][-1]['text'] == ''
    selected = ('--job', 'test / unit', '--stream', 'stdout')
    rows = logs(*selected, '--tail', '1')['logs']
    assert [(r['partition'], r['text']) for r in rows] == [(1, 'part 1\n'), (2, 'part 2\n')]
    assert [r['text'] for r in logs('--job=test___unit', '--stream=stdout')['logs']] == ['other']
    assert logs('--job', 'test ? unit', code=2)['code'] == 'missing_logs'
    text = cli('logs', directory.name, '--log-dir', 'logs', '--stream', 'stderr', json_mode=False)
    assert r'\x1b[31merr\r!' in text and 'part 1' not in text
    suite_id = Path(suite['log_dir']).name
    assert logs(run_id=suite_id, code=2)['code'] == 'missing_logs'
    assert logs('--workflow', 'suite', run_id=suite_id)['logs'][0]['text'] == 'abc�end'
    assert logs(run_id='../outside', code=2)['code'] == 'usage'

    # A sparse multi-gigabyte file must only need a small read at the end.
    path = Path(first['results'][0]['stdout_log'])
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
    marker = directory / '.blood-complete'
    marker.write_text(suite_id)
    assert logs(code=2)['code'] == 'missing_logs'
    marker.write_text(directory.name)
    meta = next(directory.glob('*.job'))
    meta.write_text('../outside')
    assert logs(code=2)['code'] == 'missing_logs'
    for meta in directory.glob('*.job'):
        meta.unlink()
    assert len(logs()['logs']) == 6  # Legacy names are display-only when ambiguous.
    assert logs('--job', 'test___unit', code=2)['code'] == 'missing_logs'
    config.write_text("[[jobs]]\nname='replacement'\ncommand='true'\n")
    run()
    assert not directory.exists() and 'pruned' in logs(code=2)['message']

print(f'{binary}: log checks passed')

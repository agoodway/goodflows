"""Exercise local retention, comparable runs and the regression exit code."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


binary = Path(__file__).with_name('goodflows').resolve()
rust = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    config = root / 'goodflows.toml'

    def run(*args, code=0):
        p = subprocess.run([binary, *args, '--json'], cwd=root, capture_output=True, text=True, timeout=5)
        assert p.returncode == code, p
        return json.loads(p.stdout.splitlines()[-1])

    source = '''
[settings]
history=true
history_dir='records'
parallelism=1
[environments.ci.settings]
history=true
[[jobs]]
name='first'
command='sleep .04'
[[jobs]]
name='other'
command='true'
[[jobs]]
name='join'
depends_on=['first']
command='test ! -f fail'
'''
    config.write_text(source)
    assert 'history_file' not in run('run', '--no-history')
    assert run('history', code=2)['code'] == 'no_history'
    run('run', '--env=ci')
    run('run', '--parallelism=2')
    run('run', '--jobs=other')
    assert run('history', '--env=ci')['runs'] == 1

    # Use measured waits but fix durations to exercise both threshold boundaries exactly.
    for ms in [400, 500, 550, 600]:
        summary = run('run')
        path = Path(summary['history_file'])
        assert path.parent == root / 'records/default' and not path.stat().st_mode & 0o077
        doc = json.loads(path.read_text())
        stamp = doc['started_at'].replace('-', '').replace(':', '')
        assert path.name == f"{stamp}-{summary['run_id']}.json"
        assert doc['run_id'] == summary['run_id'] and doc['schema_version'] == 1
        assert 'graph' not in doc and 'ci' not in doc
        first, other, join = doc['results']
        assert not {'outputs', 'stdout_log', 'stderr_log', 'stdout_tail', 'stderr_tail'} & first.keys()
        assert first['commands'][0]['wall_ms'] >= 30
        assert other['queued_ms'] >= 30 and join['blocked_ms'] >= 30
        doc['duration_ms'] = 1000
        first['duration_ms'] = ms
        other['duration_ms'] = join['duration_ms'] = 10
        path.write_text(json.dumps(doc))
        if ms == 550:
            assert run('history', '--fail-on-regression')['status'] == 'insufficient_data'
    report = run('history')
    assert report['runs'] == 6 and report['baseline_runs'] == 3
    assert report['regressed'] and not report['workflow']['regressed']
    job = next(j for j in report['jobs'] if j['name'] == 'first')
    assert job['duration'] == dict(current_ms=600, median_ms=500, p95_ms=550, delta_ms=100, regressed=True)
    assert run('history', '--fail-on-regression', code=1) == report
    for flag in ['--regression-percent=21', '--min-delta-ms=101']:
        assert not run('history', '--fail-on-regression', flag)['regressed']
    assert run('last') == summary
    (root / 'fail').touch()
    run('run', code=1)
    assert run('history', '--fail-on-regression')['status'] == 'latest_failed'
    (root / 'fail').unlink()

    sibling = path.with_name('blood-not-a-run.json')
    sibling.write_text('untouched')
    legacy = path.rename(path.with_name(f"blood-{doc['run_id']}.json"))
    original = legacy.read_bytes()
    assert run('history')['runs'] == 7
    # Retention uses names, not mtimes. Legacy files are readable but outside both caps.
    newest_name = max(path.parent.glob('????????T??????Z-*.json'))
    os.utime(newest_name, (1, 1))
    current = Path(run('run', '--history-runs=2')['history_file'])
    assert set(path.parent.glob('????????T??????Z-*.json')) == {newest_name, current}
    newest = Path(run('run', '--history-bytes=1')['history_file'])
    assert run('history')['runs'] == 2 and sibling.read_text() == 'untouched'
    assert legacy.read_bytes() == original and run('history')['baseline_runs'] == 1
    if rust:
        subprocess.run([rust, 'run', '--history-runs=1', '--json'], cwd=root, check=True,
                       capture_output=True, timeout=5)
        assert not newest.exists() and run('history')['runs'] == 2
        newest = Path(run('run', '--history-runs=1')['history_file'])
        assert run('history')['runs'] == 2 and legacy.read_bytes() == original
    mismatched = newest.rename(newest.with_name('20000101T000000Z-' + newest.name[17:]))
    assert run('history', code=2)['type'] == 'error'
    mismatched.rename(newest)
    newest.write_text('{')
    assert run('history', code=2)['type'] == 'error'

    calls = '''
[[jobs]]
name='call'
workflow='suite'
[[workflows.suite.jobs]]
name='test'
partitions=2
[[workflows.suite.jobs.steps]]
id='base'
command='true'
[[workflows.suite.jobs.steps]]
id='extra'
condition='test -f extra'
command='echo extra'
'''
    config.write_text(calls)
    if rust:
        def graphs(cli):
            result = subprocess.run([cli, 'run', '--jobs=call', '--json'], cwd=root,
                                    capture_output=True, text=True, timeout=5, check=True)
            return {e['workflow']: e['graph_sha256'] for e in map(json.loads, result.stdout.splitlines())
                    if e['type'] == 'summary'}

        expected = graphs(rust)
        assert set(expected) == {'default', 'suite'} and graphs(binary) == expected
        config.write_text(calls.replace("name='call'", "name='call'\ncondition='false'"))
        skipped = graphs(rust)
        assert set(skipped) == {'default'} and graphs(binary) == skipped
        config.write_text(calls)
    for _ in range(2):
        parent = run('run', '--history-dir=calls')
    assert run('history', '--history-dir=calls')['baseline_runs'] == 1
    child = run('history', 'suite', '--history-dir=calls')
    assert sorted(j['partition']['index'] for j in child['jobs']) == [1, 2]
    (root / 'extra').touch()
    changed = run('run', '--history-dir=calls')
    assert changed['graph_sha256'] == parent['graph_sha256']
    assert run('history', '--history-dir=calls')['baseline_runs'] == 0
    config.write_text(calls.replace('echo extra', 'echo changed'))
    run('run', '--history-dir=calls')
    assert run('history', '--history-dir=calls')['baseline_runs'] == 0
    config.write_text("[[jobs]]\nname='skip'\ncondition='false'\ncommand='exit 1'\n")
    run('run', '--history')
    assert run('history', '--fail-on-regression')['status'] == 'no_work'

    config.write_text('''[settings]
parallelism=2
[[jobs]]
name='busy'
command="python3 -c 'import time; data=bytearray(24*1024*1024); sum(range(6000000)); time.sleep(.4)'"
[[jobs]]
name='idle'
command='sleep .5'
''')
    measured = run('run', '--history')
    busy, idle = [row['commands'][0] for row in measured['results']]
    assert busy['cpu_user_ms'] > idle['cpu_user_ms'] and busy['cpu_system_ms'] >= 0
    if Path('/proc/meminfo').exists():
        host = measured['host']
        assert 0 <= host['mem_available_bytes'] <= host['mem_total_bytes']
        assert busy['peak_rss_bytes'] > 24 * 1024 * 1024 > idle['peak_rss_bytes']

print('Local history, retention and regression checks passed')

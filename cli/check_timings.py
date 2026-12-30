"""Check report analysis and the assignments real partition commands receive."""

import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


binary = Path(__file__).with_name('goodflows').resolve()


def report(path, tests, complete=True):
    rows = [dict(event='suite_started', format='test-timings/1', started_at='2026-11-01T00:00:00Z',
                 runner=dict(name='jest', version='30'), partition=None, partition_count=None,
                 seed=None, filters=dict(include=[], exclude=[]))]
    for index, (file, duration) in enumerate(tests, 1):
        test = dict(group='suite', path=[], name=f'case {index}', file=file, line=None,
                    execution_id=index, started_offset_us=0)
        rows.append(dict(test, event='test_started'))
        rows.append(dict(test, event='test_finished', duration_us=duration, outcome='passed'))
    if complete:
        rows.append(dict(event='suite_finished', duration_us=None, counts={}, aborted=False,
                         unfinished_tests=0, unfinished_groups=0))
    path.write_text(''.join(json.dumps(dict(row, report_id=path.stem, suite_id='unit', received_offset_us=i))
                            + '\n' for i, row in enumerate(rows)))


with TemporaryDirectory() as tmp:
    root = Path(tmp)

    def run(*args, code=0):
        p = subprocess.run([binary, *args, '--json'], cwd=root, capture_output=True, text=True, timeout=5)
        assert p.returncode == code, p
        return json.loads(p.stdout.splitlines()[-1])

    report(root / 'first.jsonl', [('a', 4000), ('a', 6000), ('b', 8000), ('c', 3000), ('d d', 2000)])
    report(root / 'next.jsonl', [('a', 8000), (None, 13000)], complete=False)
    stats = run('timings', 'first.jsonl', 'next.jsonl', 'first.jsonl')
    assert stats['weights'] == {'a': 9000, 'b': 8000, 'c': 3000, 'd d': 2000}
    assert stats['duplicates'] == stats['unfinished_reports'] == 1
    assert stats['slowest'][0]['duration_us'] == 13000 and stats['finished_tests'] == 7

    config = root / 'goodflows.toml'
    source = '''
[environments.small.partitions]
test=1
[[jobs]]
name='test'
command='printf %s "$GOODFLOWS_PARTITION_FILES" > part$GOODFLOWS_PARTITION'
partitions={count=2,strategy='timings',files=['d d','b','a','c'],timings=['first.jsonl','next.jsonl']}
[[jobs]]
name='join'
depends_on=['test']
command='test -f part1 && test -f part2'
[[jobs]]
name='other'
command='true'
'''
    config.write_text(source)
    preview = run('run', '--dry-run', '--jobs=join')['jobs']
    assert [job['name'] for job in preview] == ['test', 'test', 'join']
    assert not (root / 'part1').exists() and not (root / 'part2').exists()
    result = run('run', '--jobs=join')['results']
    for i, files in enumerate([['a', 'd d'], ['b', 'c']], 1):
        assert json.loads((root / f'part{i}').read_text()) == files
        assert preview[i-1]['assignment'] == result[i-1]['assignment']
        assert result[i-1]['assignment'] == dict(files=files, estimated_us=11000)
    assert run('last')['results'] == result
    config.write_text(source.replace("'c'", "'new'"))
    solo = run('run', '--jobs=test', '--env=small')['results']
    assert len(solo) == 1 and solo[0]['assignment'] == dict(files=['a', 'b', 'new', 'd d'], estimated_us=27000)
    config.write_text(source.replace("'c'", "'a'"))
    assert run('run', code=2)['type'] == 'error'
    config.write_text(source.replace(",timings=['first.jsonl','next.jsonl']", ''))
    cold = run('run', '--jobs=test')['results']
    assert [r['assignment']['files'] for r in cold] == [['a', 'c'], ['b', 'd d']]
    config.write_text(source)
    report(root / 'first.jsonl', [('a', -1)])
    assert run('timings', 'first.jsonl', code=2)['code'] == 'invalid_timings'
    assert run('run', code=2)['type'] == 'error'
    assert run('run', '--jobs=other')['passed'] == 1

print('Blood timing and partition checks passed')

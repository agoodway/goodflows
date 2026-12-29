"""Compare live text and replay the same Rust records through both CLIs."""

import json
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory


blood = Path(__file__).with_name('goodflows').resolve()
rust = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else blood.parents[2] / 'target/debug/goodflows'

partitioned = '''[settings]
parallelism=1
fail_fast=false
[[jobs]]
name='test é'
partitions=2
steps=[{id='one',command='echo hi; echo out; test "$GOODFLOWS_PARTITION" != 1'}]
[[jobs]]
name='after'
depends_on=['test é']
command='true'
'''
nested = '''[[jobs]]
name='call'
workflow='suite'
[[workflows.suite.jobs]]
name='slow'
command='sleep 5'
timeout_secs=1
'''
verbose = '''[[jobs]]
name='verbose'
command='printf "%012000d" 1; exit 7'
'''


def run(binary, *args):
    result = subprocess.run([binary, *args], cwd=root, capture_output=True, text=True, timeout=8)
    assert result.returncode == 1, (args, result.stderr, result.stdout[:500])
    return result.stdout


def live(text):
    # Replay checks column alignment with identical timings. Separate runs can
    # differ in both the number of digits and the padding on skipped rows.
    events, report = text.split('\n\n', 1)
    assert report.startswith('default  FAILED')
    return re.sub(r'\d+ms', 'Nms', events)


for config, flags in [(partitioned, ['--output=stream']), (partitioned, ['--output=failures']),
                      (nested, []), (verbose, ['--log-dir=logs'])]:
    with TemporaryDirectory() as root:
        Path(root, 'goodflows.toml').write_text(config)
        expected = run(rust, 'run', *flags)
        assert run(blood, 'last') == run(rust, 'last')
        assert list(map(json.loads, run(blood, 'last', '--json').splitlines())) == list(
            map(json.loads, run(rust, 'last', '--json').splitlines()))
        if config == partitioned:
            actual = run(blood, 'run', *flags)
            assert live(actual) == live(expected), (actual, expected)

print('Live output and replay match Rust')

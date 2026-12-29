"""Compare live text and replay the same Rust records through both CLIs."""

import json
import os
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


def invoke(binary, *args, code=1, env=None):
    result = subprocess.run([binary, *args], cwd=root, capture_output=True, text=True, timeout=8, env=env)
    assert result.returncode == code, (args, result.returncode, result.stderr, result.stdout[:1000])
    return result


def run(binary, *args):
    result = invoke(binary, *args)
    return result.stdout


def summary(binary, *args, code=1, env=None):
    rows = list(map(json.loads, invoke(binary, *args, '--json', code=code, env=env).stdout.splitlines()))
    return [row for row in rows if row['type'] == 'summary'][-1]


def error(binary, *args, expected):
    rows = list(map(json.loads, invoke(binary, *args, '--json', code=2).stdout.splitlines()))
    assert len(rows) == 1 and rows[0]['type'] == 'error' and rows[0]['code'] == expected, rows
    return rows[0]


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

with TemporaryDirectory() as root:
    Path(root, 'goodflows.toml').write_text(partitioned)
    for args in [('last',), ('run', '--failed'), ('run', 'ci', '--failed')]:
        expected = error(rust, *args, expected='no_last_run')
        actual = error(blood, *args, expected='no_last_run')
        for key in ['message', 'hint', 'schema_version']:
            assert actual[key] == expected[key], (actual, expected)
        text = invoke(blood, *args, code=2)
        assert expected['message'] in text.stderr and expected['hint'] in text.stderr
        assert 'no previous local run' in text.stderr
    for flags in [('--jobs=after',), ('--require-complete',)]:
        error(blood, 'run', '--failed', *flags, expected='usage')


retry_config = ("[environments.staging.settings]\nparallelism=2\n"
                "[workflows.ci]\nrequire_passed=['after']\n"
                + partitioned.replace('[[jobs]]', '[[workflows.ci.jobs]]'))
for diagnostic in [False, True]:
    with TemporaryDirectory() as root:
        config = Path(root, 'goodflows.toml')
        config.write_text(retry_config)
        flags = ['--no-require-passed'] if diagnostic else ['--require-passed=test é']
        summary(rust, 'run', 'ci', '--env=staging', '--base-only', *flags)
        rust_record = Path(root, '.goodflows/last/goodflows.toml.json')
        original = rust_record.read_bytes()
        for extra, code in [(['--env=prod'], 'no_last_run'), (['--reject-overrides'], 'usage')]:
            error(blood, 'run', '--failed', *extra, expected=code)
        config.write_text(retry_config.replace("require_passed=['after']", 'require_passed=[]'))
        error(blood, 'run', '--failed', expected='required_jobs_changed')
        config.write_text(retry_config)
        for _ in range(2):
            retried = summary(blood, 'run', '--failed')
            assert retried['workflow'] == 'ci' and retried['environment'] == 'staging'
            assert retried['execution']['config_mode'] == 'base_only'
            assert retried['execution']['scope'] == ('diagnostic' if diagnostic else 'retry')
            assert retried['requirements']['sources']['cli'] == ([] if diagnostic else ['test é'])
            assert [row['name'] for row in retried['results']] == ['test é', 'test é', 'after']
        assert rust_record.read_bytes() == original
        summary(rust, 'run', 'ci')
        assert summary(blood, 'last')['execution']['config_mode'] == 'base_only'
        record = Path(root, '.goodflows/blood-last/goodflows.toml.json')
        for invalid in ['{', '{"summaries":[]}', None]:
            record.unlink()
            if invalid is None:
                record.symlink_to('missing.json')
            else:
                record.write_text(invalid)
            for args in [('last',), ('run', '--failed')]:
                error(blood, *args, expected='invalid_record')


with TemporaryDirectory() as root:
    Path(root, 'goodflows.toml').write_text("[reporting]\nproject='p'\nhistory=true\n" + partitioned)
    env = dict(os.environ, GOODFLOWS_URL='http://127.0.0.1:9', GOODFLOWS_API_KEY='test-key')
    summary(rust, 'run', '--require-reporting', env=env)
    Path(root, 'goodflows.toml').write_text(partitioned)
    error(blood, 'run', '--failed', expected='reporting_unavailable')
    assert not Path(root, '.goodflows/blood-last/goodflows.toml.json').exists()
print('Live output, replay and failed-run fallback match Rust records')

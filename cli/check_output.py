"""Check live output, replay and retries, optionally across CLI versions."""

import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

from check_reference import reference

blood = Path(__file__).with_name('goodflows').resolve()
rust = reference(blood)
peer = rust or blood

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
        reports = []
        for writer in [rust, blood] if rust else [blood]:
            reports.append(run(writer, 'run', *flags))
            saved = json.loads(Path(root, '.goodflows/last/goodflows.toml.json').read_bytes())
            if config == verbose:
                result = saved['summaries'][-1]['event']['results'][0]
                assert 'stdout_log' not in result and 'stderr_log' not in result
            replay = run(blood, 'last')
            rows = list(map(json.loads, run(blood, 'last', '--json').splitlines()))
            assert re.search(r'^default(?: \[[0-9a-f]+\])?  FAILED', replay, re.M), replay
            assert rows[-1]['workflow'] == 'default' and rows[-1]['exit_code'] == 1
            event = saved['summaries'][-1]['event']
            for key in ('run_id', 'outcome', 'duration_ms'):
                assert rows[-1][key] == event[key], key
            for result, stored in zip(rows[-1]['results'], event['results'], strict=True):
                assert all(result[key] == value for key, value in stored.items())
                if config == verbose:
                    assert result['stdout_log'] and result['stderr_log']
            if rust:
                assert replay == run(rust, 'last')
                assert rows == list(map(json.loads, run(rust, 'last', '--json').splitlines()))
        if config == partitioned:
            events = live(reports[-1])
            assert 'test é' in events
            if rust:
                assert events == live(reports[0]), reports

with TemporaryDirectory() as root:
    Path(root, 'goodflows.toml').write_text(partitioned)
    for args in [('last',), ('run', '--failed'), ('run', 'ci', '--failed')]:
        actual = error(blood, *args, expected='no_last_run')
        if rust:
            expected = error(rust, *args, expected='no_last_run')
            for key in ['message', 'hint', 'schema_version']:
                assert actual[key] == expected[key], (actual, expected)
        text = invoke(blood, *args, code=2)
        assert actual['message'] in text.stderr and actual['hint'] in text.stderr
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
        summary(peer, 'run', 'ci', '--env=staging', '--base-only', *flags)
        record = Path(root, '.goodflows/last/goodflows.toml.json')
        original = record.read_bytes()
        for extra, code in [(['--env=prod'], 'no_last_run'), (['--reject-overrides'], 'usage')]:
            error(blood, 'run', '--failed', *extra, expected=code)
        config.write_text(retry_config.replace("require_passed=['after']", 'require_passed=[]'))
        error(blood, 'run', '--failed', expected='required_jobs_changed')
        config.write_text(retry_config)
        assert record.read_bytes() == original
        for binary in [blood, rust] if rust else [blood]:
            retried = summary(binary, 'run', '--failed')
            assert retried['workflow'] == 'ci' and retried['environment'] == 'staging'
            assert retried['execution']['config_mode'] == 'base_only'
            assert retried['execution']['scope'] == ('diagnostic' if diagnostic else 'retry')
            assert retried['requirements']['sources']['cli'] == ([] if diagnostic else ['test é'])
            assert [row['name'] for row in retried['results']] == ['test é', 'test é', 'after']
            saved = json.loads(record.read_bytes())
            assert saved['schema_version'] == 1 and saved['exit_code'] == 1
            assert saved['summaries'][-1]['event']['run_id'] == retried['run_id']
            assert saved['enforcement'] == dict(diagnostic=diagnostic, config_mode='base_only',
                cli_required=[] if diagnostic else ['test é'], require_reporting=False, require_complete=False)
            assert summary(peer if binary == blood else blood, 'last') == retried

        # Native Blood records stored only delivery and completeness in enforcement.
        legacy = Path(root, '.goodflows/blood-last/goodflows.toml.json')
        legacy.parent.mkdir()
        saved['enforcement'] = dict(require_reporting=False, require_complete=False)
        legacy.write_text(json.dumps(saved))
        before = legacy.read_bytes()
        record.unlink()
        assert summary(blood, 'last') == retried
        assert not record.exists()
        assert summary(blood, 'run', '--failed')['execution']['config_mode'] == 'base_only'
        assert summary(peer, 'last')['requirements']['sources']['cli'] == ([] if diagnostic else ['test é'])
        assert legacy.read_bytes() == before
        latest = summary(peer, 'run', 'ci')
        assert summary(blood, 'last') == latest
        bad_flags = json.dumps(dict(saved, enforcement={'require_reporting': 'false'}))
        for invalid in ['{', '{"summaries":[]}', bad_flags, None]:
            record.unlink()
            if invalid is None:
                record.symlink_to('missing.json')
            else:
                record.write_text(invalid)
            for args in [('last',), ('run', '--failed')]:
                error(blood, *args, expected='invalid_record')


with TemporaryDirectory() as root:
    Path(root, 'custom ci.toml').write_text('''[workflows.ci]
require_passed=['lint', 'test']
[[workflows.ci.jobs]]
name='lint'
command='true'
[[workflows.ci.jobs]]
name='test'
condition={expression='false'}
command='true'
''')
    config = '--config=custom ci.toml'
    failed = summary(blood, 'run', 'ci', config, '--require-complete', '--reject-overrides')
    assert summary(peer, 'last', config) == failed
    assert '--require-complete' in failed['rerun_workflow_command']
    retried = summary(peer, 'run', config, '--failed')
    assert [row['name'] for row in retried['results']] == ['test']
    assert retried['execution']['config_mode'] == 'reject_overrides'
    assert 'rerun_workflow_command' not in retried


with TemporaryDirectory() as root:
    Path(root, 'goodflows.toml').write_text("[reporting]\nproject='p'\nhistory=true\n" + partitioned)
    env = dict(os.environ, GOODFLOWS_URL='http://127.0.0.1:9', GOODFLOWS_API_KEY='test-key')
    summary(peer, 'run', '--require-reporting', env=env)
    Path(root, 'goodflows.toml').write_text(partitioned)
    error(blood, 'run', '--failed', expected='reporting_unavailable')
    assert not Path(root, '.goodflows/blood-last/goodflows.toml.json').exists()
print('Live output, shared replay and retry, and legacy fallback match')

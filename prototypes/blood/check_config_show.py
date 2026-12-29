"""Check merged config, provenance and offline reporting against optional Rust CLI."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib


here = Path(__file__).resolve().parent
blood = here / 'goodflows'
rust = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    env = dict(os.environ, CI='', GITHUB_ACTIONS='', TEAM='team-1',
               SERVER='private-url', API_TOKEN='private-token')

    def show(*flags, code=0):
        def run(binary):
            p = subprocess.run([binary, 'config', 'show', *flags], cwd=root, env=env,
                               capture_output=True, text=True, timeout=5)
            for secret in ('private-url', 'private-token', 'private/slug'):
                assert secret not in p.stdout + p.stderr
            assert p.returncode == code, (flags, p.stdout, p.stderr)
            if '--json' not in flags:
                return p.stdout
            event = json.loads(p.stdout)
            return event['code'] if code else event

        result = run(blood)
        if rust:
            expected = run(rust)
            assert result == expected, (flags, result, expected)
        return result

    base = root / 'goodflows.toml'
    repo = root / 'goodflows.repo.toml'
    local = root / 'goodflows.local.toml'
    base.write_bytes((here / 'demo.toml').read_bytes())
    repo.write_bytes((here / 'demo.repo.toml').read_bytes())
    assert show('--json')['reporting'] is None
    assert '[[workflows.ci.jobs.steps]]' in show('--sources')
    alias = root / 'alias.toml'
    alias.symlink_to(base.name)
    assert show('--config', alias.name, '--sources', '--json')['layers'][1]['path'] == str(repo.resolve())
    alias.unlink()

    base.write_text('''
require_passed = ['test.one']
[reporting]
project = 'literal'
url_env = 'SERVER'
token_env = 'API_TOKEN'
[[jobs]]
name = 'test.one'
condition = { shell = 'touch condition' }
steps = [{ id = 'check', command = 'touch command' }]
[workflows."ci.main"]
require_passed = ['build', 'check']
[[workflows."ci.main".jobs]]
name = 'check'
workflow = 'default'
[[workflows."ci.main".jobs]]
name = 'build'
command = 'true'
''')
    repo.write_text('''
[reporting]
project_env = 'TEAM'
[[jobs]]
name = 'test.one'
condition = { expression = 'true' }
command = 'echo "ok"'
[[jobs]]
name = 'second'
command = 'true'
''')
    local.write_text('''
require_passed = ['second']
[[jobs]]
name = 'test.one'
timeout_secs = 3
''')
    event = show('--json', '--sources')
    assert event['require_passed'] == {'default': ['second'], 'ci.main': ['build', 'check']}
    assert event['reporting']['project'] == 'team-1'
    origins = event['sources']
    assert origins['jobs."test.one".command'] == 'repo'
    assert origins['jobs."test.one".timeout_secs'] == 'local'
    assert origins['workflows."ci.main".jobs.build.name'] == 'base'
    assert not {'jobs."test.one".steps', 'jobs."test.one".condition.shell', 'reporting.project'} & origins.keys()
    assert tomllib.loads(show()) == event['config']
    assert 'project: team-1 from $TEAM (set)' in show('--sources')
    assert 'sources' not in show('--json')
    assert show('--json', '--reject-overrides', code=2) == 'overrides_rejected'
    assert 'project: literal (literal)' in show('--base-only', '--sources')
    env.update(CI='true', TEAM='', API_TOKEN='')
    assert 'project: (none) from $TEAM (unset)' in show('--sources')
    assert show('--sources', '--json')['layers'][-1]['state'] == 'skipped_ci'
    env['TEAM'] = 'private/slug'
    assert show('--json', code=2) == 'config_invalid'
    repo.unlink()
    assert show('--reject-overrides', '--json')['config_mode'] == 'reject_overrides'
    assert set(root.iterdir()) == {base, local}

print('config show checks passed')

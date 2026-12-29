"""Exercise config creation in disposable projects. Optionally compare with Rust."""

import json
import os
from pathlib import Path
import pty
import subprocess
import sys
from tempfile import TemporaryDirectory


blood = Path(__file__).with_name('goodflows').resolve()
rust = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    config = root / 'goodflows.toml'

    def run(*args, binary=blood, code=0, answer=''):
        p = subprocess.run([binary, *args, '--json'], cwd=root, text=True, input=answer,
                           capture_output=True, timeout=5)
        assert p.returncode == code, (args, p.stdout, p.stderr)
        return json.loads(p.stdout.splitlines()[-1])

    def terminal(answers, *args):
        master, slave = pty.openpty()
        try:
            os.write(master, answers.encode())
            result = subprocess.run([blood, 'init', *args], cwd=root, stdin=slave,
                                    capture_output=True, text=True, timeout=3)
            assert result.returncode == 0, (args, result.stdout, result.stderr)
            return result
        finally:
            os.close(master)
            os.close(slave)

    for marker, template, names in [('', 'generic', ['check']),
                                    ('Cargo.toml', 'rust', ['fmt', 'clippy', 'test', 'doc']),
                                    ('mix.exs', 'elixir', ['fmt', 'compile', 'test']),
                                    ('go.mod', 'go', ['fmt', 'vet', 'test']),
                                    ('package.json', 'node', ['format:check', 'test', 'build'])]:
        if marker:
            (root / marker).write_text('{"scripts":{"build":"a","test":"b","dev":"c","format:check":"d"}}')
        event = run('init')
        assert event == dict(type='config_written', schema_version=1, template=template, path=config.name)
        text = config.read_text()
        assert 'every logical CPU' in text and 'machine size' in text
        if template == 'elixir':
            assert text.count('MIX_ENV') == 1
            assert '# [settings.env] applies to every workflow; override per workflow with [workflows.NAME.settings.env]' in text
        else:
            assert '[settings.env]' not in text
        plan = run('list')
        assert [job['name'] for job in plan['jobs']] == names
        assert plan['settings']['workdir'] == str(root)
        if template == 'generic':
            assert run('run', code=1)['failed'] == 1
        if rust:
            assert run('list', binary=rust)['jobs'] == plan['jobs']
            config.unlink()
            assert run('init', binary=rust) == event
            assert run('list') == plan
        config.unlink()
        if marker:
            (root / marker).unlink()

    assert run('init', '--interactive', code=2, answer='\n\n\n\nyes\n')['code'] == 'usage'
    assert not config.exists()
    (root / 'Cargo.toml').touch()
    result = terminal('\n\n\nyes\n', '--interactive')
    assert '[rust]' in result.stderr and config.read_text() in result.stderr
    assert result.stdout.strip() == 'Wrote goodflows.toml (rust template)'
    assert 'parallelism =' not in config.read_text()

    target = 'fresh/checks.toml'
    for answers in ('\x04', '\n\n\n\x04', '\n\n\nn\n', '\n\n\n\n'):
        result = terminal(answers, '--interactive', '--config', target, '--json')
        assert json.loads(result.stdout) == dict(type='init_cancelled', schema_version=1, path=target)
        assert not (root / 'fresh').exists()

    config.write_text('keep')
    config.chmod(0o600)
    (root / 'go.mod').touch()
    for extra in ([], ['--force']):
        result = terminal('2\nno\n', '--interactive', '--template=go', '--workflow', 'ci', '--json', *extra)
        assert json.loads(result.stdout)['type'] == 'init_cancelled'
        assert result.stderr.count('Overwrite') == 1 and 'go test' in result.stderr
        assert config.read_text() == 'keep'

    command = 'echo "Hello"; touch forbidden'
    answers = '\nunknown\ngeneric\n' + 'x' * 65 + f'\nci\n0\n-1\nbad\n3\n{command}\nYeS\n'
    result = terminal(answers, '--interactive', '--json')
    assert 'rust, go' in result.stderr and result.stderr.count('Template (') == 3
    assert result.stderr.count('Workflow name') == 2 and result.stderr.count('Parallelism [') == 4
    assert result.stderr.count('Overwrite') == 1 and config.read_text() in result.stderr
    assert json.loads(result.stdout) == dict(type='config_written', schema_version=1,
                                             path=config.name, template='generic')
    assert config.stat().st_mode & 0o777 == 0o600 and not (root / 'forbidden').exists()
    plan = run('list', 'ci')
    assert plan['settings']['parallelism'] == 3 and plan['jobs'][0]['command'] == command
    config.write_text('keep')
    assert run('init', code=2)['code'] == 'config_exists'
    assert '--template' in run('init', '--force', code=2)['message']
    assert run('init', '--force', '--template=go', '--config', '', code=2)['code'] == 'usage'
    assert config.read_text() == 'keep'
    for flag in ('--dry-run', '--template=unknown', '--workflow=', '--jobs=test'):
        assert run('init', '--force', flag, code=2)['code'] == 'usage'
        assert config.read_text() == 'keep'

    # A partial yes on a still-open pipe must neither block nor grant permission.
    reader, writer = os.pipe()
    try:
        os.write(writer, b'y')
        result = subprocess.run([blood, 'init', '--template=rust'], cwd=root, stdin=reader,
                                capture_output=True, timeout=3)
        assert result.returncode == 2 and config.read_text() == 'keep'
    finally:
        os.close(reader)
        os.close(writer)
    result = terminal('n\n', '--json')
    assert 'Overwrite?' in result.stderr and json.loads(result.stdout)['type'] == 'init_cancelled'
    assert config.read_text() == 'keep'
    run('init', '--template', 'go', answer=' YeS \r\n')
    assert config.stat().st_mode & 0o777 == 0o600
    assert 'go test' in config.read_text()
    path = 'nested/config/checks.toml'
    name = 'ci."quoted"'
    run('init', '--template=elixir', '--workflow', name, '--config', path)
    plan = run('list', name, '--config', path)
    assert plan['settings']['workdir'] == str(root) and plan['settings']['env'] == {'MIX_ENV': 'test'}

    config.unlink()
    config.symlink_to(path)
    run('init', '--template=generic', '--force')
    assert config.is_symlink() and run('list')['settings']['workdir'] == str(root)
    (root / 'alias').symlink_to('nested/config')
    run('init', '--template=generic', '--config', 'alias/new/checks.toml')
    assert run('list', '--config', 'alias/new/checks.toml')['settings']['workdir'] == str(root)
    config.unlink()

    manifest = root / 'package.json'
    for bad in ('{', '{}', '{"scripts":{"test":" "}}', '{"scripts":{"test":42}}'):
        manifest.write_text(bad)
        run('init', '--template=node', '--config', 'new/config.toml', code=2)
        assert not (root / 'new').exists()
    manifest.write_text('{"scripts":{"lint":"touch forbidden"}}')
    for lock, manager in [('pnpm-lock.yaml', 'pnpm'), ('yarn.lock', 'yarn'),
                          ('bun.lockb', 'bun'), ('npm-shrinkwrap.json', 'npm')]:
        (root / lock).touch()
        run('init', '--template=node', '--force')
        assert run('list')['jobs'][0]['command'] == f'{manager} run lint'
        (root / lock).unlink()
    before = config.read_bytes()
    (root / 'bun.lock').touch()
    (root / 'package-lock.json').touch()
    run('init', '--template=node', '--force', code=2)
    assert config.read_bytes() == before and not (root / 'forbidden').exists()

print('Blood initialization checks passed')

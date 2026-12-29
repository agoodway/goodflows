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

    for marker, template, names in [('', 'generic', ['check']),
                                    ('Cargo.toml', 'rust', ['fmt', 'clippy', 'test', 'doc']),
                                    ('mix.exs', 'elixir', ['fmt', 'compile', 'test']),
                                    ('go.mod', 'go', ['fmt', 'vet', 'test']),
                                    ('package.json', 'node', ['format:check', 'test', 'build'])]:
        if marker:
            (root / marker).write_text('{"scripts":{"build":"a","test":"b","dev":"c","format:check":"d"}}')
        event = run('init')
        assert event == dict(type='config_written', schema_version=1, template=template, path=config.name)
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

    config.write_text('keep')
    config.chmod(0o600)
    (root / 'Cargo.toml').touch()
    (root / 'go.mod').touch()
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
    master, slave = pty.openpty()
    try:
        os.write(master, b'n\n')
        result = subprocess.run([blood, 'init', '--json'], cwd=root, stdin=slave,
                                capture_output=True, timeout=3)
        assert b'Overwrite?' in result.stderr and json.loads(result.stdout)['type'] == 'init_cancelled'
        assert result.returncode == 0 and config.read_text() == 'keep'
    finally:
        os.close(master)
        os.close(slave)
    run('init', '--template', 'go', answer=' YeS \r\n')
    assert config.stat().st_mode & 0o777 == 0o600
    assert 'go test' in config.read_text()
    path = 'nested/config/checks.toml'
    name = 'ci."quoted"'
    run('init', '--template=elixir', '--workflow', name, '--config', path)
    plan = run('list', name, '--config', path)
    assert plan['settings']['workdir'] == str(root) and plan['settings']['env'] == {'MIX_ENV': 'test'}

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

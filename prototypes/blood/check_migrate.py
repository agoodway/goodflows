"""Exercise offline migration and rollback in disposable projects."""

import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory


blood = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).with_name('goodflows')).resolve()


def limit_writes():
    # Overrides fit but the base fails partway through writing its staging file.
    signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
    resource.setrlimit(resource.RLIMIT_FSIZE, (128, 128))


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    base, repo, local = [root / name for name in ('.goodflows.toml', '.goodflows.repo.toml', '.goodflows.local.toml')]
    sources = [base, repo, local]

    def run(*args, code=0, preexec_fn=None):
        result = subprocess.run([blood, 'migrate', *args], cwd=root, capture_output=True, text=True,
                                timeout=5, env=dict(os.environ, CI='true'), preexec_fn=preexec_fn)
        assert result.returncode == code, (args, result)
        assert 'private-value' not in result.stdout + result.stderr
        assert not (root / 'ran').exists()
        return json.loads(result.stdout) if '--json' in args else result.stdout

    assert run('--json', code=2)['code'] == 'missing_config'
    base.write_bytes(b'# private-value ' + b'x' * 128 + b'\r\n[[jobs]]\r\nname="check"\r\ncommand="touch ran"\r\n')
    for name in sources:
        visible = root / name.name[1:]
        visible.write_text('untouched')
        assert run('--json', code=2)['code'] == 'config_exists'
        assert visible.read_text() == 'untouched'
        visible.unlink()
        visible.symlink_to('missing')
        run('--dry-run', code=2)
        assert visible.is_symlink()
        visible.unlink()
    repo.symlink_to(base)
    run(code=2)
    repo.unlink()
    os.mkfifo(repo)
    run(code=2)
    repo.unlink()
    repo.mkdir()
    run(code=2)
    repo.rmdir()
    assert set(root.iterdir()) == {base}

    repo.write_text('[settings]\nparallelism=-1')
    local.write_text('[settings]\nparallelism=2')
    run('--dry-run', code=2)  # A local fix must not hide a broken CI config.
    repo.write_text('[[jobs]]\nname="check"\ntimeout_secs=60\n')
    for invalid in ('[private-value', 'private-value=true', '[[jobs]]\nname="check"\ndepends_on=["private-value"]'):
        local.write_text(invalid)
        run('--dry-run', '--json', code=2)
        run(code=2)
        assert set(root.iterdir()) == set(sources)

    local.write_text('# private-value\n[settings]\nparallelism=1')
    base.chmod(0o400)
    local.chmod(0o600)
    original = {p: (p.read_bytes(), p.stat().st_mode) for p in sources}
    expected = [dict(source=p.name, target=p.name[1:]) for p in sources]
    preview = run('--json', '--dry-run')
    assert preview == dict(type='config_migration', schema_version=1, dry_run=True, files=expected)
    text = run('--dry-run')
    assert all(f'Would copy {p.name} -> {p.name[1:]}' in text for p in sources)
    assert set(root.iterdir()) == set(sources)
    run(code=2, preexec_fn=limit_writes)
    assert set(root.iterdir()) == set(sources)
    assert run('--json') == dict(preview, dry_run=False)
    run(code=2)
    for p in sources:
        dest = root / p.name[1:]
        assert not p.samefile(dest)
        assert original[p] == (p.read_bytes(), p.stat().st_mode) == (dest.read_bytes(), dest.stat().st_mode)
    assert len(list(root.iterdir())) == 6

print('migration checks passed')

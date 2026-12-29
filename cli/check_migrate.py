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

    # The earlier Blood layout used the BLAKE3 hash of "default".
    run_id = 'e83c7d08-b27d-401b-b696-650b5347028a'
    old = root / 'logs/blood-f78761cf8c3621e851097dff9a4b04633626e62e1f419444898fae02960d89ef' / run_id
    old.mkdir(parents=True)
    marker = old / '.blood-complete'
    marker.write_text(run_id)
    os.utime(marker, (0, 0))
    data = b'\xff' + bytes(300000) + b'end'
    (old / '001-check.stdout.log').write_bytes(data)
    stderr = old / '001-check.stderr.log'
    stderr.symlink_to(base)
    saved = root / '.goodflows/blood-last/goodflows.toml.json'
    saved.parent.mkdir(parents=True)
    event = dict(type='summary', run_id=run_id, log_dir=str(old), success=True,
                 results=[dict(name='check', started=True, status='passed')])
    original = json.dumps(dict(exit_code=0, summaries=[dict(workflow='default', interrupted=False, event=event)]))
    saved.write_text(original)
    args = ['--storage', '--log-dir', 'logs', '--json']
    run(*args, code=2)
    stderr.unlink()
    stderr.write_bytes(b'')
    target = root / 'logs' / ('19700101T000000Z-' + run_id)
    last = root / '.goodflows/last/goodflows.toml.json'
    preview = run(*args, '--dry-run')
    assert [f['target'] for f in preview['files']] == [str(target), str(last)]
    assert not target.exists() and not last.parent.exists()
    assert run(*args) == dict(preview, dry_run=False)
    assert (target / '001-check.stdout.log').read_bytes() == data
    assert (target / '.goodflows.lock').is_file()
    assert json.loads(last.read_bytes())['summaries'][0]['event']['log_dir'] == str(target)
    assert saved.read_text() == original and (old / '001-check.stdout.log').read_bytes() == data
    last.write_text('newer')
    assert run(*args)['files'] == [] and last.read_text() == 'newer'

print('migration checks passed')

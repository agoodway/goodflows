"""Exercise mixed-format retention and verification in a private checkout."""

import fcntl
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory


binary = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).with_name('goodflows')).resolve()
with TemporaryDirectory() as tmp:
    root = Path(tmp, 'repo')
    root.mkdir()
    store = Path(tmp, 'store')
    config = root / 'goodflows.toml'
    config.write_text('''[cache]
local_bytes=1
[workflows.build.cache]
local_bytes=70000
[environments.tiny.cache]
local_bytes=2
[[workflows.build.jobs]]
name='build'
command='test -d deps || (mkdir deps && cp fixture deps/data)'
[[workflows.build.jobs.caches]]
name='deps'
paths=['deps']
fallback=false
key.files=['lock']
''')

    def run(key, result='miss', compression='zstd', *args):
        shutil.rmtree(root / 'deps', ignore_errors=True)
        (root / 'lock').write_text(key)
        data = hashlib.shake_256(key.encode()).digest(32768)
        if key == 'large':
            data = data[:1024] * 2048 + b'last partial block'
        if result == 'exact':
            (root / 'fixture').unlink(missing_ok=True)
        else:
            (root / 'fixture').write_bytes(data)
        env = dict(HOME=tmp, XDG_CACHE_HOME=str(store), PATH='/bin:/usr/bin',
                   GOODFLOWS_CACHE_COMPRESSION=compression)
        p = subprocess.run([binary, 'run', 'build', '--json', *args], cwd=root, env=env,
                           capture_output=True, text=True, timeout=10)
        assert p.returncode == 0, p
        events = list(map(json.loads, p.stdout.splitlines()))
        restored = next(e for e in events if e['type'] == 'cache_restored')
        assert restored['result'] == result, events
        assert (root / 'deps/data').read_bytes() == data
        if result == 'exact':
            assert restored['tier'] == 'local', events
        else:
            assert any(e['type'] == 'cache_saved' for e in events), events
        assert not list(store.rglob('.tmp-*'))
        return events

    run('a', 'miss', 'gzip')
    a, = store.rglob('*.tgz')
    assert a.read_bytes().startswith(b'\x1f\x8b')
    run('b')
    b, = store.rglob('*.tar.zst')
    assert b.read_bytes().startswith(b'\x28\xb5\x2f\xfd')
    run('a', 'exact')
    run('c')
    assert a.exists() and not b.exists()
    c, = store.rglob('*.tar.zst')
    with a.open('rb') as held:
        fcntl.flock(held, fcntl.LOCK_SH)
        run('d', 'miss', 'zstd', '--env=tiny')
        assert a.exists() and not c.exists()
    run('e', 'miss', 'zstd', '--env=tiny')
    assert not a.exists()
    archive, = store.rglob('*.tar.zst')
    sidecar, = store.rglob('*.meta')
    meta = json.loads(sidecar.read_text())
    assert meta['size'] == archive.stat().st_size
    assert meta['sha256'] == hashlib.sha256(archive.read_bytes()).hexdigest()
    with archive.open('r+b') as out:
        out.write(b'bad')
    assert any(e['type'] == 'cache_warning' for e in run('e'))
    run('e', 'exact', 'gzip')
    for compression in ('gzip', 'zstd'):
        events = run('large', 'miss', compression, '--env=tiny')
        assert next(e['bytes'] for e in events if e['type'] == 'cache_saved') < 1048576
        run('large', 'exact')
        run('reset', 'miss', 'zstd', '--env=tiny')
    config.write_text(config.read_text().replace('local_bytes=2', 'local_bytes=0'))
    p = subprocess.run([binary, 'validate', 'build'], cwd=root, capture_output=True, text=True)
    assert p.returncode == 2 and 'local_bytes' in p.stdout + p.stderr, p

print('Local cache checks passed')

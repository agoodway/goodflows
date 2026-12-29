"""Exercise mixed-format retention and verification in a private checkout."""

import fcntl
import hashlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory

from check_reference import reference

binary = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).with_name('goodflows')).resolve()
peer = reference(binary, index=2) or binary

with TemporaryDirectory() as tmp:
    store = Path(tmp, 'store')
    env = dict(HOME=tmp, XDG_CACHE_HOME=str(store), PATH='/bin:/usr/bin')

    def checkout(name, url):
        repo = Path(tmp, name)
        subprocess.run(['git', 'init', '-q', repo], env=env, check=True)
        subprocess.run(['git', 'remote', 'add', 'origin', url], cwd=repo, env=env, check=True)
        (repo / 'goodflows.toml').write_text('''[[jobs]]
name='build'
command='test -d deps || (mkdir deps && cp fixture deps/data)'
[[jobs.caches]]
name='Build/deps'
paths=['deps']
key.files=['lock']
fallback=false
''')
        return repo

    def shared(cli, repo, key, compression, expected, tier):
        if tier != 'workdir':
            shutil.rmtree(repo / 'deps', ignore_errors=True)
        (repo / 'lock').write_text(key)
        if expected == 'miss':
            (repo / 'fixture').write_text(key)
        else:
            (repo / 'fixture').unlink(missing_ok=True)
        out = subprocess.check_output([cli, 'run', '--json'], cwd=repo, timeout=10,
                                      env=dict(env, GOODFLOWS_CACHE_COMPRESSION=compression))
        events = list(map(json.loads, out.splitlines()))
        hit = next(e for e in events if e['type'] == 'cache_restored')
        assert (hit['result'], hit['tier']) == (expected, tier), events
        assert (repo / 'deps/data').read_text() == key
        return (repo / '.goodflows/cache-stamps/%42uild%2Fdeps').read_bytes()

    a = checkout('one', 'git@EXAMPLE.com:Org/app.git')
    b = checkout('two', 'https://user@example.com/Org/app/')
    other = checkout('other', 'https://example.com/Org/other')
    project = store / 'goodflows' / hashlib.sha256(b'remote:example.com/Org/app').hexdigest()[:32]
    for writer, reader, key, fmt, opposite, suffix in [
        (binary, peer, 'one', 'zstd', 'gzip', '.tar.zst'),
        (peer, binary, 'two', 'gzip', 'zstd', '.tgz'),
    ]:
        stamp = shared(writer, a, key, fmt, 'miss', None)
        assert len(stamp) == 65 and stamp.endswith(b'\n')
        assert (project / (stamp.decode().strip() + suffix)).is_file()
        assert shared(reader, b, key, opposite, 'exact', 'local') == stamp
        assert shared(writer, b, key, opposite, 'exact', 'workdir') == stamp
    shared(binary, other, 'two', 'gzip', 'miss', None)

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

with TemporaryDirectory() as tmp:
    root = Path(tmp, 'checkout')
    home = Path(tmp, 'home')
    root.mkdir()
    home.mkdir()
    env = dict(HOME=str(home), PATH='/bin:/usr/bin', GOODFLOWS_CACHE_COMPRESSION='gzip')
    config = root / 'goodflows.toml'
    config.write_text("""[[workflows.other.jobs]]
name='a'
command='true'
[[workflows.other.jobs.caches]]
name='deps'
paths=['../deps']
[[jobs]]
name='b'
command='touch ran'
""")
    for args in [['validate'], ['list'], []]:
        p = subprocess.run([binary, *args], cwd=root, env=env, capture_output=True, text=True, timeout=5)
        assert p.returncode == 2 and not (root / 'ran').exists(), p
        assert "workflow 'other': job 'a': cache 'deps': path '../deps' must stay inside the workdir" in p.stderr, p

    template = "[[jobs]]\nname='tool'\ncommand='true'\n[[jobs.caches]]\nname='out'\npaths="
    for path in ['~', '~/', '~/.', '~//tmp', '~/../out', '~/private/.ssh/key', '~/.aws', '~/.gnupg',
                 '~/.cargo/*', '~/pkg[1]', '/absolute', 'src/../*', './.git/objects']:
        config.write_text(template + repr([path]))
        p = subprocess.run([binary, 'validate'], cwd=root, env=env, capture_output=True, timeout=5)
        assert p.returncode == 2, (path, p)

    config.write_text(template + repr(['out/**/pkg?', '~/.tool/pkg']))
    output = root / 'out/a/pkg1'
    output.parent.mkdir(parents=True)
    output.write_text('cached')
    tool = home / '.tool/pkg/tool'
    tool.parent.mkdir(parents=True)
    tool.write_text('tool')

    def restore(expected):
        result = subprocess.check_output([binary, 'run', '--json'], cwd=root, env=env, timeout=8)
        events = list(map(json.loads, result.splitlines()))
        hit = next(e for e in events if e['type'] == 'cache_restored')
        assert hit['result'] == expected, events
        assert not list(Path(tmp).rglob('.stage-*'))
        return events

    restore('present')
    tool.write_text('mine')
    restore('exact')
    assert tool.read_text() == 'mine'
    shutil.rmtree(root / 'out')
    outside = Path(tmp, 'outside')
    outside.mkdir()
    (root / 'out').symlink_to(outside)
    assert any(e['type'] == 'cache_warning' for e in restore('miss'))
    assert not list(outside.iterdir()) and tool.read_text() == 'mine'
    (root / 'out').unlink()
    restore('exact')
    assert output.read_text() == 'cached' and tool.read_text() == 'tool'

    # Valid transport checksum, but the archive attempts an undeclared home write.
    archive, = home.rglob('*.tgz')
    sidecar = archive.with_suffix('.meta')
    with tarfile.open(archive) as src:
        members = [(m, src.extractfile(m).read() if m.isfile() else b'') for m in src]
    with tarfile.open(archive, 'w:gz', format=tarfile.GNU_FORMAT) as dst:
        for member, data in members:
            if member.name == 'workdir/out/a/pkg1':
                member.name = 'home/.other/pkg1'
            dst.addfile(member, io.BytesIO(data))
    meta = json.loads(sidecar.read_text())
    sidecar.write_text(json.dumps(dict(meta, size=archive.stat().st_size,
                                       sha256=hashlib.sha256(archive.read_bytes()).hexdigest())))
    output.unlink()
    tool.write_text('mine')
    assert any(e['type'] == 'cache_warning' for e in restore('miss'))
    assert not (home / '.other').exists() and not output.exists() and tool.read_text() == 'mine'

print('Local cache checks passed')

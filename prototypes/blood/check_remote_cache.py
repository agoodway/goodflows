"""Test remote caching. Pass the debug Rust CLI to cross-read zstd and gzip archives."""

from base64 import b64encode
from collections import Counter
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Event, Lock, Thread
from urllib.parse import parse_qs, urlsplit


release = Path(__file__).with_name('goodflows').resolve()
contract = TemporaryDirectory()
subprocess.run([release.parent / 'sprite-test/build.sh', contract.name], check=True)
blood = Path(contract.name) / 'goodflows'
peer = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else blood
api = '/api/v1/projects/demo/caches/'
token = 'ck_synthetic_key'
entries = {}
requests = []
part_size = 512
payload = hashlib.shake_256(b'cache fixture').hexdigest(2048)
lock = Lock()


def ranges(size):
    return {f'bytes={start}-{min(start + part_size, size) - 1}': start
            for start in range(0, size, part_size)}


class CacheStore(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def respond(self, status, data, content_range=None):
        body = data if isinstance(data, bytes) else json.dumps(dict(data=data)).encode()
        self.send_response(status)
        if content_range:
            self.send_header('Content-Range', content_range)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        url = urlsplit(self.path)
        requests.append((self.command, url.path, self.headers.get('Authorization')))
        if url.path == '/object':
            if self.server.stall and self.headers.get('Range') != f'bytes=0-{part_size - 1}':
                self.server.downloading.set()
                self.connection.settimeout(5)
                self.connection.recv(1)
                return
            data = self.server.data
            requested = self.headers.get('Range')
            with lock:
                self.server.gets[requested] += 1
                attempt = self.server.gets[requested]
            if requested and self.server.mode != 'ignore-range':
                start = ranges(len(data)).get(requested)
                if start is None:
                    return self.respond(416, b'')
                if self.server.mode == 'retry' and start == part_size and attempt == 1:
                    return self.respond(503, b'')
                if self.server.mode == 'wrong-range' and start == part_size:
                    return self.respond(206, data[start:start + part_size], f'bytes 0-{part_size - 1}/{len(data)}')
                return self.respond(206, data[start:start + part_size],
                                    f'bytes {requested[6:]}/{len(data)}')
            return self.respond(200, data if not self.server.corrupt else b'!' + data[1:])
        query = parse_qs(url.query)
        if query.get('scope') != ['topic/cache']:
            return self.respond(400, {})
        for key, entry in entries.items():
            if url.path == api + 'entries/' + key or query.get('partial') == [entry['partial']]:
                self.server.data = entry['bytes']
                return self.respond(200, dict(key=key, partial=entry['partial'], size=entry['size'],
                                              sha256=entry['sha256'], download_url=origin + '/object?sig=test'))
        self.respond(404, {})

    def do_POST(self):
        requests.append((self.command, self.path, self.headers.get('Authorization')))
        if self.path.startswith(api + 'entries/'):
            self.server.key = self.path.split('/')[-1]
            body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            self.server.reservations.append(body.copy())
            if body['scope'] != 'topic/cache' or body.get('compression', 'zstd') != 'zstd':
                return self.respond(422, {})
            self.server.entry = body
            if 'parts' in body:
                parts = body['parts']
                if parts['size'] != part_size or len(parts['md5']) != len(ranges(body['size'])):
                    return self.respond(400, {})
                if self.server.mode == 'refuse':
                    return self.respond(422, b'{"errors":{"parts":["is not allowed"]}}')
                if self.server.mode == 'old-server':
                    return self.respond(422, b'{"errors":{"parts":["unknown"],"compression":["unknown"]}}')
                self.server.chunks = {}
                listed = []
                for i, md5 in enumerate(parts['md5']):
                    length = min(part_size, body['size'] - i * part_size)
                    headers = {'content-length': str(length), 'content-md5': md5}
                    listed.append(dict(number=i + 1, url=f'{origin}/part/{i + 1}?sig=test', headers=headers))
                if self.server.mode == 'wrong-md5':
                    listed[-1]['headers']['content-md5'] = b64encode(bytes(16)).decode()
                if self.server.mode == 'wrong-length':
                    listed[-1]['headers']['content-length'] = str(part_size)
                if self.server.mode == 'wrong-origin':
                    listed[-1]['url'] = listed[-1]['url'].replace('127.0.0.1', 'localhost')
                return self.respond(201, dict(upload_id='trial', upload_parts=listed))
            media = 'application/zstd' if 'compression' in body else 'application/gzip'
            self.respond(201, dict(upload_id='trial', upload_url=origin + '/object?sig=test',
                                   upload_headers={'content-type': media, 'x-test': 'signed'}))
        elif self.path == api + 'uploads/trial/commit':
            entry = self.server.entry
            if 'parts' in entry:
                entry['bytes'] = b''.join(self.server.chunks[i] for i in sorted(self.server.chunks))
            data = entry.get('bytes', b'')
            if len(data) != entry['size'] or hashlib.sha256(data).hexdigest() != entry['sha256']:
                return self.respond(400, {})
            entries[self.server.key] = entry
            self.respond(200, {})
        else:
            self.respond(404, {})

    def do_PUT(self):
        requests.append((self.command, self.path, self.headers.get('Authorization')))
        data = self.rfile.read(int(self.headers['Content-Length']))
        entry = self.server.entry
        if 'parts' in entry:
            number = int(urlsplit(self.path).path.split('/')[-1])
            md5 = b64encode(hashlib.md5(data).digest()).decode()
            if (self.path != f'/part/{number}?sig=test' or not 1 <= number <= len(entry['parts']['md5']) or
                    len(data) != min(part_size, entry['size'] - (number - 1) * part_size) or
                    self.headers.get('Content-MD5') != md5 or md5 != entry['parts']['md5'][number - 1]):
                return self.respond(400, {})
            with lock:
                self.server.puts[number] += 1
                retry = self.server.mode == 'retry' and number == 2 and self.server.puts[number] == 1
                if not retry:
                    self.server.chunks[number] = data
            return self.respond(503 if retry else 200, b'')
        if self.path != '/object?sig=test' or self.headers.get('x-test') != 'signed':
            return self.respond(400, {})
        entry['bytes'] = data
        self.respond(200, b'')


with ThreadingHTTPServer(('127.0.0.1', 0), CacheStore) as server:
    origin = f'http://127.0.0.1:{server.server_port}'
    server.corrupt = False
    server.stall = False
    server.downloading = Event()
    Thread(target=server.serve_forever, daemon=True).start()

    def reset(mode='normal'):
        entries.clear()
        server.mode = mode
        server.puts = Counter()
        server.gets = Counter()
        server.reservations = []

    def run(binary, lock, expected, content, *, readonly=False, credentials=True, dual=False, gzip=False, mixed=False):
        with TemporaryDirectory() as tmp:
            root = Path(tmp) / 'repo'
            root.mkdir()
            paths = ['deps']
            if mixed:
                paths += ['apps/[ab]*/**/lib', 'apps/a/lib', 'build/*.bin', '~/.tool/pkg']
                targets = [root / 'apps/a/lib/x', root / 'apps/beta/sub/lib/y', root / 'build/a.bin',
                           Path(tmp, '.tool/pkg/tool')]
                if expected == 'miss':
                    for target in targets:
                        target.parent.mkdir(parents=True, exist_ok=True)
                        target.write_text(target.name)
                else:
                    (root / 'build').mkdir()
                    (root / 'build/obsolete.bin').write_text('stale')
                    (root / 'build/keep.txt').write_text('mine')
            (root / 'goodflows.toml').write_text(f'''
[reporting]
project='demo'
[cache]
remote='goodflows'
token_env='CACHE_AUTH'
scope='env.BRANCH'
local={str(dual).lower()}
[environments.ro.cache]
write=false
[[jobs]]
name='build'
command='test -z "$CACHE_AUTH" && {{ test -d deps || {{ mkdir deps && cp mix.lock deps/built; }}; }}'
[[jobs.caches]]
name='deps'
paths={paths!r}
key.files=['**/m*x.l*ck', './apps//[a-c]*/**/lib[!0-3]?.lock', 'apps/a/lib4é.lock', 'apps.lock']
key.values=['env.PLATFORM']
''')
            (root / 'mix.lock').write_text(lock)
            # The two CLIs must hash the same paths in component order, once each.
            for name in ['apps.lock', 'apps/a/lib4é.lock', 'apps/beta/deep/lib7x.lock',
                         'apps/a/lib1x.lock', 'apps/z/lib7x.lock', 'goodflows/history/mix.lock']:
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(name)
            env = dict(PATH='/usr/bin:/bin', HOME=tmp, GOODFLOWS_URL=origin, BRANCH='topic/cache',
                       PLATFORM='x', GOODFLOWS_TEST_CACHE_PART_BYTES=str(part_size))
            if gzip:
                env['GOODFLOWS_CACHE_COMPRESSION'] = 'gzip'
            if dual:
                del env['BRANCH']
                subprocess.run(['git', 'init', '-q', '-b', 'topic/cache'], cwd=root, env=env, check=True)
            if credentials:
                env['CACHE_AUTH'] = token
            args = ['--env=ro'] if readonly else []
            if server.stall:
                def command(*argv):
                    return json.loads(subprocess.check_output([binary, *argv, '--json'], env=env, cwd=root, timeout=4))

                uid = command('run', '--detach')['run_id']
                assert server.downloading.wait(3)
                assert command('status', uid)['running'] == ['build']
                assert command('cancel', uid)['cancelled'] == ['build']
                assert not (root / 'deps/built').exists()
                assert not list(root.glob('.stage-*'))
                return
            p = subprocess.run([binary, 'run', '--json', *args], env=env, cwd=root,
                               capture_output=True, text=True, timeout=10)
            assert token not in p.stdout + p.stderr and 'sig=test' not in p.stdout + p.stderr
            assert p.returncode == 0, p
            events = [json.loads(line) for line in p.stdout.splitlines()]
            restored = next(e for e in events if e['type'] == 'cache_restored')
            assert restored['result'] == expected, events
            if expected != 'miss':
                assert restored['tier'] == 'remote'
            assert (root / 'deps/built').read_text() == content
            if mixed and expected == 'exact':
                assert all(target.read_text() == target.name for target in targets)
                assert not (root / 'build/obsolete.bin').exists()
                assert (root / 'build/keep.txt').read_text() == 'mine'
                assert not list(Path(tmp).rglob('.stage-*'))
            assert not list(root.glob('.stage-*'))
            if dual and expected == 'exact':
                count = len(requests)
                (root / 'deps/built').unlink()
                (root / 'deps').rmdir()
                again = subprocess.check_output([binary, 'run', '--json'], env=env, cwd=root, timeout=10)
                hit = next(e for e in map(json.loads, again.splitlines()) if e['type'] == 'cache_restored')
                assert hit['tier'] == 'local' and hit['result'] == 'exact' and len(requests) == count
                assert (root / 'deps/built').read_text() == content
            return events

    # A release must ignore the fixture's 512-byte part size, even on loopback.
    reset()
    run(release, payload, 'miss', payload)
    assert len(server.reservations) == 1 and 'parts' not in server.reservations[0]
    run(release, payload, 'exact', payload, readonly=True)
    assert server.gets == {None: 1}

    for writer, reader in [(blood, peer), (peer, blood)]:
        for gzip in (False, True):
            reset()
            run(writer, 'mixed', 'miss', 'mixed', gzip=gzip, mixed=True)
            run(reader, 'mixed', 'exact', 'mixed', gzip=gzip, mixed=True)
            reset()
            initial = run(writer, 'first', 'miss', 'first', gzip=gzip)
            assert len(entries) == 1 and any(e['type'] == 'cache_saved' and 'remote' in e['tiers'] for e in initial), initial
            entry = next(iter(entries.values()))
            assert 'parts' not in entry
            if gzip:
                assert 'compression' not in entry and entry['bytes'].startswith(b'\x1f\x8b')
            else:
                assert entry['compression'] == 'zstd' and entry['bytes'].startswith(b'\x28\xb5\x2f\xfd')
            run(reader, 'first', 'exact', 'first', gzip=not gzip)
            count = len(requests)
            run(reader, 'second', 'fallback', 'first', readonly=True, gzip=gzip)
            assert all(method == 'GET' for method, _, _ in requests[count:])
            assert server.gets == {None: 2}

            reset('retry')
            saved = run(writer, payload, 'miss', payload, gzip=gzip)
            assert len(entries) == 1, saved
            size = next(iter(entries.values()))['size']
            assert size >= 4 * part_size and size % part_size, size
            expected = list(ranges(size))
            assert server.puts == Counter([*range(1, len(expected) + 1), 2]), server.puts
            run(reader, payload, 'exact', payload, readonly=True, gzip=gzip)
            assert server.gets == Counter([*expected, expected[1]]), server.gets
        if peer == blood:
            break

    for mode in ('wrong-md5', 'wrong-length', 'wrong-origin', 'old-server'):
        reset(mode)
        count = len(requests)
        rejected = run(blood, payload, 'miss', payload)
        assert len(server.reservations) == 1 and 'parts' in server.reservations[0]
        assert not any(method == 'PUT' or path.endswith('/commit') for method, path, _ in requests[count:])
        assert any(e['type'] == 'cache_warning' for e in rejected), rejected

    reset('refuse')
    saved = run(blood, payload, 'miss', payload)
    assert len(entries) == 1 and len(server.reservations) == 2, saved
    first, second = server.reservations
    assert 'parts' in first and second == {k: v for k, v in first.items() if k != 'parts'}
    assert second['compression'] == 'zstd' and not server.puts
    server.mode = 'ignore-range'
    run(blood, payload, 'exact', payload, readonly=True)
    assert server.gets == {f'bytes=0-{part_size - 1}': 1}, server.gets
    server.mode = 'wrong-range'
    server.gets.clear()
    rejected = run(blood, payload, 'miss', payload, readonly=True)
    assert any(e['type'] == 'cache_warning' for e in rejected)
    assert server.gets[f'bytes={part_size}-{2 * part_size - 1}'] == 3
    server.stall = True
    run(blood, payload, None, None)
    server.stall = False
    server.downloading.clear()

    reset()
    both = run(blood, 'first', 'miss', 'first', dual=True)
    assert next(e['tiers'] for e in both if e['type'] == 'cache_saved') == ['local', 'remote'], both
    run(blood, 'first', 'exact', 'first', dual=True)
    server.corrupt = True
    corrupt = run(blood, 'first', 'miss', 'first', readonly=True)
    assert any(e['type'] == 'cache_warning' for e in corrupt)
    count = len(requests)
    offline = run(blood, 'second', 'miss', 'second', credentials=False)
    assert len(requests) == count and any(e['type'] == 'cache_remote_unavailable' for e in offline)
    server.stall = True
    run(blood, 'first', None, None)
    for _, path, auth in requests:
        assert auth == ('Bearer ' + token if path.startswith(api) else None)
    server.shutdown()

print(f'Remote cache checks passed: {blood} and {peer}')

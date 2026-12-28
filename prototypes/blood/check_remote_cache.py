"""Test single-object remote caching. Pass the Rust CLI to cross-read gzip archives."""

import hashlib
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Event, Thread
from urllib.parse import parse_qs, urlsplit


blood = Path(__file__).with_name('goodflows').resolve()
peer = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else blood
api = '/api/v1/projects/demo/caches/'
token = 'ck_synthetic_key'
entries = {}
requests = []


class CacheStore(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def respond(self, status, data):
        body = data if isinstance(data, bytes) else json.dumps(dict(data=data)).encode()
        self.send_response(status)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        url = urlsplit(self.path)
        requests.append((self.command, url.path, self.headers.get('Authorization')))
        if url.path == '/object':
            if self.server.stall:
                self.server.downloading.set()
                self.connection.settimeout(5)
                self.connection.recv(1)
                return
            data = self.server.data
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
            if body['scope'] != 'topic/cache' or body.get('compression'):
                return self.respond(422, {})
            self.server.entry = body
            self.respond(201, dict(upload_id='trial', upload_url=origin + '/object?sig=test',
                                   upload_headers={'content-type': 'application/gzip', 'x-test': 'signed'}))
        elif self.path == api + 'uploads/trial/commit':
            entry = self.server.entry
            if 'bytes' not in entry:
                return self.respond(400, {})
            entries[self.server.key] = entry
            self.respond(200, {})
        else:
            self.respond(404, {})

    def do_PUT(self):
        requests.append((self.command, self.path, self.headers.get('Authorization')))
        data = self.rfile.read(int(self.headers['Content-Length']))
        entry = self.server.entry
        if (self.path != '/object?sig=test' or self.headers.get('x-test') != 'signed' or
                entry['size'] != len(data) or hashlib.sha256(data).hexdigest() != entry['sha256']):
            return self.respond(400, {})
        entry['bytes'] = data
        self.respond(200, b'')


with HTTPServer(('127.0.0.1', 0), CacheStore) as server:
    origin = f'http://127.0.0.1:{server.server_port}'
    server.corrupt = False
    server.stall = False
    server.downloading = Event()
    Thread(target=server.serve_forever, daemon=True).start()

    def run(binary, lock, expected, content, *, readonly=False, credentials=True, dual=False):
        with TemporaryDirectory() as tmp:
            root = Path(tmp) / 'repo'
            root.mkdir()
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
paths=['deps']
key.files=['mix.lock']
key.values=['env.PLATFORM']
''')
            (root / 'mix.lock').write_text(lock)
            env = dict(PATH='/usr/bin:/bin', HOME=tmp, GOODFLOWS_URL=origin, BRANCH='topic/cache',
                       PLATFORM='x', GOODFLOWS_CACHE_COMPRESSION='gzip')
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
            assert not list(root.glob('.stage-*'))
            return events

    for writer, reader in [(blood, peer), (peer, blood)]:
        entries.clear()
        initial = run(writer, 'first', 'miss', 'first')
        assert len(entries) == 1 and any(e['type'] == 'cache_saved' and 'remote' in e['tiers'] for e in initial), initial
        run(reader, 'first', 'exact', 'first')
        count = len(requests)
        run(reader, 'second', 'fallback', 'first', readonly=True)
        assert all(method == 'GET' for method, _, _ in requests[count:])
        if peer == blood:
            break
    entries.clear()
    both = run(blood, 'first', 'miss', 'first', dual=True)
    assert next(e['tiers'] for e in both if e['type'] == 'cache_saved') == ['local', 'remote'], both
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

"""Hold actual object transfers open until the scheduler makes progress."""

import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import shutil
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Barrier, Event, Thread
from urllib.parse import urlsplit


binary = Path(sys.argv[1] if len(sys.argv) > 1 else Path(__file__).with_name('goodflows')).resolve()
api = '/api/v1/projects/demo/caches/'
entries = {}
upload = Barrier(2, timeout=5)
download = Barrier(2, timeout=5)
output = Event()
stalled = Event()


class Store(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, status, data):
        body = data if isinstance(data, bytes) else json.dumps({'data': data}).encode()
        self.send_response(status)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        key = self.path.removeprefix(api).split('/')[1]
        if self.path.startswith(api + 'entries/'):
            entries[key] = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
            self.reply(201, dict(upload_id=key, upload_url=origin + '/blob/' + key,
                                 upload_headers={'content-type': 'application/zstd'}))
        else:
            assert self.path == api + 'uploads/' + key + '/commit'
            self.reply(200, {})

    def do_PUT(self):
        key = self.path.split('/')[-1]
        data = self.rfile.read(int(self.headers['Content-Length']))
        assert hashlib.sha256(data).hexdigest() == entries[key]['sha256']
        entries[key]['data'] = data
        upload.wait()
        self.reply(200, b'')

    def do_GET(self):
        path = urlsplit(self.path).path
        key = path.split('/')[-1]
        if key not in entries:
            self.reply(404, {})
        elif path.startswith('/blob/'):
            download.wait()
            if phase == 'interrupt':
                stalled.set()
                self.connection.settimeout(5)
                assert self.connection.recv(1) == b''
                return
            (root / 'waiting').touch()
            assert output.wait(5), 'no live output while downloads were blocked'
            self.reply(200, entries[key]['data'])
        else:
            entry = entries[key]
            self.reply(200, dict(key=key, partial=entry['partial'], size=entry['size'],
                                 sha256=entry['sha256'], download_url=origin + '/blob/' + key))


with TemporaryDirectory() as tmp, ThreadingHTTPServer(('127.0.0.1', 0), Store) as server:
    root = Path(tmp)
    origin = f'http://127.0.0.1:{server.server_port}'
    env = dict(HOME=tmp, PATH='/usr/bin:/bin', GOODFLOWS_URL=origin,
               GOODFLOWS_CACHE_KEY='ck_synthetic', BRANCH='topic')
    Thread(target=server.serve_forever, daemon=True).start()
    (root / 'goodflows.toml').write_text('''[reporting]
project='demo'
[cache]
local=false
remote='goodflows'
scope='env.BRANCH'
[[jobs]]
name='call'
workflow='child'
[[jobs]]
name='observer'
command='if test -e second; then until test -f waiting; do sleep .01; done; echo progress; fi'
timeout_secs=8
[[jobs]]
name='after'
depends_on=['call']
command='if test -e second; then grep -q changed a/value; else echo changed > a/value; fi'
[[workflows.child.jobs]]
name='build'
command='if test -e second; then test -f a/value && grep -q two b/value; else mkdir a b && echo one > a/value && echo two > b/value; fi'
[[workflows.child.jobs.caches]]
name='first'
paths=['a']
key.files=['*.lock']
[[workflows.child.jobs.caches]]
name='second'
paths=['b']
key.files=['[xy]*/**/mix.lock']
''')
    for phase in ('save', 'restore'):
        with subprocess.Popen([binary, 'run', '--json', '-p', '2'], cwd=root, env=env,
                              stdout=subprocess.PIPE, text=True) as proc:
            events = []

            def drain():
                for line in proc.stdout:
                    event = json.loads(line)
                    events.append(event)
                    if event['type'] == 'job_output' and 'progress' in line:
                        output.set()

            reader = Thread(target=drain)
            reader.start()
            try:
                code = proc.wait(timeout=12)
            finally:
                if proc.poll() is None:
                    proc.kill()
                reader.join(timeout=2)
            assert code == 0 and not any(e['type'] == 'cache_warning' for e in events), events
        child, parent = [e for e in events if e['type'] == 'summary']
        assert child['workflow'] == 'child' and parent['workflow'] == 'default'
        reports = child['results'][0]['caches']
        assert [r['name'] for r in reports] == ['first', 'second']
        if phase == 'save':
            assert all(r['saved'] == ['remote'] for r in reports)
            for folder in ('a', 'b'):
                shutil.rmtree(root / folder)
            (root / 'second').touch()
        else:
            assert output.is_set() and all(r['result'] == 'exact' for r in reports)
    phase = 'interrupt'
    for folder in ('a', 'b'):
        shutil.rmtree(root / folder)
    with subprocess.Popen([binary, 'run', '--json', '-p', '2'], cwd=root, env=env,
                          stdout=subprocess.PIPE, text=True) as proc:
        try:
            assert stalled.wait(5), 'both transfers must start before cancellation'
            proc.send_signal(signal.SIGINT)
            stdout, _ = proc.communicate(timeout=3)
        finally:
            if proc.poll() is None:
                proc.kill()
        assert proc.returncode == 130, stdout
        assert json.loads(stdout.splitlines()[-1])['outcome'] == 'cancelled'
        assert not any((root / name).exists() for name in ('a', 'b'))
    server.shutdown()

print('Concurrent upload, download, nested workflow and live output checks passed')

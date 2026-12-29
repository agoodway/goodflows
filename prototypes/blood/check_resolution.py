"""Check merge resolution against a hand-built Git patch and a loopback API."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Thread


here = Path(__file__).resolve().parent
binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else here / 'goodflows'
backup = here.parents[1] / '.amp/in/orb-backup'
spec = '/api/v1/openapi'
route = '/api/v1/projects/{project}/merge-leases/{lease_id}/resolution'
target = route.format(project='demo', lease_id='7c0e')
requests = []


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', '0')))
        requests.append((self.command, self.path, json.loads(raw) if raw else None))
        if self.command == 'GET' and self.path == spec:
            status, body = self.server.spec
        elif self.command == 'PUT' and self.path == target:
            status, body = self.server.reply
        else:
            status, body = 404, {}
        encoded = json.dumps(body).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    do_GET = do_PUT = receive


backup.mkdir(parents=True, exist_ok=True)
with TemporaryDirectory(prefix='blood-resolution-', dir=backup) as tmp, \
        HTTPServer(('127.0.0.1', 0), Receiver) as server:
    root = Path(tmp)
    repo = root / 'test checkout'
    repo.mkdir()
    env = dict(PATH='/usr/bin:/bin', HOME=tmp, TMPDIR=tmp, PROJECT='demo', AUTH='mock-token',
               ENDPOINT=f'http://127.0.0.1:{server.server_port}', GIT_CONFIG_NOSYSTEM='1',
               GIT_CONFIG_GLOBAL='/dev/null', GIT_ALLOW_PROTOCOL='file', GIT_TERMINAL_PROMPT='0')

    def git(*args, code=0, data=None):
        p = subprocess.run(['git', *args], cwd=repo, env=env, input=data,
                           capture_output=True, timeout=10)
        assert p.returncode == code, (args, p.stderr)
        return p.stdout

    git('init', '-b', 'main')
    git('config', 'user.name', 'Resolution test')
    git('config', 'user.email', 'test@example.invalid')
    note = repo / 'résolution notes.txt'
    note.write_bytes(b'base\n')
    (repo / '.gitattributes').write_text('*.txt merge=custom\n')
    git('add', '.')
    git('commit', '-m', 'base')
    git('checkout', '-b', 'feature')
    note.write_bytes(b'left\n')
    git('commit', '-am', 'left')
    git('checkout', 'main')
    note.write_bytes(b'right\n')
    git('commit', '-am', 'right')
    git('merge', 'feature', code=1)
    note.write_bytes(b'resolved \xff\n')
    git('commit', '-am', 'resolution')
    commit = git('rev-parse', 'HEAD').decode().strip()
    parents = git('rev-list', '--parents', '-1', 'HEAD').decode().split()[1:]
    tree = git('merge-tree', '--write-tree', *parents, code=1).splitlines()[0]
    patch = git('diff', tree, commit)
    clean = re.sub(rb'^(-<<<<<<<|->>>>>>>) .*$', rb'\1', patch, flags=re.M)
    assert clean != patch
    patch_id = git('patch-id', '--stable', data=clean).decode().split()[0]
    report = dict(commit=commit, paths=[note.name], patch_id=patch_id)
    stored = dict(report, lease_id='7c0e', change_request=7, reported_at='2026-12-06T10:00:00Z')
    server.reply = 201, dict(data=stored)
    get = ('GET', spec, None)
    put = ('PUT', target, report)
    git('checkout', '-b', 'clean')
    (repo / 'other').touch()
    git('add', 'other')
    git('commit', '-m', 'other')
    git('checkout', 'main')
    git('merge', '--no-ff', '-m', 'automatic', 'clean')
    marker = root / 'driver-invoked'
    git('config', 'merge.custom.driver', f'touch "{marker}"')
    git('config', 'diff.external', '/bin/false')
    (repo / '.git/info/attributes').write_text('*.txt -diff\n')
    (repo / 'goodflows.toml').write_text('''
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')
    env.update(GIT_DIFF_OPTS='--unified=0', GIT_CONFIG_COUNT='1',
               GIT_CONFIG_KEY_0='merge.custom.driver', GIT_CONFIG_VALUE_0=f'touch "{marker}"')
    Thread(target=server.serve_forever, daemon=True).start()

    def cli(revision, expected, ok=False, human=False):
        requests.clear()
        args = [binary, 'cr', 'lease', 'resolution', '7c0e', '--commit', revision]
        p = subprocess.run(args if human else args + ['--json'], cwd=repo, env=env,
                           capture_output=True, text=True, timeout=10)
        assert not marker.exists(), 'Git invoked a configured merge driver'
        assert not list(root.glob('goodflows-resolution-*')), 'scratch repository leaked'
        assert requests == expected, (requests, expected, p.stdout, p.stderr)
        assert (p.returncode == 0) == ok, (p.stdout, p.stderr)
        assert env['AUTH'] not in p.stdout + p.stderr
        return p.stdout if human else json.loads(p.stdout)

    assert 'two parents' in cli('feature', [])['message']
    assert 'no conflict resolution' in cli('HEAD', [])['message']
    for server.spec in [(404, {}), (200, dict(paths={route: dict(post={})}))]:
        cli(commit, [get])
    server.spec = 200, dict(paths={route: dict(put={})})
    assert cli(commit[:12], [get, put], ok=True) == dict(
        schema_version=1, type='merge_resolution', resolution=stored)
    server.reply = 200, dict(data=stored)
    assert patch_id in cli(commit, [get, put], ok=True, human=True)
    server.reply = 409, dict(errors=dict(error='lease_not_active'))
    cli(commit, [get, put])
    server.shutdown()

print('Blood lease resolution checks passed')

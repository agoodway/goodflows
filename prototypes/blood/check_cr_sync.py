"""Exercise CR synchronization with a disposable Git origin and a loopback API."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import parse_qs, urlsplit


here = Path(__file__).resolve().parent
binary = Path(os.environ.get('BLOOD_GOODFLOWS', here / 'goodflows')).resolve()
backup = here.parents[1] / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)
base = '/api/v1/projects/demo/change-requests'
branch = 'feature/a+b'
calls = []


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        url = urlsplit(self.path)
        path = url.path.removeprefix(base)
        body = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        if body and self.headers.get_content_type() == 'application/json':
            body = json.loads(body)
        calls.append((self.command, path, body))
        status = 200
        if not url.path.startswith(base) or self.headers.get('Authorization') != 'Bearer synthetic':
            status = 403
        elif not path and self.command == 'GET':
            query = parse_qs(url.query)
            if query['source_branch'] != [branch] or query['limit'] != ['200']:
                status = 400
            data = [self.server.cr] if self.server.cr and query['state'] == ['draft'] else []
        elif not path and self.command == 'POST':
            self.server.cr = dict(body, number=7, state='draft', dependencies=[], head=None)
            status = 201
        elif path == '/7/git-facts' and self.command == 'POST':
            if self.server.refusals:
                status = 422
            else:
                self.server.cr['head'] = body['head']
                status = 201
        elif path == '/7/dependencies' and self.command == 'PUT':
            self.server.cr['dependencies'] = body['change_ids']
        elif path == '/7/claims' and self.command == 'POST':
            status = 201
        elif path != '/7' or self.command != 'GET':
            status = 404
        if path or self.command != 'GET' or status >= 400:
            data = self.server.cr
        encoded = json.dumps(dict(errors=self.server.refusals.pop(0)) if status == 422 else dict(data=data)).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    do_GET = do_POST = do_PUT = receive


with TemporaryDirectory(dir=backup) as tmp, HTTPServer(('127.0.0.1', 0), Receiver) as server:
    repo = Path(tmp) / 'repo'
    repo.mkdir()
    origin = Path(tmp) / 'origin.git'
    env = dict(PATH='/usr/bin:/bin', HOME=tmp, GIT_CONFIG_NOSYSTEM='1',
               GIT_ALLOW_PROTOCOL='file', AUTH='synthetic',
               ENDPOINT=f'http://127.0.0.1:{server.server_port}')

    def run(*args, ok=True, stdin=None):
        res = subprocess.run(args, cwd=repo, env=env, capture_output=True,
                             timeout=15, input=stdin)
        assert (res.returncode == 0) == ok, (args, res.stdout, res.stderr, calls)
        return res.stdout

    def git(*args):
        return run('git', *args).decode().strip()

    def cli(*args, ok=True):
        calls.clear()
        return json.loads(run(binary, 'cr', '--json', *args, ok=ok))

    git('init', '--bare', origin)
    git('init', '-b', 'main')
    git('config', 'user.name', 'CR check')
    git('config', 'user.email', 'check@example.invalid')
    git('remote', 'add', 'origin', origin)
    changes = repo / 'goodflows/changes'
    change = changes / 'demo/change.md'
    change.parent.mkdir(parents=True)
    change.write_text('---\ndepends_on: [first, done, first, old, second]\n---\n')
    archived = changes / 'archive/2026-01-01-done'
    archived.mkdir(parents=True)
    (archived / 'change.md').touch()
    (archived.parent / '2026-01-01-old.md').touch()
    git('add', '.')
    git('commit', '-m', 'base')
    git('push', 'origin', 'main')
    git('switch', '-c', branch)
    (repo / 'file.txt').write_text('hello\n')
    git('add', 'file.txt')
    git('commit', '-m', 'head')
    head = git('rev-parse', 'HEAD')
    change.write_text('---\ndepends_on: [dirty]\n---\n')
    default = repo / '.goodflows/change-requests' / branch / 'cr.md'
    assert run(binary, 'cr', 'path').decode().strip() == str(default)
    path = cli('path')
    assert not path['exists'] and path['branch'] == branch
    assert path['scenarios_absolute_path'] == str(default.with_name('qa-scenarios.md'))
    git('switch', '--detach')
    detached = cli('path')
    assert detached['branch'] is None and detached['path'] == (
        f'.goodflows/change-requests/.detached/{git("rev-parse", "--short", "HEAD")}/cr.md')
    git('switch', branch)
    (repo / 'goodflows.toml').write_text('''[reporting]
project='demo'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')
    default.parent.mkdir(parents=True)
    claims = f'''---
format: change-claims/2
cr: null
head: "{head}"
door: two_way
door_reason: Revert the text addition.
reach: Readers of file.txt
safe_because:
  - fact: Only one line was added.
    location: file.txt:1
    proof: pointed
left_open: []
questions: []
decisions: []
---

# docs: add a greeting

cr: null
'''.replace('\n', '\r\n').encode()
    default.write_bytes(claims)
    validator = here.parents[1] / 'target/debug/goodflows'
    if validator.is_file():
        run(validator, 'cr', 'validate', default)
    assert cli('path')['exists']
    server.cr = None
    server.refusals = []
    worker = Thread(target=server.serve_forever, daemon=True)
    worker.start()
    try:
        cli('push', 'origin', branch, ok=False)
        assert not calls
        cli('push', '--', 'origin', branch, ok=False)
        assert not git('ls-remote', 'origin', branch)
        opened = cli('open', '--change', 'demo', '--target', 'main')
        assert opened['created'] and opened['claims']['wrote_cr']
        assert calls[2][2] == dict(title='docs: add a greeting', source_branch=branch,
                                   target_branch='main', change_id='demo')
        numbered = claims.replace(b'cr: null', b'cr: 7', 1)
        assert calls[4] == ('POST', '/7/claims', numbered) and default.read_bytes() == numbered
        assert calls[5] == ('PUT', '/7/dependencies', dict(change_ids=['first', 'second']))
        assert opened['dependencies']['status'] == 'updated'
        patch = run('git', 'diff', '--binary', 'main', head)
        patch_id = run('git', 'patch-id', '--verbatim', stdin=patch).decode().split()[0]
        assert opened['git_facts']['patch_id'] == calls[3][2]['diff']['patch_id'] == patch_id
        assert not git('ls-remote', 'origin', branch)
        assert not cli('claims', '--no-fetch')['claims']['wrote_cr']
        assert [path for _, path, _ in calls] == ['/7', '/7/git-facts', '/7/claims']
        unknown = ['has an unknown field']
        server.refusals = [{'diff.files[0]': unknown, 'commits[0].changed_files[0]': unknown}, {'diff': unknown}]
        assert cli('claims', '--no-fetch')['git_facts']['patch_id'] is None
        assert calls[2][2]['diff']['patch_id'] == patch_id
        assert 'blob' not in calls[2][2]['diff']['files'][0]
        assert 'blob' not in calls[2][2]['commits'][0]['changed_files'][0]
        assert 'patch_id' not in calls[3][2]['diff']
        server.refusals = [{'diff.files[0]': unknown, 'head': ['is invalid']}]
        cli('claims', '--no-fetch', ok=False)
        assert [path for _, path, _ in calls] == ['/7', '/7/git-facts']
        cli('claims', '-n', '8', ok=False)
        assert not calls
        custom = repo / 'custom.md'
        default.rename(custom)
        custom.write_bytes(claims)
        assert not cli('open', '--claims', 'custom.md')['created']
        assert custom.read_bytes() == numbered
        assert not git('ls-remote', 'origin', branch)
        cli('push', '-n', '7', '--', 'missing', branch, ok=False)
        assert [path for _, path, _ in calls] == ['/7']
        pushed = cli('push', '-n', '7', '--no-fetch', '--', '--quiet', 'origin', branch)
        assert pushed['action'] == 'push' and pushed['dependencies']['status'] == 'unchanged'
        assert [path for _, path, _ in calls] == ['/7', '/7/git-facts']
        assert git('ls-remote', 'origin', branch).split()[0] == head
    finally:
        server.shutdown()
        worker.join(timeout=2)

print('CR paths, numbering, Git facts, dependency sync and explicit push passed')

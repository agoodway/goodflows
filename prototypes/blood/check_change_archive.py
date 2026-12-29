"""Exercise remote change archive in a disposable checkout against loopback."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import urlsplit


here = Path(__file__).resolve().parent
root = here.parents[1]
binary = Path(os.environ.get('BLOOD_GOODFLOWS', here / 'goodflows')).resolve()
reference = root / 'target/debug/goodflows'
validator = reference if reference.exists() else binary
endpoint = '/api/v1/projects/demo/changes/add-login'
row = dict(version=5, archived=True, pushed_at='2026-11-23T00:15:31.456+02:00')
push_id = '3d9c9ed2-0948-4dd7-9f16-255895de55e3'
image = b'\x89PNG\r\n\x1a\narchive'
digest = hashlib.sha256(image).hexdigest()
uploads = []
posts = []


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, data, status=200):
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        if status == 503:
            self.send_header('Retry-After', '0')
        self.end_headers()
        self.wfile.write(json.dumps(data).encode())

    def do_GET(self):
        url = urlsplit(self.path)
        if url.path == endpoint:
            return self.reply(dict(data=dict(version=5 if archived else 4, title='é' * 205, state=state)))
        if url.path == endpoint + '/versions':
            if 'cursor=more' in url.query:
                return self.reply(dict(data=[row] if archived else []))
            return self.reply(dict(data=[dict(version=4, archived=False)], next_cursor='more'))
        if url.path == endpoint + '/versions/5' and archived:
            return self.reply(dict(data=dict(row, files=[dict(path=k, text=v) for k, v in stored.items()], artifacts=artifacts)))
        self.reply({}, 404)

    def do_PUT(self):
        uploads.append((self.path, self.headers.get('Authorization'), self.rfile.read(int(self.headers['Content-Length']))))
        self.reply({})

    def do_POST(self):
        if self.path == f'/api/v1/projects/demo/changes/pushes/{push_id}/commit' and uploads:
            return self.reply(dict(data=row), 201)
        if self.path != endpoint + '/versions':
            return self.reply({}, 404)
        posts.append(json.loads(self.rfile.read(int(self.headers['Content-Length']))))
        if mode == 'busy' and len(posts) == 1:
            return self.reply({}, 503)
        if mode == 'busy':
            upload = dict(url=env['GOODFLOWS_URL'] + '/image', headers={}, sha256=digest)
            return self.reply(dict(data=dict(push_id=push_id, uploads=[upload])), 202)
        if mode == 'conflict':
            return self.reply(dict(errors=dict(error='version_conflict', latest_version=6)), 409)
        if mode == 'edit':
            (active / 'verification.md').write_text('edited while storing\n')
        if mode == 'spec':
            spec.write_text('newer spec\n')
        self.reply(dict(data=row), 201)


def run(*args, ok=True):
    proc = subprocess.run(args, cwd=top, env=env, text=True, capture_output=True, timeout=25)
    assert (proc.returncode == 0) == ok, (args, proc.stdout, proc.stderr)
    return proc.stdout


def archive(ok=True):
    out = run(binary, '--json', 'change', 'archive', 'add-login', '--no-fetch', ok=ok)
    assert not list((top / 'goodflows').glob('.archive-*'))
    if ok:
        event = json.loads(out)
        assert event['type'] == 'change_archive' and event['version'] == 5
        assert top / event['path'] == summary and not active.exists() and not record.exists()
        return event
    assert active.is_dir() and record.read_text() == record_text


backup = root / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)
with TemporaryDirectory(dir=backup) as temp, HTTPServer(('127.0.0.1', 0), Handler) as server:
    top = Path(temp)
    env = dict(PATH=os.environ['PATH'], HOME=temp, GOODFLOWS_URL=f'http://127.0.0.1:{server.server_port}',
               GOODFLOWS_API_KEY='synthetic-archive-token', GIT_CONFIG_NOSYSTEM='1')
    active = top / 'goodflows/changes/add-login'
    record = top / '.goodflows/changes/add-login.json'
    record_text = json.dumps(dict(id='add-login', branch='plan', version=4, files={}))
    summary = top / 'goodflows/changes/archive/2026-11-22-add-login.md'
    spec = top / 'goodflows/specs/auth/spec.md'
    spec.parent.mkdir(parents=True)
    original = '# auth Specification\n\n## Requirements\n\n### Requirement: Logout\nUsers SHALL log out.\n'
    spec.write_text(original)
    (top / 'goodflows.toml').write_text("[reporting]\nproject = 'demo'\n[[jobs]]\nname = 'test'\ncommand = 'true'\n")
    (top / '.gitignore').write_text('.goodflows/\n')
    run('git', 'init', '-q', '-b', 'plan')
    run('git', 'add', '.')
    run('git', '-c', 'user.name=T', '-c', 'user.email=t@example.org', 'commit', '-qm', 'base')
    record.parent.mkdir(parents=True)
    record.write_text(record_text)
    (active / 'specs/auth').mkdir(parents=True)
    (active / 'change.md').write_text('''---
format: goodflows-change/2
id: add-login
size: small
door: two_way
capabilities: [auth]
depends_on: []
goals: [{id: G1, text: Sign in}]
non_goals: []
anti_goals: []
decisions: []
left_to_builder: [The form]
links: {tickets: ["GOO-1"]}
---

## Why

People sign in.
''')
    (active / 'specs/auth/spec.md').write_text('## ADDED Requirements\n\n### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n')
    qa = active / 'qa-scenarios.md'
    qa.write_text('''---
format: qa-scenarios/2
source: intent
change: "add-login"
specs: uncommitted
scenarios:
  - id: 1
    name: "Sign in"
    priority: must
    covers:
      - {capability: "auth", requirement: "Sign in", implied: true}
---

# QA: add-login

## Scenarios

### 1. Sign in (Must)

1. Sign in with a valid account.
   - Expect: the account page opens.
''')
    run(validator, 'cr', 'validate', qa)
    run(validator, 'change', 'verified', 'add-login', '--base', 'plan')
    stored = {str(p.relative_to(active)): p.read_text() for p in active.rglob('*') if p.is_file()}
    Thread(target=server.serve_forever, daemon=True).start()
    try:
        archived, state, mode = False, 'abandoned', 'conflict'
        archive(False)
        assert not posts
        state = 'in_review'
        for mode in ('conflict', 'spec', 'edit'):
            posts.clear()
            archive(False)
            assert len(posts) == 1 and not summary.exists()
            assert spec.read_text() == ('newer spec\n' if mode == 'spec' else original)
            spec.write_text(original)
        assert (active / 'verification.md').read_text() == 'edited while storing\n'
        (active / 'verification.md').write_text(stored['verification.md'])
        posts.clear()
        mode = 'busy'
        (active / 'artifacts').mkdir()
        (active / 'artifacts/screen.png').write_bytes(image)
        event = archive()
        assert len(posts) == 2 and posts[0] == posts[1]
        assert uploads == [('/image', None, image)]
        artifacts = posts[0]['artifacts']
        assert artifacts[0]['sha256'] == digest
        assert posts[0]['archive'] is True and posts[0]['base_version'] == 4
        assert posts[0]['files'] == stored and posts[0]['source']['branch'] == 'plan'
        assert event['specs'][0]['added'] == 1 and not event['specs'][0]['created']
        assert 'Logout' in spec.read_text() and 'Sign in' in spec.read_text()
        text = summary.read_text()
        assert 'archived_at: 2026-11-22T22:15:31Z' in text and 'GOO-1' in text
        assert 'é' * 200 in text and 'é' * 201 not in text
        run(validator, 'cr', 'validate', summary)
        archived, state = True, 'done'
        posts.clear()
        active.mkdir()
        record.write_text(record_text)
        (active / 'change.md').write_text('different')
        archive(False)
        (active / 'change.md').write_text(stored['change.md'])
        assert archive()['specs'] == [] and summary.read_text() == text
        summary.unlink()
        spec.write_text(original)
        for path, content in stored.items():
            (active / path).parent.mkdir(parents=True, exist_ok=True)
            (active / path).write_text(content)
        (active / 'artifacts').mkdir()
        (active / 'artifacts/screen.png').write_bytes(image)
        archive()
        assert summary.read_text() == text and not posts
    finally:
        server.shutdown()
print('change archive: ok')

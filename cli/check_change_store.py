"""Run version transfers in disposable checkouts against a loopback project and object store."""

from hashlib import sha256
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread

from check_reference import reference

here = Path(__file__).resolve().parent
blood = here / 'goodflows'
rust = reference(blood)
backup = here.parent / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)
base = '/api/v1/projects/demo/changes'
item = base + '/sample'
versions = item + '/versions'
push_id = 'fae1e138-7f26-4b12-a22b-1989aadcbdea'
blob = b'\x00\xffexample'
digest = sha256(blob).hexdigest()
requests = []
replies = []


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        data = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        requests.append((self.command, self.path, self.headers.get('Authorization'), data))
        code, body = replies.pop(0) if replies else (500, {})
        raw = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        if code == 302:
            self.send_header('Location', origin + '/object')
        self.send_header('Content-Length', str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    do_GET = do_POST = do_PUT = receive


def exercise(binary, root):
    env = dict(PATH='/usr/bin:/bin', HOME=str(root), GIT_CONFIG_NOSYSTEM='1',
               GOODFLOWS_API_KEY='synthetic', GOODFLOWS_URL=origin)
    subprocess.run(['git', 'init', '-q', '-b', 'main'], cwd=root, env=env, check=True)
    (root / 'goodflows.toml').write_text('[reporting]\nproject="demo"\n[[jobs]]\nname="test"\ncommand="false"\n')
    subprocess.run(['git', '-c', 'user.name=Test', '-c', 'user.email=test@example.org',
                    'commit', '-qm', 'base', '--allow-empty'], cwd=root, env=env, check=True)

    def cli(*args, plan=(), ok=True):
        requests.clear()
        replies.extend(plan)
        p = subprocess.run([binary, 'change', *args, '--json'], cwd=root, env=env,
                           capture_output=True, text=True, timeout=15)
        assert (p.returncode == 0) == ok and not replies, (args, requests, p)
        for _, path, auth, _ in requests:
            assert auth == (None if path == '/object' else 'Bearer synthetic'), requests
        event = json.loads(p.stdout)
        assert event['schema_version'] == (1 if event['type'] == 'error' else 2), event
        return event

    change = root / 'goodflows/changes/sample'
    doc = change / 'change.md'
    record = root / '.goodflows/changes/sample.json'
    title = dict(id='sample', title='Example')
    new = [(201, dict(data=dict(title='Example', state='backlog')))]
    cli('new', 'sample', '--title', 'Example', plan=new)
    assert requests[0][:2] == ('POST', base) and json.loads(requests[0][3]) == title
    assert json.loads(record.read_text())['version'] == 0
    original = doc.read_text()
    qa = (change / 'qa-scenarios.md').read_text()
    files = {'change.md': original, 'qa-scenarios.md': qa}
    cli('push', 'sample', plan=[(201, dict(data=dict(version=1)))])
    payload = json.loads(requests[0][3])
    assert requests[0][:2] == ('POST', versions) and payload['files'] == files
    assert payload['base_version'] == 0 and payload['source']['dirty']
    assert json.loads(record.read_text())['texts'] == files

    def pull(version, text, artifacts=()):
        rows = [dict(path='change.md', text=text), dict(path='qa-scenarios.md', text=qa)]
        latest = dict(version=version, files=rows, artifacts=artifacts, state='backlog')
        return [(200, dict(data=latest)), (200, dict(data=[dict(version=n) for n in range(version, 0, -1)]))]

    doc.write_text(original + 'local\n')
    cli('pull', 'sample', plan=pull(1, original), ok=False)
    assert doc.read_text() == original + 'local\n'
    remote = original.replace('size: small', 'size: medium')
    assert cli('pull', 'sample', plan=pull(2, remote) + pull(1, original)[:1])['status'] == 'merged'
    assert doc.read_text() == remote + 'local\n'
    assert json.loads(record.read_text())['texts']['change.md'] == remote
    conflict = dict(error='version_conflict', latest_version=3,
                    files=pull(3, remote + 'other\n')[0][1]['data']['files'], artifacts=[])
    result = cli('push', 'sample', plan=[(409, dict(errors=conflict)), pull(2, remote)[0]], ok=False)
    assert result['conflicted'] == ['change.md'] and [r[0] for r in requests] == ['POST', 'GET']
    assert '<<<<<<<' in doc.read_text() and 'other' in doc.read_text()
    cli('push', 'sample', ok=False)
    assert not requests
    cli('pull', 'sample', '--force', plan=pull(3, remote))
    assert doc.read_text() == remote
    folder = change / 'artifacts'
    folder.mkdir()
    artifact = folder / 'image.png'
    artifact.write_bytes(blob)
    pending = dict(push_id=push_id, uploads=[dict(sha256=digest, url=origin + '/object', headers={})])
    result = cli('push', 'sample', plan=[(202, dict(data=pending)), (200, b''), (201, dict(data=dict(version=4)))])
    assert requests[1] == ('PUT', '/object', None, blob)
    assert requests[2][:2] == ('POST', base + '/pushes/' + push_id + '/commit')
    assert result['artifacts']['bytes_uploaded'] == len(blob)
    artifact.unlink()
    listed = [dict(path='artifacts/image.png', size=len(blob), sha256=digest, content_type='image/png')]
    plan = pull(5, original, listed) + [(302, b'')]
    cli('pull', 'sample', '--force', plan=plan + [(200, b'corrupt')], ok=False)
    assert doc.read_text() == remote and json.loads(record.read_text())['version'] == 4
    cli('pull', 'sample', '--force', plan=plan + [(200, blob)])
    assert artifact.read_bytes() == blob and doc.read_text() == original
    unsafe = pull(6, remote)
    unsafe[0][1]['data']['files'].append(dict(path='../escape', text='no'))
    cli('pull', 'sample', '--force', plan=unsafe, ok=False)
    assert not (change.parent / 'escape').exists() and doc.read_text() == original

    def git(*args, when=None):
        settings = env.copy()
        if when is not None:
            settings['GIT_COMMITTER_DATE'] = f'@{when} +0000'
        subprocess.run(['git', '-c', 'user.name=Test', '-c', 'user.email=test@example.org', *args],
                       cwd=root, env=settings, check=True)

    saved = record.read_bytes()
    written = json.loads(saved)['written_at']
    row = dict(change_id='sample', version=5, title='Example', state='backlog', valid=True)

    def status(expected):
        result = cli('status', 'sample', plan=[(200, dict(data=[row], next_cursor=None))])
        assert result['changes'][0]['sync'] == expected, (expected, result)
        assert record.read_bytes() == saved

    doc.write_text(remote)
    artifact.write_bytes(b'old image')
    git('add', 'goodflows/changes/sample')
    git('commit', '-qm', 'older copy')
    doc.write_text(original)
    artifact.write_bytes(blob)
    git('switch', '-qc', 'same-second', when=written)
    status('untracked')
    git('switch', '-q', '--detach')
    status('untracked')
    git('switch', '-qc', 'later', when=written + 1)
    status('synced')
    artifact.write_bytes(b'old image')
    status('untracked')
    artifact.write_bytes(blob)
    git('reset', '--soft', 'HEAD^')
    status('untracked')
    git('reset', '--soft', 'main')
    status('synced')
    doc.write_text(remote)
    status('untracked')
    doc.write_text(remote + 'local edit\n')
    status('untracked')
    doc.write_text(original.replace('size: small', 'size: small\nlocal: extra'))
    status('ahead')
    doc.write_text(original + 'local edit\n')
    status('ahead')
    cli('push', 'sample', plan=[(201, dict(data=dict(version=6)))])
    assert json.loads(requests[0][3])['base_version'] == 5
    assert json.loads(record.read_text())['branch'] == 'later'
    print(binary, 'change transfers passed')


with HTTPServer(('127.0.0.1', 0), Receiver) as server:
    origin = f'http://127.0.0.1:{server.server_port}'
    Thread(target=server.serve_forever, daemon=True).start()
    for binary in [blood, rust] if rust else [blood]:
        with TemporaryDirectory(dir=backup) as tmp:
            checkout = Path(tmp) / ('repo ' if binary == here / 'goodflows' else 'repo')
            checkout.mkdir()
            exercise(binary.resolve(), checkout)

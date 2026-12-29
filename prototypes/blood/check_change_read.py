"""Exercise stored change reads and confirmed deletion in a disposable checkout."""

from collections import deque
import fcntl
from hashlib import sha256
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import pty
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import parse_qs, urlsplit


here = Path(__file__).resolve().parent
backup = here.parents[1] / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)
base = '/api/v1/projects/demo/changes'
item = base + '/login'
versions = item + '/versions'
token = 'synthetic-change-key'
blob = b'\xff\x00hello\n'
artifact = dict(path='artifacts/sub/image.png', size=len(blob), sha256=sha256(blob).hexdigest())
text = 'line\t1\r\nline\x1b2'
old = dict(version=1, files=[dict(path='change.md', text=text)], artifacts=[artifact])
latest = dict(old, version=2, title='Login', approved_version=1, assignee=None,
              state='in_progress', change_requests=[dict(number=9)])
row = dict(change_id='login', version=2, title='Login', state='in_progress', valid=True)
expected = deque()
requests = []


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        url = urlsplit(self.path)
        requests.append((self.command, url.path, parse_qs(url.query), self.headers.get('Authorization')))
        status, body, location = expected.popleft() if expected else (500, {}, '')
        raw = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(status)
        if location:
            self.send_header('Location', location)
        self.send_header('Content-Length', str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    do_GET = do_DELETE = receive


def get(path, data, next_cursor=None, **query):
    return 'GET', path, query, 200, dict(data=data, next_cursor=next_cursor), ''


with TemporaryDirectory(dir=backup) as tmp, HTTPServer(('127.0.0.1', 0), Receiver) as server:
    root = Path(tmp)
    repo = root / 'repo'
    repo.mkdir()
    env = dict(PATH='/usr/bin:/bin', HOME=tmp, PROJECT='demo', AUTH=token,
               ENDPOINT=f'http://127.0.0.1:{server.server_port}', GIT_ALLOW_PROTOCOL='file',
               GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL='/dev/null', GIT_TERMINAL_PROMPT='0')
    subprocess.run(['git', 'init', '-q', '-b', 'main'], cwd=repo, env=env, check=True)
    (repo / 'goodflows.toml').write_text('''
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')
    Thread(target=server.serve_forever, daemon=True).start()

    def cli(*args, plan=(), ok=True, human=False):
        requests.clear()
        wanted = []
        for method, path, query, status, body, location in plan:
            expected.append((status, body, location))
            auth = None if path == '/object' else f'Bearer {token}'
            wanted.append((method, path, {k: [v] for k, v in query.items()}, auth))
        cmd = [here / 'goodflows', 'change', *args, *([] if human else ['--json'])]
        run = subprocess.run(cmd, cwd=repo, env=env, capture_output=True, timeout=10)
        assert not expected and requests == wanted, (args, requests, wanted, run.stderr, run.stdout)
        assert (run.returncode == 0) == ok, (args, run.stderr, run.stdout)
        assert token.encode() not in run.stdout + run.stderr and b'signed-value' not in run.stdout + run.stderr
        if not ok:
            if human:
                assert not run.stdout, run.stdout
            return run.stdout + run.stderr
        if human:
            return run.stdout
        event = json.loads(run.stdout)
        assert event['schema_version'] == 2 and event['type'] == 'change_' + args[0], event
        return event

    for args in [('delete', 'login'), ('delete', 'login', '--yes=false'), ('show', '../bad'),
                 ('show', 'login', '--version=0'), ('list', '--sort', 'unknown'),
                 ('show', 'login', '--file', artifact['path']), ('versions', 'login', '--yes')]:
        cli(*args, ok=False)
    filters = dict(state='backlog,in_progress', assignee='a+b@example.invalid', tag='x & y',
                   priority='high,urgent', sort='rank', limit='200')
    more = dict(change_id='logout', version=None)
    pages = [get(base, [row], 'a+b&c', **filters), get(base, [more], cursor='a+b&c', **filters)]
    result = cli('list', '--state', filters['state'], '--assignee=' + filters['assignee'],
                 '--tag', filters['tag'], '--priority', filters['priority'], '--sort=rank', plan=pages)
    assert result['state'] == filters['state'] and result['changes'] == [row, more]
    assert b'no version' in cli('list', human=True, plan=[get(base, [more], limit='200', sort='updated')])
    cli('list', ok=False, plan=[get(base, [], 'repeat', limit='200', sort='updated'),
                               get(base, [], 'repeat', limit='200', sort='updated', cursor='repeat')])
    version_page = get(versions, [old, latest], limit='200')
    assert cli('versions', 'login', plan=[version_page])['versions'] == [latest, old]
    assert cli('versions', 'login', human=True, plan=[version_page]).startswith(b'v2  ')
    current = get(item, latest)
    previous = get(versions + '/1', old)
    assert cli('show', 'login', plan=[current])['latest'] is True
    historical = cli('show', 'login', '--version=1', plan=[previous, current])
    assert not historical['latest'] and historical['title'] == 'Login' and historical['change_requests'] == [dict(number=9)]
    summary = cli('show', 'login', human=True, plan=[current])
    assert b'Version 2 (latest)' in summary and b'#9' in summary and artifact['path'].encode() in summary
    assert cli('show', 'login', '--file=change.md', plan=[current])['text'] == text
    assert cli('show', 'login', '--version', '1', '--file', 'change.md', human=True,
               plan=[previous]) == b'line\t1\r\nline\\u{1b}2'
    assert b'change.md' in cli('show', 'login', '--file=missing', ok=False, plan=[current])
    download = ('show', 'login', '--file', artifact['path'])
    requests.clear()
    master, slave = pty.openpty()
    try:
        tty = subprocess.run([here / 'goodflows', 'change', *download], cwd=repo, env=env,
                             stdout=slave, stderr=subprocess.PIPE, timeout=10)
        assert tty.returncode != 0 and b'terminal' in tty.stderr and not requests, tty.stderr
    finally:
        os.close(master)
        os.close(slave)
    link = ('GET', versions + '/2/' + artifact['path'], {}, 302, b'', '/object?sig=signed-value')
    for body, status in [(blob, 200), (b'x' * len(blob), 200), (blob + b'x', 200), (b'', 302)]:
        obj = ('GET', '/object', dict(sig='signed-value'), status, body, '/extra' if status == 302 else '')
        data = cli(*download, human=True, ok=body == blob, plan=[current, link, obj])
        if body == blob:
            assert data == blob
    for bad in [artifact, dict(artifact, path='artifacts/Sub/other'), dict(artifact, path='artifacts/../bad')]:
        cli(*download, human=True, ok=False, plan=[get(item, dict(latest, artifacts=[artifact, bad]))])

    assert cli('status')['changes'] == []
    changes = repo / 'goodflows/changes'
    local = changes / 'login/change.md'
    local.parent.mkdir(parents=True)
    local.write_bytes(b'base')
    record = repo / '.goodflows/changes/login.json'
    record.parent.mkdir(parents=True)
    listing = get(base, [row], limit='200')
    assert cli('status', plan=[listing])['changes'][0]['sync'] == 'untracked'
    for version, content, sync in [(2, b'base', 'synced'), (1, b'base', 'behind'), (3, b'base', 'unknown'),
                                   (1, b'edit', 'diverged'), (2, b'edit', 'ahead')]:
        record.write_text(json.dumps(dict(id='login', branch='main', version=version,
                                          files={'change.md': sha256(b'base').hexdigest()})))
        local.write_bytes(content)
        entry = cli('status', 'login', plan=[listing])['changes'][0]
        assert entry == dict(id='login', sync=sync, local_version=version, latest_version=2,
                             valid=True, state='in_progress', title='Login', assignee=None, approved_version=None), entry
    empty = get(base, [], limit='200')
    absent = ('GET', item, {}, 404, {}, '')
    assert cli('status', plan=[empty, absent])['changes'][0]['sync'] == 'not_on_server'
    fallback = get(item, dict(latest, validation=dict(valid=False)))
    assert cli('status', plan=[empty, fallback])['changes'][0]['valid'] is False
    archive = changes / 'archive/2026-05-05-login.md'
    archive.parent.mkdir()
    archive.touch()
    cli('delete', 'login', '--yes', ok=False)
    local.parent.rename(root / 'saved')
    assert cli('status', 'login', plan=[listing])['changes'][0]['sync'] == 'archived'
    (root / 'saved').rename(local.parent)
    archive.unlink()
    with record.with_suffix('.lock').open('w') as locked:
        fcntl.flock(locked, fcntl.LOCK_EX)
        cli('delete', 'login', '--yes', ok=False)
    conflict = dict(errors=dict(change_requests=[dict(number=42, state='draft')]))
    assert b'#42' in cli('delete', 'login', '--yes', ok=False, plan=[('DELETE', item, {}, 409, conflict, '')])
    assert record.exists()
    assert cli('delete', 'login', '--yes', plan=[('DELETE', item, {}, 204, b'', '')])['deleted']
    assert not record.exists() and local.read_bytes() == b'edit'
    server.shutdown()

print('stored change reads and deletion passed')

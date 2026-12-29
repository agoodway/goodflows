"""Exercise board commands against a loopback server and disposable Git origin."""

from hashlib import sha256
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import shlex
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread


here = Path(__file__).resolve().parent
backup = here.parents[1] / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)
api = '/api/v1/projects/demo'
requests = []
responses = []
token = 'synthetic-board-token'


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        requests.append((self.command, self.path, json.loads(raw) if raw else None,
                         self.headers.get('Authorization')))
        status, body, retry = responses.pop(0) if responses else (500, {}, None)
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        if retry is not None:
            self.send_header('Retry-After', str(retry))
        self.end_headers()
        if status != 204:
            self.wfile.write(json.dumps(body).encode())

    do_PATCH = do_POST = do_DELETE = do_GET = do_PUT = receive


def wire(method, path, data, body=None, status=200, retry=None, **extra):
    return (method, api + path, body, f'Bearer {token}'), (
        status, {'data': data, **extra} if status < 400 else {'errors': data}, retry)


with TemporaryDirectory(dir=backup, prefix='board-') as tmp, HTTPServer(('127.0.0.1', 0), Handler) as server:
    root = Path(tmp)
    env = dict(PATH='/usr/bin:/bin', HOME=tmp, AUTH=token, PROJECT='demo',
               ENDPOINT=f'http://127.0.0.1:{server.server_port}', GIT_CONFIG_NOSYSTEM='1',
               GIT_CONFIG_GLOBAL='/dev/null', GIT_ALLOW_PROTOCOL='file')
    Thread(target=server.serve_forever, daemon=True).start()

    def write(path, text):
        (root / path).parent.mkdir(exist_ok=True, parents=True)
        (root / path).write_text(text)

    def git(*args):
        return subprocess.check_output(['git', *args], cwd=root, env=env, text=True).strip()

    def cli(command, *plan, code=0, human=False):
        requests.clear()
        responses.extend(reply for _, reply in plan)
        proc = subprocess.run([here / 'goodflows', 'change', *shlex.split(command), *([] if human else ['--json'])],
                              cwd=root, env=env, timeout=12, capture_output=True, text=True)
        assert token not in proc.stdout + proc.stderr and '\x1b' not in proc.stdout + proc.stderr
        assert proc.returncode == code, (command[:80], proc.returncode, proc.stdout, proc.stderr)
        assert not responses and requests == [request for request, _ in plan], (command[:80], requests, proc.stdout)
        if human:
            return proc.stdout.rstrip()
        event = json.loads(proc.stdout)
        assert event['schema_version'] == (1 if event['type'] == 'error' else 2), event
        return event

    write('goodflows.toml', '''
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')
    git('init', '-b', 'main')
    git('remote', 'add', 'origin', tmp)
    spec = 'goodflows/specs/auth/passkeys/spec.md'
    write(spec, 'Original\n')
    write('goodflows/specs/Invalid/spec.md', 'ignored')
    write('goodflows/changes/archive/2026-12-03-done.md', 'summary')
    write('goodflows/changes/archive/2026-12-01-done/change.md', 'duplicate')
    write('goodflows/changes/archive/2026-12-02-another/change.md', 'legacy')
    git('add', 'goodflows')
    git('-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', 'commit', '-m', 'base')
    commit = git('rev-parse', 'HEAD')
    git('switch', '-q', '-c', 'topic')
    write(spec, 'Never upload this copy')
    project = wire('GET', '', dict(default_branch='main'))
    upload = wire('PUT', '/specs', dict(file_count=1, unchanged=False),
                  dict(files={spec: 'Original\n'}, archived=['another', 'done'], commit=commit))
    assert cli('specs push', project, upload) == dict(type='change_specs_push', schema_version=2,
                                                      files=1, unchanged=False, commit=commit)
    assert commit in cli('specs push --no-fetch', project, upload, human=True)
    for command in ['set test', 'set test --before a --after b', 'set test --priority other',
                    'move test done', 'move test backlog --version 0', 'tags delete a', 'tags edit a',
                    'moves ../bad', 'move test backlog --note ' + 'a' * 4001]:
        cli(command, code=2)

    row = dict(title='Test', assignee=None, tags=['ux', 'ui'], priority='high')
    patch = wire('PATCH', '/changes/test', row, dict(row, rank=dict(after='old')))
    assert cli('set test --title Test --assignee none --tags "ux, , ui" --priority=high --after old', patch,
               human=True) == 'Set change test: Test  unassigned  priority high  tags ux, ui'
    assert cli('set test --tags ""', wire('PATCH', '/changes/test', {}, dict(tags=[])))['change'] == {}
    tag = dict(name='new', color='pink')
    assert cli('tags create new --color pink', wire('POST', '/tags', tag, tag, 201))['tag'] == tag
    assert cli('tags edit a/b --name new --color pink', wire('PATCH', '/tags/a%2Fb', tag, tag))['tag'] == tag
    assert cli('tags list', wire('GET', '/tags', [tag]), human=True) == 'new  pink'
    assert cli('tags delete new --yes', wire('DELETE', '/tags/new', None, status=204))['name'] == 'new'
    history = '/changes/test/transitions?limit=200'
    assert cli('moves test', wire('GET', history, [dict(to='backlog')], next_cursor='a/b'),
               wire('GET', history + '&cursor=a%2Fb', []))['moves'] == [dict(to='backlog')]

    state = '/changes/test/state'
    body = dict(to='ready_for_human')
    moved = wire('POST', state, dict(state=body['to'], title='Test'), body)
    retry = wire('POST', state, {}, body, 503, 0)
    assert cli('move test ready_for_human', project, wire('GET', '/specs', {}, status=404),
               upload, retry, moved)['state'] == body['to']
    cli('move test ready_for_human --no-fetch', *[retry] * 4, code=1)
    cli('move test ready_for_human --no-fetch', wire('POST', state, {}, body, 503), code=1)
    note = 'e\u0301' * 4000
    cli('move test backlog --note ' + note, wire('POST', state, dict(state='backlog'), dict(to='backlog', note=note)))
    conflict = dict(error='change_request_active', change_requests=[dict(number=4, state='open')])
    assert '#4 (open)' in cli('move test abandoned', wire('POST', state, conflict, dict(to='abandoned'), 409),
                              code=1)['message']
    cli('move test ready_for_agent', code=1)
    approve = dict(to='ready_for_agent', version=3)
    approved = dict(state='ready_for_agent', title='Test', approved_version=3)
    cli('move test ready_for_agent --no-fetch --version 3', wire('POST', state, approved, approve))
    text = '---\nformat: goodflows-change/2\nid: test\n---\n# Test\n'
    write('goodflows/changes/test/change.md', text)
    write('.goodflows/changes/test.json', json.dumps(dict(id='test', branch='topic', version=3,
                                                         files={'change.md': sha256(text.encode()).hexdigest()})))
    cli('move test ready_for_agent', wire('GET', '/changes/test', dict(version=4)), code=1)
    assert cli('move test ready_for_agent', wire('GET', '/changes/test', dict(version=3)), project,
               wire('GET', '/specs', dict(commit=commit)), wire('POST', state, approved, approve),
               human=True).endswith('version 3 approved')

    validate = '/changes/validate'
    listing = dict(files={'change.md': text})
    good = wire('POST', validate, dict(valid=True, warnings=[dict(path='change.md', message='check')]), listing)
    assert cli('validate --no-fetch', wire('POST', validate, {}, listing, 503, 0), good)['files'][0]['warnings_total'] == 1
    warning = dict(path='change.md', message='check')
    report = wire('POST', validate, dict(valid=True, warnings=[warning], warnings_total=3), listing)
    assert cli('validate test', project, wire('GET', '/specs', dict(commit=commit)), report, human=True) == (
        'ok     goodflows/changes/test (change)\n  warning: goodflows/changes/test/change.md: check\n'
        '  … and 2 more warnings the server did not list\n1 checked: 1 ok, 0 failed')
    refused = wire('POST', validate, {'files.change.md.id': ['wrong']}, listing, 422)
    results = cli('validate missing test --no-fetch', refused, code=1)['files']
    assert [entry['ok'] for entry in results] == [False, False]
    assert results[1]['errors'] == [dict(path='change.md', message="the server refused the change's files (HTTP 422): id: wrong")]
    assert '--local' in cli('validate test --no-fetch', wire('POST', validate, {}, listing, 500),
                            code=1, human=True)
    assert cli('validate test --no-fetch', wire('POST', validate, {}, listing, 401), code=1)['type'] == 'error'
    server.shutdown()

print('change board checks passed')

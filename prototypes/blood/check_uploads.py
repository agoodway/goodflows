"""Compare Blood and Rust requests, including evidence PUTs, on loopback only."""

from hashlib import sha256
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Thread


here = Path(__file__).resolve().parent
blood = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else here / 'goodflows'
rust = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else here.parents[1] / 'target/debug/goodflows'
backup = here.parents[1] / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)
api = '/api/v1/projects/demo'
cr = f'{api}/change-requests/7'
sets = f'{cr}/scenario-sets'
run = '.verify/web/20261119T143000Z-a1b2c3d'
image = b'\x89PNG\0\xff\r\n'
token = 'synthetic-upload-token'
calls = []
verdict = dict(state='needs_review', scenarios=dict(diff=dict(baseline_version=2, version=4)))


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        path = self.path
        data = {}
        status = 200
        if self.command == 'PUT':
            calls.append(('PUT', path, raw, self.headers.get('Authorization'),
                          self.headers.get('Content-Type'), self.headers.get('X-Test')))
            status = 307 if mode == 'redirect' else 204
        else:
            body = json.loads(raw) if raw else None
            assert self.headers.get('Authorization') == f'Bearer {token}'
            calls.append((self.command, path, body))
            if path == cr:
                data = dict(number=7, change_id='add-login')
            elif path == sets and body:
                status = 201
                data = dict(version=4, digest='a' * 64 if mode == 'bad' else sha256(body['content'].encode()).hexdigest())
                if 'approval' in body:
                    data['change_approval'] = dict(approved=True)
            elif path == sets:
                data = dict(intent=dict(current=dict(digest=digest)))
            elif path == sets + '/intent/approvals':
                data = dict(digest=body['digest'], decision='approve')
            elif path == cr + '/verdict':
                data = verdict
            elif path.startswith(sets + '/diff/compare'):
                data = dict(changes=[], source='diff')
            elif path == api + '/verify-runs':
                status = 200 if mode == 'duplicate' else 201
                data = dict(run_id=body['run_id'], status='final' if mode == 'duplicate' else 'uploading',
                            uploads=[dict(artifact_id='shots-01.png', upload_url=env['ENDPOINT'] + '/object?sig=private',
                                          upload_headers={'content-type': 'image/png', 'x-test': 'signed'})])
                if mode == 'changed':
                    shot.write_bytes(b'changed')
            elif path.endswith('/commit'):
                if mode == 'refused':
                    status = 422
                elif mode == 'unavailable' or sum(c[1] == path for c in calls) == 1:
                    status = 503
                else:
                    data = dict(status='final')
            else:
                status = 404
        result = b'' if status == 204 else json.dumps(dict(data=data)).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(result)))
        if status == 503:
            self.send_header('Retry-After', '0')
        if status == 307:
            self.send_header('Location', '/leaked')
        self.end_headers()
        self.wfile.write(result)

    do_POST = do_GET = do_PUT = receive


with TemporaryDirectory(dir=backup) as tmp, HTTPServer(('127.0.0.1', 0), Receiver) as server:
    root = Path(tmp)
    env = dict(HOME=tmp, TMPDIR=tmp, PATH='/usr/bin:/bin', AUTH=token, PROJECT='demo',
               ENDPOINT=f'http://127.0.0.1:{server.server_port}', GIT_CEILING_DIRECTORIES=str(backup))
    subprocess.run(['git', 'init', '-q'], cwd=root, env=env, check=True)
    Thread(target=server.serve_forever, daemon=True).start()
    folder = root / run
    shot = folder / 'shots/01.png'
    shot.parent.mkdir(parents=True)
    shot.write_bytes(image)
    one = '#### 1. Login\r\n```text\r\n### 2. Ignore\r\n```\r\n'
    two = '### 2. Logout\r\nCheck café'
    text = '''---
format: qa-scenarios/2
source: intent
change: add-login
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: Login
    priority: must
    covers: [{capability: auth, requirement: Login, implied: true}]
  - {id: "2", name: Logout, priority: should}
regressions: []
---
# QA
## Scenarios
### Group
'''.replace('\n', '\r\n') + one + two
    digest = sha256(text.encode()).hexdigest()
    (folder / 'scenarios.md').write_bytes(text.encode())
    file = root / 'qa.md'
    file.write_bytes(text.encode())
    notes = f'''---
format: verify-run-notes/1
set: {{path: qa.md, sha256: "{digest}"}}
commit: "{'ab' * 20}"
branch: feat/login
dirty: false
changed_files: []
started_at: 2026-11-19T14:30:00Z
finished_at: 2026-11-19T14:35:00Z
results:
  - {{id: 1, result: passed, evidence: [{run}/shots/01.png]}}
  - {{id: 2, result: not_run, reason: No seed data}}
features: [{{id: sign-in, entry_point: /login, result: passed}}]
---
# Run
'''
    (folder / 'run.md').write_text(notes)

    def cli(binary, *args, ok=True):
        calls.clear()
        proc = subprocess.run([binary, 'cr', *args, '--json'], cwd=root, env=env,
                              capture_output=True, text=True, timeout=15)
        assert (proc.returncode == 0) == ok and proc.returncode >= 0, (args, proc, calls)
        assert token not in proc.stdout + proc.stderr and 'sig=private' not in proc.stdout + proc.stderr
        assert not list(root.glob('goodflows-upload-*'))
        if args[0] == 'validate':
            assert proc.returncode == (0 if ok else 1) and not calls, (proc, calls)
        return (json.loads(proc.stdout) if ok or args[0] == 'validate' else None, calls.copy())

    def compare(*args):
        expected = cli(rust, *args, '-n', '7')
        actual = cli(blood, *args, '-n', '7')
        assert actual == expected, (actual, expected)
        return actual[0]

    mode = 'normal'
    for binary in (rust, blood):
        assert cli(binary, 'validate', 'qa.md', run)[0]['ok']
    validation_files = {
        'cr.md': '''---
format: change-claims/1
cr: -1
questions: [{id: 1}, {id: " "}]
decisions: [{}]
---
''',
        'qa-scenarios.md': '''---
source: other
scenarios: [{id: 0}, {id: 1}, {id: "1"}, {}]
---
''',
        'headings.md': text.replace(two, one + one),
        'no-section.md': text.replace('## Scenarios', '## Other'),
        'no-number.md': '---\nformat: change-claims/2\nhead: abc\n---\n',
        'summary.md': '''---
format: goodflows-change-summary/1
id: Bad
project: Bad
version: 0
archived_at: yesterday
capabilities: [Bad]
extra: true
---
''',
        'warnings.md': '''---
format: change-claims/2
cr: null
head: abc
door: other
safe_because: [{proof: ran}, {proof: none}]
questions: [{id: "1", options: [a, b], recommendation: c}]
extra: true
---
''',
    }
    for name, contents in validation_files.items():
        (root / name).write_bytes(contents.encode())
    broken = root / 'broken'
    broken.mkdir()
    (broken / 'scenarios.md').write_bytes(text.encode())
    (broken / 'run.md').write_text('''---
format: verify-run-notes/1
commit: short
dirty: wrong
results: [{id: 1, result: wrong}, {id: 1}, {id: 3, result: passed}, {}]
started_at: yesterday
changed_files: [/absolute]
features: [false, {id: login, entry_point: 4, result: wrong}]
drift: [true]
---
''')
    paths = [*validation_files, 'qa.md', 'broken', 'broken/run.md']
    expected = cli(rust, 'validate', *paths, ok=False)[0]
    assert [len(row['errors']) for row in expected['files']] == [6, 5, 2, 1, 1, 8, 0, 0, 13, 13]
    actual = cli(blood, 'validate', *paths, ok=False)[0]
    assert actual == expected, (actual, expected)
    assert cli(blood, 'validate', 'warnings.md') == cli(rust, 'validate', 'warnings.md')
    scenarios = root / 'qa-scenarios.md'
    for metadata in ['&a [one, two]\ncopy: *a', '1.5', '!custom value',
                     '{1: a, "1": b}', 'bad: mapping']:
        scenarios.write_bytes(text.replace('regressions: []', f'meta: {metadata}').encode())
        expected = cli(rust, 'validate', scenarios.name, ok=False)
        actual = cli(blood, 'validate', scenarios.name, ok=False)
        assert actual == expected, (actual, expected)
    for metadata in ['[unfinished', '*missing', '{x: 1, x: 2}',
                     '{threads: [{"sig=private": 1, "sig=private": 2}]}']:
        scenarios.write_bytes(text.replace('regressions: []', f'links: {metadata}').encode())
        for binary in (rust, blood):
            result = cli(binary, 'validate', scenarios.name, ok=False)[0]
            assert any('YAML' in e for e in result['files'][0]['errors']), result
    scenarios.write_bytes(text.replace('regressions: []', 'note: |\n  *text & more\nextra: "&quoted"').encode())
    assert cli(blood, 'validate', scenarios.name) == cli(rust, 'validate', scenarios.name)
    scenarios.write_text(validation_files[scenarios.name])
    for binary in (rust, blood):
        proc = subprocess.run([binary, 'cr', 'validate', *paths], cwd=root, env=env,
                              capture_output=True, text=True, timeout=15)
        assert proc.returncode == 1 and not calls, proc
        if binary == rust:
            report = proc.stdout
        else:
            assert proc.stdout == report, (proc.stdout, report)
    (root / 'goodflows.toml').write_text('''[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')
    assert compare('scenarios', 'upload', 'qa.md')['digest'] == digest
    assert calls[-1][2] == dict(content=text, approval='change', sections=[
        dict(id=str(i), sha256=sha256(section.encode()).hexdigest()) for i, section in enumerate((one, two), 1)])
    compare('scenarios', 'approve', 'qa.md')
    compare('scenarios', 'approve')
    assert compare('scenarios', 'diff', '--source', 'diff', '--to', '3')['from_baseline']
    assert calls[-1][1].endswith('?from=2&to=3')
    diff = text.replace('source: intent\r\nchange: add-login\r\nspecs: uncommitted',
                        'source: diff\r\nbranch: feat/login\r\nbase: main\r\nrevision: a1b2c3d')
    file.write_bytes(diff.encode())
    cli(rust, 'validate', 'qa.md')
    compare('scenarios', 'upload', 'qa.md')
    assert len(calls) == 1 and 'approval' not in calls[0][2]
    mode = 'bad'
    cli(blood, 'scenarios', 'upload', 'qa.md', '-n', '7', ok=False)
    dirty = diff.replace('a1b2c3d', 'a1b2c3d+dirty')
    file.write_bytes(dirty.encode())
    assert cli(blood, 'validate', 'qa.md') == cli(rust, 'validate', 'qa.md')
    for invalid in [dirty, validation_files['headings.md'], validation_files['qa-scenarios.md'],
                    diff.replace('id: "2"', 'id: "1"'),
                    diff.replace(two, ''), diff.replace('source: diff', 'source: diff\nsource: intent'),
                    diff.replace('id: 1', 'id: &alias 1'), diff + '\n' + two]:
        file.write_bytes(invalid.encode())
        cli(blood, 'scenarios', 'upload', 'qa.md', '-n', '7', ok=False)
        assert not calls
    mode = 'normal'
    cli(blood, 'runs', 'upload', 'broken', '-n', '7', ok=False)
    assert not calls
    event = compare('runs', 'upload', run)
    assert event['results'] == dict(passed=1, failed=0, not_run=1)
    assert calls[1] == ('PUT', '/object?sig=private', image, None, 'image/png', 'signed')
    assert [c[1] for c in calls[2:4]] == [f"{api}/verify-runs/{event['run_id']}/commit"] * 2
    mode = 'duplicate'
    assert compare('runs', 'upload', run)['duplicate'] and len(calls) == 2
    for mode, count in [('refused', 3), ('unavailable', 8), ('redirect', 2), ('changed', 1)]:
        cli(blood, 'runs', 'upload', run, '-n', '7', ok=False)
        assert len(calls) == count, (mode, calls)
    shot.unlink()
    shot.symlink_to(file)
    cli(blood, 'runs', 'upload', run, '-n', '7', ok=False)
    assert not calls
    server.shutdown()

print('Rust/Blood scenario and evidence uploads, decisions, retry boundaries and file checks passed')

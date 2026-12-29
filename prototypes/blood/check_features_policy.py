"""Exercise local feature discovery and the feature/policy API on loopback only."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Thread
import tomllib
from urllib.parse import parse_qs, urlsplit


here = Path(__file__).resolve().parent
binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else here / 'goodflows'
backup = here.parents[1] / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)
requests = []
replies = []


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        url = urlsplit(self.path)
        assert self.headers['Authorization'] == 'Bearer synthetic-token'
        assert url.path.startswith('/api/v1/projects/demo/')
        raw = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        requests.append((self.command, url.path.removeprefix('/api/v1/projects/demo/'),
                         parse_qs(url.query), json.loads(raw) if raw else None))
        status, body = replies.pop(0) if replies else (500, {})
        payload = json.dumps(body).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)

    do_GET = do_POST = do_PUT = receive


with TemporaryDirectory(dir=backup) as tmp, HTTPServer(('127.0.0.1', 0), Receiver) as server:
    root = Path(tmp)
    env = dict(PATH='/usr/bin:/bin', HOME=tmp, GIT_CONFIG_NOSYSTEM='1',
               GOODFLOWS_API_KEY='synthetic-token', GOODFLOWS_URL=f'http://127.0.0.1:{server.server_port}')
    subprocess.run(['git', 'init', '-q'], cwd=root, env=env, check=True)
    Thread(target=server.serve_forever, daemon=True).start()

    def cli(*args, plan=(), code=0, human=False):
        requests.clear()
        replies.extend(plan)
        proc = subprocess.run([binary, *args, *([] if human else ['--json'])],
                              env=env, cwd=root, timeout=10, capture_output=True, text=True)
        assert proc.returncode == code, (args, proc, requests)
        assert not replies and len(requests) == len(plan), (args, requests, replies)
        return (proc.stdout or proc.stderr) if human else json.loads(proc.stdout)

    web = root / '.agents/skills/verify-web/features'
    web.mkdir(parents=True)
    (web / 'ReadMe.md').write_text('---\nid: [invalid]\n---\n')
    (web / 'nested.md').mkdir()
    (web / 'login.md').write_text('---\npaths: [lib/login/**]\n---\n\n# Login screen\n')
    (web / 'notes.md').write_text('# Not mapped\n')
    event = cli('features', 'validate')
    assert event['type'] == 'feature_validation' and event['ok']
    assert event['dirs'] == [event['dir']] == [str(web)]
    assert event['features'] == ['login'] and event['skipped'] == ['notes']
    assert len(event['files']) == 2 and event['files'][1]['warnings']
    assert '2 checked: 2 ok, 0 failed' in cli('features', 'validate', human=True)

    (root / 'goodflows.toml').write_text('[reporting]\nproject="demo"\n[[jobs]]\nname="ci"\ncommand="false"\n')
    app = root / '.cursor/skills/verify-app/features'
    app.mkdir(parents=True)
    alias = root / 'alias'
    alias.symlink_to(web)
    dirs = ['--dir', str(web), '--dir=alias', '--dir', str(app)]
    assert 'pass --dir' in cli('features', 'validate', human=True, code=1)
    (app / 'a.md').write_text('---\nid: login\npaths: [app/**]\n---\n')
    (app / 'b.md').write_text('---\nid: [bad]\ntitle: 7\npaths: wrong\n---\n')
    (app / 'c.md').write_text('---\npaths: [src/**, false]\ntitle: {}\nid: login\n---\n')
    (app / 'd.md').write_text('---\n- not a mapping\n---\n')
    (app / 'e.md').write_text('---\nid: false\npaths: [1.5]\n---\n')
    broken = cli('features', 'validate', *dirs, '--dir', 'missing', code=1)
    duplicate = f'feature id login is used by {web}/login.md and {app}/a.md; give each file its own id'
    assert not broken['ok'] and broken['features'] == ['login', 'login'] and broken['skipped'] == ['notes']
    assert broken['errors'][0].startswith('could not read missing: ') and broken['errors'][1:] == [duplicate]
    diagnostics = {
        'b': ['id must be a nonempty string', 'title must be a string', 'paths must be a list of globs'],
        'c': ['title must be a string', 'paths must be a list of globs'],
        'd': ['the front matter is not a YAML mapping'],
        'e': ['unsupported front matter: only integer numbers are supported'],
    }
    failures = [dict(file=f'{app}/{name}.md', id=None, ok=False, warnings=[],
                     errors=[f'{app}/{name}.md: {error}' for error in errors])
                for name, errors in diagnostics.items()]
    assert broken['files'][3:] == failures, broken
    text = cli('features', 'validate', *dirs, human=True, code=1)
    expected = []
    for row in failures:
        expected.append(f"failed {row['file']}")
        expected.extend(f'  error: {e}' for e in row['errors'])
    expected.extend([f'error: {duplicate}', '7 checked: 3 ok, 4 failed; the files together have errors'])
    assert text.splitlines()[-len(expected):] == expected, text
    refused = cli('features', 'sync', *dirs, code=1, human=True)
    assert duplicate in refused and all(e in refused for row in failures for e in row['errors'])
    for name in diagnostics:
        (app / f'{name}.md').unlink()
    (app / 'a.md').write_text('---\npaths: [app/**]\nmetadata: {weight: 1.5}\n---\n')
    assert 'only integer numbers are supported' in cli('features', 'sync', *dirs, code=1, human=True)
    for metadata, problem in [
        ('[unfinished', 'not valid YAML'),
        ('*missing', 'unknown anchor'),
        ('{x: 1, "x": 2}', 'duplicate'),
        ('{true: 1, "true": 2}', 'duplicate key'),
        ('&loop [*loop]', 'expansion limit'),
        ('&item x\nagain: [' + '*item,' * 10001 + ']', 'expansion limit'),
        ('!custom value', 'YAML tags are not supported'),
        ('{threads: [{"sig=private": 1, "sig=private": 2}]}', 'duplicate'),
    ]:
        (app / 'a.md').write_text(f'---\npaths: [app/**]\nlinks: {metadata}\n---\n')
        refused = cli('features', 'sync', *dirs, code=1, human=True)
        assert problem in refused and 'sig=private' not in refused, refused
    (app / 'a.md').write_text('---\nid: 007\npaths: [app/**]\n---\n')
    assert cli('features', 'validate', *dirs)['features'] == ['login', '007']
    (app / 'a.md').write_text('# No paths\n')
    assert 'nothing to sync' in cli('features', 'validate', '--dir', str(app), code=1)['errors'][0]
    (app / 'dangling.md').symlink_to('missing')
    assert 'fix or remove the file' in cli('features', 'sync', *dirs, code=1, human=True)
    (app / 'dangling.md').unlink()
    (app / 'a.md').write_text('''---
metadata: {1: &name app, false: &label "  App  ", globs: &paths [app/**]}
id: *name
title: *label
paths: *paths
---
# Ignored
''')
    plan = [(201, dict(data=dict(version=4)))]
    event = cli('features', 'sync', *dirs, plan=plan)
    assert event == dict(type='feature_index', schema_version=1, version=4, features=['login', 'app'],
                         skipped=['notes'], dirs=[str(web), str(app)])
    assert requests == [('POST', 'feature-index', {}, dict(features=[
        dict(id='login', title='Login screen', paths=['lib/login/**']),
        dict(id='app', title='App', paths=['app/**'])]))]
    assert 'Skipped, no paths in front matter: notes' in cli('features', 'sync', *dirs, plan=plan, human=True)

    source = '''[evidence]
required_workflows = ["ci"]
[evidence.required_jobs]
ci = ["test", "lint"]
[[paths]]
glob = "private/**"
outcome = "needs_review"
'''
    (root / 'policy.toml').write_text(source)
    doc = dict(format='review-policy/1', **tomllib.loads(source))
    current = dict(version=3, previous_version=2, written_by=dict(user_id='admin'), note='Require ci',
                   active_settings=['paths'], policy=doc, effective=dict(doc, size=dict(max_changed_files=40)))
    get = (200, dict(data=current))
    put = (201, dict(data=dict(current, version=4)))
    endpoint = 'review-policy'
    event = cli('policy', 'get', '--version=3', '--effective', plan=[get])
    assert event == dict(type='review_policy', schema_version=1, effective=True, policy=current)
    assert requests == [('GET', endpoint + '/versions/3', {}, None)]
    text = cli('policy', 'get', '--effective', plan=[get], human=True)
    assert '# active settings: paths' in text and tomllib.loads(text) == current['effective']
    assert tomllib.loads(cli('policy', 'get', plan=[get], human=True)) == doc
    assert not cli('policy', 'set', 'policy.toml', plan=[get])['written']
    assert 'already written' in cli('policy', 'set', 'policy.toml', '--note', 'Require ci', plan=[get], human=True)
    assert cli('policy', 'set', 'policy.toml', '--note', 'New note', plan=[get, put])['written']
    assert requests == [('GET', endpoint, {}, None),
                        ('PUT', endpoint, {}, dict(previous_version=3, policy=doc, note='New note'))]
    assert 'Wrote review policy version 4' in cli('policy', 'set', 'policy.toml', '--previous-version', '3', plan=[put], human=True)
    assert requests == [('PUT', endpoint, {}, dict(previous_version=3, policy=doc))]
    assert not cli('policy', 'set', 'policy.toml', '--previous-version=3', plan=[get])['written']
    assert requests == [('PUT', endpoint, {}, dict(previous_version=3, policy=doc))]
    conflict = (409, dict(errors=dict(detail='previous_version is not the current policy version')))
    assert 'policy get' in cli('policy', 'set', 'policy.toml', '--previous-version=2', plan=[conflict], code=1, human=True)
    page = (200, dict(data=[current], next_cursor='next'))
    event = cli('policy', 'history', '--limit', '5', '--cursor=a+b&c', plan=[page])
    assert event == dict(type='review_policy_versions', schema_version=1, versions=[current], next_cursor='next')
    assert requests == [('GET', endpoint + '/versions', dict(limit=['5'], cursor=['a+b&c']), None)]
    assert 'v3  -  admin  Require ci\nnext cursor: next' in cli('policy', 'history', plan=[page], human=True)
    cli('policy', 'history', '--limit', '201', code=2, human=True)
    cli('policy', 'history', plan=[get], code=1, human=True)
    (root / 'policy.toml').write_text('[invalid')
    cli('policy', 'set', 'policy.toml', code=1, human=True)
    server.shutdown()

print('Feature and policy checks passed.')

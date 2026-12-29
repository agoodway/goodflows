"""Read the same stored run through Blood and (optionally) Rust on loopback."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import parse_qs, urlsplit
from uuid import uuid4

from check_reference import reference

here = Path(__file__).resolve().parent
blood = here / 'goodflows'
rust = reference(blood)
binaries = [blood, rust] if rust else [blood]
doc = json.loads((here.parent / 'tests/fixtures/workflow-runs/full.json').read_text())
uid = doc['run_id']
start, end = '2026-10-01T00:00:00Z', '2026-11-01T00:00:00Z'
run = dict(id=str(uuid4()), run_id=uid, inserted_at=end, document=doc, test_reports=[])
row = {k: v for k, v in doc.items() if k not in ('results', 'graph', 'requested_jobs', 'schema_version')}
row.update(id=run['id'], inserted_at=end, failed_jobs=['test'], outcome='failed', duration_ms=101,
           eligibility=dict(state='ineligible', detail=None))
page = dict(data=[row, dict(row, run_id=str(uuid4()), outcome='passed', failed_jobs=[], duration_ms=20)],
            next_cursor='abc-123_')
lane = dict(merged_count=4, defective_count=1, defect_count=2, defect_rate=0.25)
report = dict(lanes=dict(auto=lane, reviewed=lane, bypass=lane), policy_versions=[], rules=[],
              gaps=[], globs=[], unmatched_defect_count=0, defects=[], defects_truncated=False,
              unattributed_defect_count=0, **{'from': start, 'to': end})
requests = []


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        url = urlsplit(self.path)
        requests.append((url.path, parse_qs(url.query), self.headers.get('Authorization')))
        if self.server.pages:
            self.server.status, self.server.body = self.server.pages.pop(0)
        self.send_response(self.server.status)
        self.send_header('Content-Type', 'application/json')
        if self.server.status == 302:
            self.send_header('Location', '/unexpected')
        self.end_headers()
        self.wfile.write(json.dumps(self.server.body).encode())


with TemporaryDirectory() as tmp, HTTPServer(('127.0.0.1', 0), Handler) as server:
    server.status = 200
    server.pages = []
    Thread(target=server.serve_forever, daemon=True).start()
    env = dict(PATH='/usr/bin:/bin', HOME=tmp, PROJECT='demo', AUTH='synthetic-token',
               ENDPOINT=f'http://127.0.0.1:{server.server_port}')
    Path(tmp, 'goodflows.toml').write_text('''
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')

    def cli(*args, binary=blood, ok=True, human=False):
        p = subprocess.run([binary, *args, *([] if human else ['--json'])], cwd=tmp, env=env,
                           capture_output=True, text=True, timeout=8)
        assert (p.returncode == 0) == ok, (args, p.returncode, p.stdout[:400], p.stderr[:400])
        assert all(s not in p.stdout + p.stderr for s in ('private-body', env['AUTH'], '\x1b'))
        return p.stdout if human else json.loads(p.stdout)

    base = '/api/v1/projects/demo/workflow-runs'
    filters = ['--branch', 'fix/a+b&c', '--limit=2', '--cursor', 'abc-123_', '--ticket', 'GF-42']
    for args, body, expected in [(['list', *filters], page, dict(type='history_runs', runs=page['data'], next_cursor=page['next_cursor'])),
                                 (['show', uid], dict(data=run), dict(type='history_run', run=run))]:
        server.body = body
        expected['schema_version'] = 1
        for binary in binaries:
            assert cli('history', *args, binary=binary) == expected
            path, query, auth = requests[-1]
            assert auth == 'Bearer synthetic-token'
            if args[0] == 'list':
                assert path == base and query == dict(branch=['fix/a+b&c'], limit=['2'], cursor=['abc-123_'], ticket=['GF-42'])
            else:
                assert path == f'{base}/{uid}' and not query

    for result in doc['results']:
        result.update(command=None, error=None)
    logs = cli('history', 'logs', uid, '--job', 'test')['results']
    assert len(logs) == 2 and all(r['name'] == 'test' and r['command'] is None for r in logs)
    cli('history', 'logs', uid, '--job', 'absent', ok=False)
    cli('history', 'show', str(uuid4()), ok=False)
    server.body = page
    stats = cli('history', 'stats', '--scope', 'selected')
    assert requests[-1][1] == {'scope': ['selected']}
    assert (stats['runs'], stats['median_ms'], stats['p95_ms'], stats['failed_jobs']) == (2, 60.5, 101, {'test': 1})
    assert stats['next_cursor'] == page['next_cursor'] and stats['scope'] == 'page'
    row['workflow'] = '\x1b[31mred'
    lines = cli('history', 'list', human=True).splitlines()
    assert 'SCOPE' not in lines[0] and r'\u{1b}[31mred' in lines[1]
    page['data'][1]['execution'] = dict(scope='selected', config_mode='base')
    lines = cli('history', 'list', human=True).splitlines()
    assert lines[0].split()[-5:] == ['SCOPE', 'CONFIG', 'REQUIRED', 'RUN', 'ID']
    assert lines[1].split()[-4:] == ['-', '-', '-', uid]
    assert lines[2].split()[-4:-1] == ['selected', 'base', '-']
    server.body = dict(data=run)
    doc['links'] = dict(tickets=['GF-42\x07'])
    assert r'tickets: GF-42\u{7}' in cli('history', 'show', uid, human=True)
    server.body = dict(data=[], next_cursor=None)
    assert cli('history', 'stats')['median_ms'] is None
    server.body = dict(data=report)
    assert cli('policy', 'calibration', '--from', start, '--to', end)['report'] == report
    assert requests[-1][:2] == ('/api/v1/projects/demo/calibration', {'from': [start], 'to': [end]})
    assert '25%' in cli('policy', 'calibration', human=True)
    count = len(requests)
    project = env.pop('PROJECT')
    for args in [('list',), ('show', uid)]:
        error = cli('history', *args, ok=False)
        assert f'history {args[0]} requires a project: set PROJECT (reporting project_env)' in error['message']
    env['PROJECT'] = project
    for args in [('history', 'list', '--limit', '201'), ('history', 'show', '../bad'),
                 ('history', 'stats', '--scope', 'bad'), ('policy', 'calibration', '--from', end, '--to', start)]:
        assert cli(*args, ok=False)['code'] == 'usage'
    assert len(requests) == count
    server.body = dict(data='private-body')
    for status in (200, 302, 401, 404, 500):
        server.status = status
        cli('history', 'list', ok=False)
        count += 1
        assert len(requests) == count
    event = dict(id=12, type='verdict', number=7, inserted_at=start, data={'state': 'ready'})
    for binary in binaries:
        server.status = 200
        server.body = dict(data=[event], next_cursor=12)
        assert cli('events', '--after', '5', '--limit=1', '--wait', '0', '-n', '7', binary=binary) == dict(
            type='project_events', schema_version=1, events=[event], next_cursor=12)
        assert requests[-1] == ('/api/v1/projects/demo/events', dict(after=['5'], limit=['1'], wait=['0'],
                              change_request=['7']), 'Bearer synthetic-token')
        assert '#7' in cli('events', binary=binary, human=True)
        server.body['data'].append(dict(event, number=8, data='private-body'))
        assert cli('events', '-n', '7', binary=binary, ok=False)['type'] == 'error'
        server.status, server.body = 410, dict(latest_cursor=9)
        assert '--after 9' in cli('events', '--after', '1', binary=binary, ok=False)['message']
        server.pages = [(410, server.body), (200, dict(data=[], next_cursor=11)),
                        (200, dict(data=[event], next_cursor=12)), (500, {})]
        p = subprocess.run([binary, 'events', '--follow', '--after', '1', '--json'], cwd=tmp, env=env,
                           capture_output=True, text=True, timeout=8)
        assert p.returncode != 0 and not server.pages, p
        gap, result, error = map(json.loads, p.stdout.splitlines())
        assert gap['skipped'] and gap['next_cursor'] == 9 and result['events'] == [event] and error['type'] == 'error'
        assert [q for _, q, _ in requests[-4:]] == [dict(after=[n], wait=['30']) for n in ('1','9','11','12')]
    server.shutdown()
print('remote history, diagnostics, page statistics, calibration and events passed')

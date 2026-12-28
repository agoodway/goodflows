"""Exercise the Blood CLI with synthetic credentials and a loopback receiver."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from uuid import uuid4


binary = Path(__file__).with_name('goodflows').resolve()
requests = []
token = 'demo-auth-value'
secret = 'demo-private-value'


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        raw = self.rfile.read(int(self.headers['Content-Length']))
        body = json.loads(raw)
        requests.append((self.path, self.headers['Authorization'], raw))
        timing = 'report' in body
        data = dict(id=str(uuid4()), duplicate=False)
        if timing:
            data.update(report_id=body['report']['report_id'], status='complete')
        else:
            data.update(run_id=body['run_id'])
        self.send_response(503 if self.server.offline else 201)
        self.end_headers()
        self.wfile.write(json.dumps({'data': data}).encode())


with TemporaryDirectory() as tmp, HTTPServer(('127.0.0.1', 0), Receiver) as server:
    root = Path(tmp)
    server.offline = True
    Thread(target=server.serve_forever, daemon=True).start()
    env = dict(PATH=f'{root}:/usr/bin:/bin', HOME=tmp, PROJECT='demo', AUTH=token,
               ENDPOINT=f'http://127.0.0.1:{server.server_port}', KEY='caller')
    provider = root / 'op'
    provider.write_text(f'''#!/bin/sh
echo "$@" >> reads
test "$*" = 'read --no-newline op://ci/demo/key' || exit 1
printf %s '{secret}'
''')
    provider.chmod(0o700)
    header = dict(event='suite_started', format='test-timings/1', suite_id='demo', report_id='report-1',
                  started_at='2026-11-01T00:00:00Z', runner=dict(name='jest', version='1.0'),
                  partition=None, partition_count=None, seed=None, filters=dict(include=[], exclude=[]),
                  received_offset_us=0)
    (root / 'timings').write_text(json.dumps(header) + '\n')
    config = root / 'goodflows.toml'
    config.write_text(r"""
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
history=true
[settings.secrets]
KEY='op://dev/demo/key'
UNUSED='op://dev/demo/unused'
[environments.ci.settings.secrets]
KEY='op://ci/demo/key'
[[jobs]]
name='test'
secrets=['KEY']
condition='test "$KEY" = caller && test -z "$AUTH$GOODFLOWS_REPORT_DIR"'
reports=['test-timings']
command='''set -e
test -z "$AUTH"
test "$KEY" != caller
printf %s "${KEY%%-*}"
sleep .05
printf '%s\n' "-${KEY#*-}"
echo "$KEY" >&2
printf '{"key":"%s"}' "$KEY" > "$GOODFLOWS_OUTPUT"
if test -n "$GOODFLOWS_REPORT_DIR"; then
  cp timings "$GOODFLOWS_REPORT_DIR/report.jsonl"
  sed "s/jest/$KEY/" timings > "$GOODFLOWS_REPORT_DIR/private.jsonl"
fi'''
[[jobs]]
name='plain'
command='test "$KEY" = caller && test -z "$AUTH$GOODFLOWS_REPORT_DIR"'
[[jobs]]
name='skip'
secrets=['KEY']
condition='false'
command='exit 1'
[[workflows.other.jobs]]
name='unreachable'
secrets=['UNUSED']
command='exit 1'
""")

    def run(*args, code=0):
        p = subprocess.run([binary, *args, '--json'], cwd=root, env=env, capture_output=True, text=True, timeout=8)
        for value in [secret, token]:
            assert value not in p.stdout + p.stderr
        assert p.returncode == code, (p.stdout, p.stderr)
        return [json.loads(line) for line in p.stdout.splitlines()]

    events = run('run', '--env=ci', '--log-dir=logs', '--history')
    summary = events[-1]
    local = Path(summary['history_file']).read_text()
    assert secret not in local and token not in local
    assert not {'outputs', 'stdout_log', 'stdout_tail', 'stderr_log', 'stderr_tail'} & json.loads(local)['results'][0].keys()
    assert [r['status'] for r in summary['results']] == ['passed', 'passed', 'skipped']
    assert summary['results'][0]['outputs'] == {'key': '[redacted]'}
    for stream in ('stdout_log', 'stderr_log'):
        assert Path(summary['results'][0][stream]).read_bytes() == b'[redacted]\n'
    assert ''.join(e['data'] for e in events if e['type'] == 'job_output').count('[redacted]') == 2
    assert (root / 'reads').read_text().splitlines() == ['read --no-newline op://ci/demo/key']
    assert run('last') == [summary]
    assert events[-2]['status'] == 'pending'
    folder = Path(events[-2]['run_dir'])
    assert folder.name == summary['run_id'] and len(requests) == 2
    for (path, auth, raw), endpoint in zip(requests, ['test-reports', 'workflow-runs']):
        assert path == '/api/v1/projects/demo/' + endpoint and auth == 'Bearer ' + token
        assert secret.encode() not in raw and token.encode() not in raw
        body = json.loads(raw)
        assert body['environment'] == 'ci' and body['workflow'] == 'default'
        assert body.get('run_id', body.get('workflow_run_id')) == folder.name
    assert json.loads(requests[0][2])['report']['records'] == [header]
    assert 'outputs' not in json.loads(requests[1][2])['results'][0]
    server.offline = False
    retry = ('reports', 'upload', folder)
    snapshot = folder / '0.json'
    snapshot.write_bytes(requests[0][2] + b' ')
    assert run(*retry, code=1)[0]['status'] == 'invalid' and len(requests) == 2
    snapshot.write_bytes(requests[0][2])
    assert run(*retry)[0]['status'] == 'acknowledged'
    run(*retry)
    assert len(requests) == 4 and requests[2:] == requests[:2]
    del env['PROJECT']
    assert run('run', '--env', 'ci')[-2]['reason'] == 'project_unset'
    assert len(requests) == 4 and [d for d in folder.parent.iterdir() if d.is_dir()] == [folder]
    assert run('run', code=1)[0]['code'] == 'secret_unavailable'
    env['PROJECT'] = 'demo'
    server.offline = True
    pending = run('run', '--jobs=plain', '--require-passed=plain', '--require-reporting', code=1)[-1]
    assert pending['delivery'] == 'pending' and pending['success'] and pending['exit_code'] == 1
    assert run('last', code=1) == [pending]
    assert json.loads(requests[-1][2])['requirements'] == pending['requirements']
    server.offline = False
    assert run('run', '--jobs=plain', '--require-reporting')[-1]['delivery'] == 'acknowledged'
    server.shutdown()

print('Blood secret and reporting checks passed')

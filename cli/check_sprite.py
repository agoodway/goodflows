"""Exercise the native Sprite service through the local Sprite fixture."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import hashlib
import json
import os
from pathlib import Path
import shlex
import shutil
import signal
import socketserver
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
import threading
import time
import uuid

from check_reference import reference

here = Path(__file__).resolve().parent
blood = here / 'goodflows'
release_dir = Path(sys.argv[2]).resolve() if sys.argv[1:2] == ['--release-dir'] else None
rust = None if release_dir else reference(blood)
fixture = here.parent / 'tests/fixtures/fake-sprite'
identity = 'T-42; echo not-a-command'
holds = []
publisher = 'sk_controller_fixture'
grant = 'ck_one_run_fixture'
requests = []


class ProjectAPI(BaseHTTPRequestHandler):
    mint = 201
    revoke = 204
    pending = ''

    def log_message(self, *args):
        pass

    def handle_request(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        path = self.path.removeprefix('/api/v1/projects/demo/')
        body = json.loads(raw) if raw and path != '/object' else {}
        requests.append((self.command, path, self.headers.get('Authorization'), body))
        status, data = 200, {}
        if release_dir and path == asset:
            status, data = self.server.archive_status, archive.read_bytes() if self.server.archive_status == 200 else b''
        elif release_dir and path == asset + '.sha256':
            data = self.server.checksum
        elif path == 'cache-keys':
            status, data = self.mint, dict(id='key-1', token=grant)
        elif path == 'cache-keys/key-1':
            status = self.revoke
        elif path == 'workflow-runs':
            status = 503 if body['workflow'] == self.pending else 201
            data = dict(id=str(uuid.uuid4()), run_id=body['run_id'], duplicate=False)
        elif path == 'test-reports':
            data = dict(id=str(uuid.uuid4()), report_id=body['report']['report_id'], duplicate=True, status='complete')
        elif path.startswith('caches/entries/') and self.command == 'POST':
            self.server.entry = dict(body, key=path.split('/')[-1], download_url=origin + '/object')
            status, data = 201, dict(upload_id='first', upload_url=origin + '/object',
                                     upload_headers={'content-type': 'application/' + body.get('compression', 'gzip'),
                                                     'content-length': str(body['size'])})
        elif path == '/object' and self.command == 'PUT':
            self.server.archive = raw
        elif path == '/object':
            data = self.server.archive
        elif path == 'caches/uploads/first/commit':
            self.server.ready = True
        elif getattr(self.server, 'ready', False) and path.startswith('caches/entries/' + self.server.entry['key']):
            data = self.server.entry
        else:
            status = 404
        self.send_response(status)
        self.end_headers()
        if status != 204:
            self.wfile.write(data if isinstance(data, bytes) else json.dumps(dict(data=data)).encode())

    do_GET = do_POST = do_PUT = do_DELETE = handle_request


class Tasks(BaseHTTPRequestHandler):
    unavailable = False

    def do_PUT(self):
        self.rfile.read(int(self.headers.get('Content-Length', 0)))
        holds.append((self.command, self.path))
        self.send_response_only(503 if self.unavailable else 200 if self.command == 'PUT' else 204)
        self.end_headers()

    do_DELETE = do_PUT


with TemporaryDirectory() as tmp, socketserver.UnixStreamServer(tmp + '/api.sock', Tasks) as server, \
        HTTPServer(('127.0.0.1', 0), ProjectAPI) as api:
    origin = f'http://127.0.0.1:{api.server_port}'
    threading.Thread(target=api.serve_forever, daemon=True).start()
    root = Path(tmp)
    project = root / 'repo'
    project.mkdir()
    shutil.copytree(fixture, root / 'bin')
    env = dict(PATH=f'{root}/bin:/usr/bin:/bin', HOME=tmp, SPRITE_ORG='testorg', FAKE_SPRITE_ROOT=tmp,
               SPRITE_TOKEN='dummy-controller-only', FORWARD='private-demo-value')
    subprocess.run(['git', 'init', '-q', '-b', 'fixture'], cwd=project, env=env, check=True)
    subprocess.run(['git', '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.org',
                    'commit', '-q', '--no-gpg-sign', '--allow-empty', '-m', 'baseline'], cwd=project, env=env, check=True)
    commit = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=project, env=env, text=True).strip()
    config = project / 'goodflows.toml'
    text = '''[settings]
sprite_prefix = 'blood'
[sprite]
setup = 'test ! -e "$GOODFLOWS_SPRITE_STATE_DIR/prepared" && touch "$GOODFLOWS_SPRITE_STATE_DIR/prepared" && echo "$FORWARD"'
resume = 'test -f "$GOODFLOWS_SPRITE_STATE_DIR/prepared" && echo resumed'
pass_env = ['FORWARD']
[[workflows.ci.jobs]]
name = 'test'
command = 'test -f shipped && test ! -e .env && test ! -e private && test ! -e goodflows.local.toml && test -z "$SPRITE_TOKEN" && test -n "$FORWARD" && echo from-sprite && echo "$FORWARD"'
[[workflows.slow.jobs]]
name = 'pause'
command = 'sleep 20'
[[workflows.broken.jobs]]
name = 'fail'
command = 'echo failure-tail; exit 17'
[[workflows.display.jobs]]
name = 'render'
[[workflows.display.jobs.steps]]
id = 'check'
command = 'echo visible-output; echo "$FORWARD" >&2'
'''
    config.write_text(text)
    (project / 'shipped').write_text('dirty source')
    (project / 'private').write_text(env['FORWARD'])
    (project / '.env').write_text('excluded')
    (project / 'goodflows.local.toml').write_text('not valid TOML')
    threading.Thread(target=server.serve_forever, daemon=True).start()

    def run(*args, code=0, binary=blood, human=False, **extra):
        result = subprocess.run([binary, *args, *([] if human else ['--json'])], cwd=project, env=env | extra, timeout=35,
                                capture_output=True, text=True, stdin=subprocess.DEVNULL)
        assert env['FORWARD'] not in result.stdout + result.stderr and env['SPRITE_TOKEN'] not in result.stdout + result.stderr
        assert all(key not in result.stdout + result.stderr for key in (publisher, grant))
        assert result.returncode == code, (args, result.returncode, result.stdout[-1500:], result.stderr)
        if human:
            return result.stdout
        return [json.loads(line) for line in result.stdout.splitlines()]

    try:
        if release_dir:
            subprocess.run([here / 'sprite-test/build.sh', root / 'controller'], check=True)
            controller = root / 'controller/goodflows'
            hello = json.loads(subprocess.check_output([controller, '__sprite-agent', 'hello']))
            version, arch = hello['version'], hello['arch']
            archive = release_dir / f'goodflows-blood-v{version}-{arch}-unknown-linux-gnu.tar.gz'
            asset = f'/v{version}/{archive.name}'
            broken = version + '-' + hashlib.sha256(controller.read_bytes()).hexdigest()[:16]
            flags = dict(binary=controller, GOODFLOWS_TEST_RELEASE_URL=origin, FAKE_SPRITE_BROKEN_RUNNER=broken)
            api.archive_status = 503
            run('run', 'ci', '--sprite', identity, code=1, **flags)
            assert [r[1] for r in requests] == [asset]
            api.archive_status = 200
            api.checksum = b'0' * 64
            rejected = run('run', 'ci', '--sprite', identity, code=1, **flags)
            assert 'checksum' in rejected[-1]['message']
            assert [r[1] for r in requests] == [asset, asset, asset + '.sha256']
            api.checksum = Path(str(archive) + '.sha256').read_bytes()
            with tarfile.open(archive) as package:
                expected = package.extractfile('goodflows').read()
            assert b'GOODFLOWS_TEST_' not in expected
            for cached in (False, True):
                events = run('run', 'ci', '--sprite', identity, **flags)
                event = next(e for e in events if e['type'] == 'sprite_runner_fallback')
                assert event['cached'] == cached and events[-1]['success']
                assert Path(run('sprite', 'status', identity, binary=controller)[0]['supervisor']['runner']).read_bytes() == expected
                assert len(requests) == 5 and all(r[2] is None for r in requests)
            assert not (project / f'.goodflows/sprites/runners/v{version}-{arch}').exists()
            print('Blood release verification, installation and cache reuse passed')
            raise SystemExit(0)

        run('run', 'ci', '--sprite', identity, '--detach', code=2)
        run('sprite', 'logs', identity, '--run', '../oops', code=2)
        config.write_text(text.replace("['FORWARD']", "['UNSET_NAME']"))
        run('run', 'ci', '--sprite', identity, code=1)
        config.write_text(text.replace("['FORWARD']", "['SPRITE_TOKEN']"))
        run('run', 'ci', '--sprite', identity, code=1)
        assert not (root / 'argv.log').exists()
        config.write_text(text)
        status = ('sprite', 'status', identity)
        assert run(*status)[0]['state'] == 'absent'
        run(*status, code=1, FAKE_SPRITE_REPORTED_ORG='different')
        run(*status, code=3, FAKE_SPRITE_UNREACHABLE='1')
        Tasks.unavailable = True
        denied = run('run', 'ci', '--sprite', identity, code=3)
        assert any(e.get('phase') == 'interrupted' and 'wake hold' in e['terminal']['reason'] for e in denied)
        assert run(*status)[0]['prepared'] is None
        Tasks.unavailable = False
        probe = text.replace('echo from-sprite', 'printf %s "$FORWARD" | sha256sum > forwarded.sha256 && echo from-sprite')
        config.write_text(probe + "[reporting]\nproject = 'demo'\nhistory = true\n")
        (root / 'fail-once-ops').write_text('hello')
        events = run('run', 'ci', '--sprite', identity, '--log-dir', 'out')
        assert not any(e['type'] == 'sprite_runner_fallback' for e in events)
        config.write_text(text)
        assert events[-1]['type'] == 'summary' and events[-1]['success']
        uid = events[-1]['run_id']
        assert ('PUT', f'/v1/tasks/gf-{uid}') in holds
        bundle = Path(next(e['bundle'] for e in events if e['type'] == 'sprite_collected'))
        assert (bundle / 'record.json').exists() and (bundle / 'results/logs').exists()
        manifest = json.loads((bundle / 'results/reports' / uid / 'manifest.json').read_text())
        assert manifest['project'] == 'demo' and manifest['state'] == 'finalized'
        assert manifest['run_record'] == {'schema_version': 1}
        assert not (bundle / 'results/reports' / uid / 'run-record.ack.json').exists()
        assert env['FORWARD'] not in (root / 'argv.log').read_text()
        for file in bundle.rglob('*'):
            if file.is_file():
                assert env['FORWARD'].encode() not in file.read_bytes(), file
        current = run(*status)[0]
        assert current['owner']['identity'] == identity
        assert Path(current['supervisor']['runner']).read_bytes() == blood.read_bytes()
        if rust:
            assert current['owner'] == run(*status, binary=rust)[0]['owner']
            assert run('sprite', 'collect', identity, '--run', uid, '--output', 'rust-copy', binary=rust)[-1]['complete']
            shutil.rmtree(project / 'rust-copy')
        assert any(e['type'] == 'summary' for e in run('sprite', 'logs', identity, '--run', uid))
        assert run('sprite', 'collect', identity, '--run', uid)[0]['already_collected']
        assert run('sprite', 'collect', identity, '--run', uid, '--output', 'copy')[0]['complete']
        copied = project / 'copy/result/record.json'
        copied.write_text('local changes')
        run('sprite', 'collect', identity, '--run', uid, '--output', 'copy', code=3)
        assert copied.read_text() == 'local changes'
        shutil.rmtree(project / 'copy')
        assert run('sprite', 'cancel', identity, '--run', uid)[0]['status'] == 'already_terminal'
        owner = next(root.glob('s/*/.goodflows/owner.json'))
        digest = owner.parent / 'runs' / uid / 'source' / 'forwarded.sha256'
        assert digest.read_text().split()[0] == hashlib.sha256(env['FORWARD'].encode()).hexdigest()
        original = owner.read_text()
        scope = {k: current['owner'][k] for k in ('organization', 'prefix', 'identity')}
        header = json.loads((owner.parent / 'runs' / uid / 'header.json').read_text())

        def submit(run_id):
            frames = [json.dumps(obj).encode() for obj in (header | {'run_id': run_id}, {'FORWARD': env['FORWARD']})]
            body = b''.join(len(frame).to_bytes(8, 'big') + frame for frame in frames)
            result = subprocess.run([blood, '__sprite-agent', 'submit', json.dumps(scope).encode().hex()],
                                    env=env | {'HOME': str(owner.parent.parent)}, input=body,
                                    capture_output=True, timeout=5, check=True)
            return json.loads(result.stdout)

        # A replay needs no archive. A new run with a truncated upload must never start.
        replay = submit(uid)
        assert replay['status'] == 'existing' and replay['record']['phase'] == 'completed'
        truncated = str(uuid.uuid4())
        assert submit(truncated)['status'] == 'transfer_failed'
        assert not (owner.parent / 'runs' / truncated / 'source').exists()
        assert ('PUT', f'/v1/tasks/gf-{truncated}') not in holds
        owner.write_text(json.dumps(json.loads(original) | {'sprite_id': 'different'}))
        run('sprite', 'destroy', identity, '--yes', code=1)
        owner.write_text(original)
        (root / 'cut-summary').touch()
        layer = project / 'goodflows.repo.toml'
        layer.write_text('invalid repo layer')
        again = run('run', 'ci', '--sprite=' + identity, '--base-only')
        layer.unlink()
        assert any(e.get('phase') == 'resume' for e in again)
        assert sum(e['type'] == 'run_started' for e in again) == 1 and again[-1]['success']
        failed = run('run', 'broken', '--sprite', identity, '-c', 'goodflows.toml', '--require-passed=fail',
                     '--require-complete', '--base-only', code=1)
        assert failed[-1]['type'] == 'summary' and not failed[-1]['success']
        prefix = ['goodflows', 'run', 'broken', '--config=goodflows.toml', f'--sprite={identity}']
        assert shlex.split(failed[-1]['rerun_command']) == prefix + ['--jobs=fail', '--require-passed=fail', '--base-only']
        assert shlex.split(failed[-1]['rerun_workflow_command']) == prefix + ['--require-passed=fail', '--require-complete', '--base-only']
        assert any(e['type'] == 'sprite_collected' and e['complete'] for e in failed)
        display = ('run', 'display', '--sprite', identity)
        for options in [(), ('--output', 'failures')]:
            out = run(*display, *options, human=True)
            assert 'visible-output' not in out and '→ render' not in out and 'render/check' not in out, out
            assert 'workflow: display\nworkdir: ' in out and 'render PASSED  ' in out, out
        out = run(*display, '--output=stream', human=True)
        assert '→ render\n  → render/check\n' in out and '  render/check PASSED  ' in out, out
        assert '[render/check stdout] visible-output\n' in out and '[render/check stderr] [redacted]' in out, out
        out = run('run', 'broken', '--sprite', identity, '--output=failures', human=True, code=1)
        progress, _, failures = out.partition('\nFailures\n')
        assert 'fail FAILED  ' in progress and 'exit=17' in progress and 'failure-tail' not in progress, out
        assert 'failure-tail\n' in failures and '--sprite=' in failures, out
        events = run(*display, '--output=failures')
        assert any(e['type'] == 'job_output' and 'visible-output' in e['data'] for e in events)
        assert events[-1]['type'] == 'summary' and events[-1]['success']
        cached = text + '''
[reporting]
project_env = 'PROJECT'
history = true
[cache]
remote = 'goodflows'
scope = 'env.BRANCH'
[workflows.build.cache]
local = false
[[workflows.build.jobs]]
name = 'install'
command = 'test -z "$GOODFLOWS_API_KEY$GOODFLOWS_CACHE_KEY$GOODFLOWS_SPRITE_CACHE$BRANCH" && (test -f deps/file || (mkdir deps && echo fresh > deps/file))'
[[workflows.build.jobs.caches]]
name = 'deps'
paths = ['deps']
[[workflows.build.jobs]]
name = 'verify'
workflow = 'suite'
[[workflows.suite.jobs]]
name = 'test'
reports = ['test-timings']
command = 'cp timings "$GOODFLOWS_REPORT_DIR/report.jsonl"'
'''
        (project / 'timings').write_text(json.dumps(dict(event='suite_started', format='test-timings/1',
            suite_id='demo', report_id='report-1', started_at='2026-11-01T00:00:00Z', runner=dict(name='jest', version='1'),
            partition=None, partition_count=None, seed=None, filters=dict(include=[], exclude=[]), received_offset_us=0)) + '\n')
        config.write_text(cached)
        creds = dict(GOODFLOWS_API_KEY=publisher, GOODFLOWS_URL=origin, PROJECT='demo', BRANCH='topic/cache')
        build = ('run', 'build', '--sprite', identity)
        assert run(*build, '--require-reporting', code=2)[0]['code'] == 'reporting_unavailable'
        first = run(*build, '--require-reporting', '--ticket=GF-32', GITHUB_ACTIONS='true', **creds)
        assert first[-1]['delivery'] == 'acknowledged'
        assert requests[0][1] == 'cache-keys' and requests[0][3] == dict(name='goodflows sprite run',
            access='read_write', scope='topic/cache', ttl_seconds=86400)
        assert any(method == 'DELETE' and path == 'cache-keys/key-1' for method, path, _, _ in requests)
        assert [(p, b['workflow']) for _, p, _, b in requests if p in ('workflow-runs', 'test-reports')] == [
            ('test-reports', 'suite'), ('workflow-runs', 'suite'), ('workflow-runs', 'build')], requests
        assert all(b['source'] == dict(commit=commit, branch='fixture', dirty=True)
                   for _, p, _, b in requests if p in ('workflow-runs', 'test-reports'))
        assert all(b['links'] == {'tickets': ['GF-32']} and 'ci' not in b
                   for _, p, _, b in requests if p == 'workflow-runs')
        assert api.ready
        count = len(requests)
        assert run('sprite', 'collect', identity, '--run', first[-1]['run_id'], **creds)[0]['already_collected']
        assert len(requests) == count
        # A different controller has only the collected bundle, no local spool.
        recovered = Path(next(e['bundle'] for e in first if e['type'] == 'sprite_collected'))
        suite = next(e['run_id'] for e in first if e['type'] == 'summary' and e.get('parent_run_id'))
        spool = recovered / 'results/reports' / suite
        local_spool = project / '.goodflows/reports' / suite
        assert (local_spool / 'run-record.ack.json').is_file()
        assert json.loads((local_spool / 'manifest.json').read_bytes())['version'] == 3
        shutil.rmtree(local_spool)
        snapshot = spool / 'test/pending/000.json'
        original_report = snapshot.read_bytes()
        snapshot.write_bytes(original_report + b' ')
        run('reports', 'upload', spool, code=1, **creds)
        assert len(requests) == count
        snapshot.write_bytes(original_report)
        for _ in range(2):
            assert run('reports', 'upload', spool, **creds)[-1]['status'] == 'acknowledged'
        assert [p for _, p, *_ in requests[count:]] == ['test-reports', 'workflow-runs']
        assert run('sprite', 'collect', identity, '--run', first[-1]['run_id'])[0]['already_collected']
        ProjectAPI.pending = 'suite'
        second = run(*build, '--require-reporting', code=1, **creds)
        assert second[-1]['delivery'] == 'pending' and second[-1]['exit_code'] == 1
        assert any(e['type'] == 'cache_restored' and e.get('tier') == 'remote' for e in second), second
        assert any('scope=topic%2Fcache' in path for _, path, _, _ in requests)
        child_id = next(e['run_id'] for e in second if e['type'] == 'summary' and e.get('parent_run_id'))
        assert [e['run_id'] for e in second if e['type'] == 'run_uploaded'] == [second[-1]['run_id']]
        assert second[-1]['success'] and second[-1]['outcome'] == 'passed'
        retry = project / '.goodflows/reports' / child_id
        count = len(requests)
        ProjectAPI.pending = ''
        assert run('reports', 'upload', retry, '--base-only', **creds)[-1]['status'] == 'acknowledged'
        assert len(requests) == count + 1 and requests[-1][3]['run_id'] == child_id
        ProjectAPI.pending = 'suite'
        for _, path, auth, _ in requests:
            expected = grant if path.startswith('caches/') else publisher
            assert auth == (None if path == '/object' else 'Bearer ' + expected), path
        ProjectAPI.mint = 403
        config.write_text(cached.replace('local = false', 'local = true'))
        fallback = run(*build, **creds)
        assert sum(e['type'] == 'cache_remote_unavailable' for e in fallback) == 1
        assert fallback[-1]['delivery'] == 'pending'
        again = run(*build, **creds)
        assert any(e['type'] == 'cache_restored' and e.get('tier') == 'local' for e in again), again
        ProjectAPI.mint, ProjectAPI.revoke, ProjectAPI.pending = 201, 503, ''
        readonly = cached + '\n[environments.ro.cache]\nwrite = false\n'
        config.write_text(readonly.replace("['FORWARD']", "['FORWARD', 'GITHUB_ACTIONS', 'GITHUB_RUN_ID']"))
        requests.clear()
        read = run(*build, '--env=ro', GITHUB_ACTIONS='true', GITHUB_RUN_ID='78124', **creds)
        assert [b['ci'] for _, p, _, b in requests if p == 'workflow-runs'] == [dict(provider='github_actions', run_id='78124')] * 2
        config.write_text(readonly)
        assert requests[0][3]['access'] == 'read' and read[-1]['delivery'] == 'acknowledged'
        receipt = Path(next(e['receipt'] for e in read if e['type'] == 'sprite_run')).parent
        assert (receipt / 'cache-key.json').exists()
        ProjectAPI.revoke = 204
        run(*status, **(creds | {'PROJECT': 'different'}))
        assert (receipt / 'cache-key.json').exists()
        run(*status, **creds)
        assert not (receipt / 'cache-key.json').exists()
        requests.clear()
        (root / 'inject-summaries').write_text(json.dumps(dict(type='summary', run_id='../bad',
            parent_run_id='@ROOT@', workflow='suite')) + '\n')
        (root / 'inject-after-summary').touch()
        clean = run(*build, '--require-reporting', **(creds | {'BRANCH': ''}))
        (root / 'inject-summaries').unlink()
        assert clean[-1]['delivery'] == 'acknowledged' and requests[0][3]['scope'] == 'fixture'
        assert len([e for e in clean if e['type'] == 'run_uploaded']) == 2
        assert all(key not in (root / 'argv.log').read_text() for key in (publisher, grant))
        for folder in (project / '.goodflows', owner.parent / 'runs'):
            for file in folder.rglob('*'):
                if file.is_file():
                    data = file.read_bytes()
                    assert publisher.encode() not in data and grant.encode() not in data, file
        # A trailing byte changes the Linux runner's content ID without changing
        # its behavior. Fallback must install a different ID than the broken one.
        alternate = rust or root / 'alternate'
        if not rust:
            alternate.write_bytes(blood.read_bytes() + b'\0')
            alternate.chmod(0o755)
        for by_signal in (False, True):
            requests.clear()
            child = subprocess.Popen([blood, 'run', 'slow', '--sprite', identity, '--json'], cwd=project,
                                     env=env | creds, stdout=subprocess.PIPE, text=True)
            deadline = time.monotonic() + 15
            while time.monotonic() < deadline:
                current = run(*status)[0]
                if current['busy'] and any(r['phase'] == 'running' for r in current['runs']):
                    break
                time.sleep(.1)
            else:
                raise AssertionError(current)
            if by_signal:
                child.terminate()
            else:
                child.kill()
                child.wait(timeout=5)
                active = current['active_run_id']
                task = f'/v1/tasks/gf-{active}'
                before = holds.count(('PUT', task))
                deadline = time.monotonic() + 6
                while holds.count(('PUT', task)) == before:
                    assert time.monotonic() < deadline, holds
                    time.sleep(.1)
                run('run', 'ci', '--sprite', identity, code=1)
                installed = set(owner.parent.glob('runners/*/goodflows'))
                run('run', 'ci', '--sprite', identity, code=1, GOODFLOWS_SPRITE_RUNNER=str(alternate))
                assert set(owner.parent.glob('runners/*/goodflows')) == installed
                run('sprite', 'destroy', identity, '--yes', code=1)
                assert run(*status)[0]['active_run_id'] == active
                assert not run('sprite', 'collect', identity, '--run', active, **creds)[0]['complete']
                assert not any(method == 'DELETE' for method, *_ in requests)
                assert run('sprite', 'cancel', identity, '--run', active, binary=rust or blood)[-1]['acknowledged']
                deadline = time.monotonic() + 10
                while run(*status)[0]['busy']:
                    assert time.monotonic() < deadline
                    time.sleep(.1)
                assert run('sprite', 'collect', identity, '--run', active, **creds)[0]['phase'] == 'cancelled'
                assert [path for method, path, *_ in requests if method == 'DELETE'] == ['cache-keys/key-1']
                assert not any(path == 'workflow-runs' for _, path, *_ in requests)
                assert ('DELETE', task) in holds
                child.stdout.close()
                continue
            output, _ = child.communicate(timeout=10)
            rows = [json.loads(line) for line in output.splitlines()]
            assert any(e['type'] == 'sprite_collected' and e['phase'] == 'cancelled' for e in rows), rows
            assert child.returncode == 143 and any(e['type'] == 'sprite_cancel' and e['acknowledged'] for e in rows)
            assert [path for method, path, *_ in requests if method == 'DELETE'] == ['cache-keys/key-1']
        # A version-matched replacement runner can resume an idle Sprite.
        config.write_text(text.replace(' && echo "$FORWARD"', ''))
        hello = json.loads(subprocess.check_output([blood, '__sprite-agent', 'hello']))
        version = hello['version']
        native = version + '-' + hashlib.sha256(blood.read_bytes()).hexdigest()[:16]
        cache = project / f".goodflows/sprites/runners/v{version}-{hello['arch']}"
        assert not cache.exists()
        # Simulate the opposite architecture with an executable that answers
        # for the wrong machine. A successful but incompatible hello is final.
        other, alias = ('aarch64', 'arm64') if hello['arch'] == 'x86_64' else ('x86_64', 'amd64')
        foreign = cache.parent / f'v{version}-{other}'
        foreign.mkdir(mode=0o700, parents=True)
        probe = f"#!/bin/sh\necho '{json.dumps(hello)}'\n".encode()
        (foreign / 'goodflows').write_bytes(probe)
        probe_hash = hashlib.sha256(probe).hexdigest()
        (foreign / 'goodflows.sha256').write_text(probe_hash)
        uname = root / 'bin/uname'
        uname.write_text(f'#!/bin/sh\necho {alias}\n')
        uname.chmod(0o755)
        mismatch = run('run', 'ci', '--sprite', identity, code=1)
        uname.unlink()
        assert 'does not match' in mismatch[-1]['message']
        runners = owner.parent / 'runners'
        assert (runners / f'{version}-{probe_hash[:16]}/goodflows').read_bytes() == probe
        assert (runners / 'current').read_text().strip() == native
        cache.mkdir(mode=0o700, parents=True)
        shutil.copyfile(alternate, cache / 'goodflows')
        digest = hashlib.sha256(alternate.read_bytes()).hexdigest()
        (cache / 'goodflows.sha256').write_text(digest + '\n')
        for extra in [dict(GOODFLOWS_SPRITE_RUNNER=str(blood)), dict(FAKE_SPRITE_FAIL_OPS='true')]:
            failed = run('run', 'ci', '--sprite', identity, FAKE_SPRITE_BROKEN_RUNNER=native, code=3, **extra)
            assert not any(e['type'] == 'sprite_runner_fallback' for e in failed)
        requests.clear()
        config.write_text(cached.replace(' && echo "$FORWARD"', ''))
        fallback = run(*build, '--require-reporting', '--ticket=GF-50', FAKE_SPRITE_BROKEN_RUNNER=native, **creds)
        event = next(e for e in fallback if e['type'] == 'sprite_runner_fallback')
        assert event['cached'] and event['release_runner'] == version + '-' + digest[:16] and fallback[-1]['success']
        assert fallback[-1]['delivery'] == 'acknowledged'
        assert all(b['links'] == {'tickets': ['GF-50']} for _, p, _, b in requests if p == 'workflow-runs')
        assert any(e['type'] == 'cache_restored' and e.get('tier') == 'remote' for e in fallback)
        assert [(p, b['workflow']) for _, p, _, b in requests if p in ('workflow-runs', 'test-reports')] == [
            ('test-reports', 'suite'), ('workflow-runs', 'suite'), ('workflow-runs', 'build')], requests
        recovered = Path(next(e['bundle'] for e in fallback if e['type'] == 'sprite_collected'))
        rid = fallback[-1]['run_id']
        shutil.rmtree(project / '.goodflows/reports' / rid)
        assert run('reports', 'upload', recovered / 'results/reports' / rid, **creds)[-1]['status'] == 'acknowledged'
        assert requests[-1][3]['run_id'] == rid
        api.ready = False
        requests.clear()
        cold = run(*build, GOODFLOWS_SPRITE_RUNNER=str(alternate), **creds)
        assert any(p == 'caches/uploads/first/commit' and auth == 'Bearer ' + grant for _, p, auth, _ in requests), (
            [p for _, p, *_ in requests], [e for e in cold if e['type'].startswith('cache_')])
        config.write_text(text.replace(' && echo "$FORWARD"', ''))
        resumed = run('run', 'ci', '--sprite', identity, GOODFLOWS_SPRITE_RUNNER=str(alternate))
        assert resumed[-1]['success'] and any(e.get('phase') == 'resume' for e in resumed)
        run('sprite', 'destroy', identity, code=1)
        run('sprite', 'destroy', identity, '--yes', code=1, FAKE_SPRITE_LIST_NO_ID='1')
        assert run(*status)[0]['state'] == 'idle'
        run('sprite', 'destroy', identity, '--yes', FAKE_SPRITE_DESTROY='lose-ack')
        assert run(*status)[0]['state'] == 'absent'
    finally:
        api.shutdown()
        server.shutdown()
        for pidfile in root.glob('s/*/.service-goodflows-supervisor.pid'):
            pid = int(pidfile.read_text())
            cmd = Path(f'/proc/{pid}/cmdline')
            if cmd.exists() and cmd.read_bytes().startswith(os.fsencode(root) + b'/'):
                os.killpg(pid, signal.SIGKILL)

print('Sprite execution, recovery, cancellation, ownership and destruction passed')

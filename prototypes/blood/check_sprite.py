"""Exercise the native Sprite service and both CLIs through the local Sprite fixture."""

from http.server import BaseHTTPRequestHandler
import json
import os
from pathlib import Path
import shutil
import signal
import socketserver
import subprocess
import sys
from tempfile import TemporaryDirectory
import threading
import time
import uuid


here = Path(__file__).resolve().parent
blood = here / 'goodflows'
rust = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else here.parents[1] / 'target/debug/goodflows'
fixture = here.parents[1] / 'tests/fixtures/fake-sprite'
identity = 'T-42; echo not-a-command'
holds = []


class Tasks(BaseHTTPRequestHandler):
    unavailable = False

    def do_PUT(self):
        self.rfile.read(int(self.headers.get('Content-Length', 0)))
        holds.append((self.command, self.path))
        self.send_response_only(503 if self.unavailable else 200 if self.command == 'PUT' else 204)
        self.end_headers()

    do_DELETE = do_PUT


with TemporaryDirectory() as tmp, socketserver.UnixStreamServer(tmp + '/api.sock', Tasks) as server:
    root = Path(tmp)
    project = root / 'repo'
    project.mkdir()
    shutil.copytree(fixture, root / 'bin')
    env = dict(PATH=f'{root}/bin:/usr/bin:/bin', HOME=tmp, SPRITE_ORG='testorg', FAKE_SPRITE_ROOT=tmp,
               SPRITE_TOKEN='dummy-controller-only', FORWARD='private-demo-value')
    subprocess.run(['git', 'init', '-q'], cwd=project, env=env, check=True)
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
command = 'exit 17'
'''
    config.write_text(text)
    (project / 'shipped').write_text('dirty source')
    (project / 'private').write_text(env['FORWARD'])
    (project / '.env').write_text('excluded')
    (project / 'goodflows.local.toml').write_text('not valid TOML')
    threading.Thread(target=server.serve_forever, daemon=True).start()

    def run(*args, code=0, binary=blood, **extra):
        result = subprocess.run([binary, *args, '--json'], cwd=project, env=env | extra, timeout=35,
                                capture_output=True, text=True, stdin=subprocess.DEVNULL)
        assert env['FORWARD'] not in result.stdout + result.stderr and env['SPRITE_TOKEN'] not in result.stdout + result.stderr
        assert result.returncode == code, (args, result.returncode, result.stdout[-1500:], result.stderr)
        return [json.loads(line) for line in result.stdout.splitlines()]

    try:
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
        config.write_text(text + "[reporting]\nproject = 'demo'\nhistory = true\n")
        events = run('run', 'ci', '--sprite', identity, '--log-dir', 'out')
        config.write_text(text)
        assert events[-1]['type'] == 'summary' and events[-1]['success']
        uid = events[-1]['run_id']
        assert ('PUT', f'/v1/tasks/gf-{uid}') in holds
        bundle = Path(next(e['bundle'] for e in events if e['type'] == 'sprite_collected'))
        assert (bundle / 'record.json').exists() and (bundle / 'results/logs').exists()
        manifest = json.loads((bundle / 'results/reports' / uid / 'manifest.json').read_text())
        assert manifest['project'] == 'demo' and manifest['items'][0]['status'] == 'pending'
        assert env['FORWARD'] not in (root / 'argv.log').read_text()
        for file in bundle.rglob('*'):
            if file.is_file():
                assert env['FORWARD'].encode() not in file.read_bytes(), file
        current = run(*status)[0]
        assert current['owner'] == run(*status, binary=rust)[0]['owner']
        assert Path(current['supervisor']['runner']).read_bytes() == blood.read_bytes()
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
        failed = run('run', 'broken', '--sprite', identity, code=1)
        assert failed[-1]['type'] == 'summary' and not failed[-1]['success']
        assert any(e['type'] == 'sprite_collected' and e['complete'] for e in failed)
        for by_signal in (False, True):
            child = subprocess.Popen([blood, 'run', 'slow', '--sprite', identity, '--json'], cwd=project,
                                     env=env, stdout=subprocess.PIPE, text=True)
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
                run('sprite', 'destroy', identity, '--yes', code=1)
                assert run(*status)[0]['active_run_id'] == active
                assert not run('sprite', 'collect', identity, '--run', active)[0]['complete']
                assert run('sprite', 'cancel', identity, '--run', active, binary=rust)[-1]['acknowledged']
                deadline = time.monotonic() + 10
                while run(*status)[0]['busy']:
                    assert time.monotonic() < deadline
                    time.sleep(.1)
                assert run('sprite', 'collect', identity, '--run', active)[0]['phase'] == 'cancelled'
                assert ('DELETE', task) in holds
                child.stdout.close()
                continue
            output, _ = child.communicate(timeout=10)
            rows = [json.loads(line) for line in output.splitlines()]
            assert any(e['type'] == 'sprite_collected' and e['phase'] == 'cancelled' for e in rows), rows
            assert child.returncode == 143 and any(e['type'] == 'sprite_cancel' and e['acknowledged'] for e in rows)
        # A version-matched Rust agent can resume an idle Blood-owned Sprite.
        config.write_text(text.replace(' && echo "$FORWARD"', ''))
        resumed = run('run', 'ci', '--sprite', identity, GOODFLOWS_SPRITE_RUNNER=str(rust))
        assert resumed[-1]['success'] and any(e.get('phase') == 'resume' for e in resumed)
        run('sprite', 'destroy', identity, code=1)
        run('sprite', 'destroy', identity, '--yes', code=1, FAKE_SPRITE_LIST_NO_ID='1')
        assert run(*status)[0]['state'] == 'idle'
        run('sprite', 'destroy', identity, '--yes', FAKE_SPRITE_DESTROY='lose-ack')
        assert run(*status)[0]['state'] == 'absent'
    finally:
        server.shutdown()
        for pidfile in root.glob('s/*/.service-goodflows-supervisor.pid'):
            pid = int(pidfile.read_text())
            if Path(f'/proc/{pid}/exe').resolve().is_relative_to(root):
                os.killpg(pid, signal.SIGKILL)

print('Sprite execution, recovery, cancellation, ownership and destruction passed')

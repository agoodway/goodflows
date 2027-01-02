"""Run a packaged Linux release on a local Sprite fixture.

Usage: check_sprite.py --release-dir DIR

tests/sprite.rs covers Sprite behavior with a private test build. This check
covers what that build cannot: the real archive and its executable.
"""

from http.server import BaseHTTPRequestHandler, HTTPServer
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import socketserver
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
import threading

if len(sys.argv) != 3 or sys.argv[1] != '--release-dir':
    sys.exit('usage: check_sprite.py --release-dir DIR')
release_dir = Path(sys.argv[2]).resolve()
here = Path(__file__).resolve().parent
fixture = here.parent / 'tests/fixtures/fake-sprite'
identity = 'T-42; echo not-a-command'
requests = []


class Releases(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        requests.append((self.path, self.headers.get('Authorization')))
        status, data = self.server.files.get(self.path, (404, b''))
        self.send_response(status)
        self.end_headers()
        self.wfile.write(data)


class Tasks(BaseHTTPRequestHandler):
    def do_PUT(self):
        self.rfile.read(int(self.headers.get('Content-Length', 0)))
        self.send_response_only(200 if self.command == 'PUT' else 204)
        self.end_headers()

    do_DELETE = do_PUT


with TemporaryDirectory() as tmp, socketserver.UnixStreamServer(tmp + '/api.sock', Tasks) as tasks, \
        HTTPServer(('127.0.0.1', 0), Releases) as releases:
    for server in (tasks, releases):
        threading.Thread(target=server.serve_forever, daemon=True).start()
    root = Path(tmp)
    project = root / 'repo'
    project.mkdir()
    shutil.copytree(fixture, root / 'bin')
    env = dict(PATH=f'{root}/bin:/usr/bin:/bin', HOME=tmp, SPRITE_ORG='testorg', FAKE_SPRITE_ROOT=tmp)
    subprocess.run(['git', 'init', '-q', '-b', 'fixture'], cwd=project, env=env, check=True)
    (project / 'goodflows.toml').write_text('''[settings]
sprite_prefix = 'blood'
[sprite]
setup = 'true'
resume = 'true'
[[workflows.ci.jobs]]
name = 'test'
command = 'test -f shipped'
''')
    (project / 'shipped').write_text('dirty source')

    def run(binary, *args, code=0, **extra):
        result = subprocess.run([binary, *args, '--json'], cwd=project, env=env | extra, timeout=35,
                                capture_output=True, text=True, stdin=subprocess.DEVNULL)
        assert result.returncode == code, (args, result.returncode, result.stdout[-1500:], result.stderr)
        return [json.loads(line) for line in result.stdout.splitlines()]

    def installed():
        return Path(run(controller, 'sprite', 'status', identity)[0]['supervisor']['runner']).read_bytes()

    try:
        # Only the test build can be pointed at a local release server. It
        # plays a controller whose own executable cannot run on the Sprite.
        subprocess.run([here / 'sprite-test/build.sh', root / 'controller'], check=True)
        controller = root / 'controller/goodflows'
        hello = json.loads(subprocess.check_output([controller, '__sprite-agent', 'hello']))
        version, arch = hello['version'], hello['arch']
        archive = release_dir / f'goodflows-blood-v{version}-{arch}-unknown-linux-gnu.tar.gz'
        asset = f'/v{version}/{archive.name}'
        broken = version + '-' + hashlib.sha256(controller.read_bytes()).hexdigest()[:16]
        ci = ('run', 'ci', '--sprite', identity)
        flags = dict(GOODFLOWS_TEST_RELEASE_URL=f'http://127.0.0.1:{releases.server_port}',
                     FAKE_SPRITE_BROKEN_RUNNER=broken)
        releases.files = {asset: (503, b'')}
        run(controller, *ci, code=1, **flags)
        assert [path for path, _ in requests] == [asset]
        releases.files = {asset: (200, archive.read_bytes()), asset + '.sha256': (200, b'0' * 64)}
        rejected = run(controller, *ci, code=1, **flags)
        assert 'checksum' in rejected[-1]['message']
        assert [path for path, _ in requests] == [asset, asset, asset + '.sha256']
        releases.files[asset + '.sha256'] = (200, Path(str(archive) + '.sha256').read_bytes())
        with tarfile.open(archive) as package:
            expected = package.extractfile('goodflows').read()
        assert b'GOODFLOWS_TEST_' not in expected
        for cached in (False, True):
            events = run(controller, *ci, **flags)
            event = next(e for e in events if e['type'] == 'sprite_runner_fallback')
            assert event['cached'] == cached and events[-1]['success']
            assert installed() == expected
            assert len(requests) == 5 and all(auth is None for _, auth in requests)
        assert not (project / f'.goodflows/sprites/runners/v{version}-{arch}').exists()

        # The packaged executable is also the controller, and ships itself.
        packaged = root / 'packaged'
        packaged.write_bytes(expected)
        packaged.chmod(0o755)
        events = run(packaged, *ci)
        assert events[-1]['success'] and not any(e['type'] == 'sprite_runner_fallback' for e in events)
        assert installed() == expected and len(requests) == 5
        run(packaged, 'sprite', 'destroy', identity, '--yes')
        assert run(packaged, 'sprite', 'status', identity)[0]['state'] == 'absent'
    finally:
        releases.shutdown()
        tasks.shutdown()
        for pidfile in root.glob('s/*/.service-goodflows-supervisor.pid'):
            pid = int(pidfile.read_text())
            cmd = Path(f'/proc/{pid}/cmdline')
            if cmd.exists() and cmd.read_bytes().startswith(os.fsencode(root) + b'/'):
                os.killpg(pid, signal.SIGKILL)

print('Blood release verification, installation, cache reuse and execution passed')

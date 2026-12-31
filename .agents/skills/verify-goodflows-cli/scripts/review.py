#!/usr/bin/env python3
"""Run one review command with an empty HOME and optional loopback faults."""

import argparse
import json
import os
import re
import secrets
import shlex
import subprocess
import tempfile
import time
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


MODES = ('offline', 'ci', 'record', 'pass', 'conflict', 'drop', 'retry-edit',
         'lost', 'long', 'exhaust', 'redact', 'missing', 'forbid', 'ambiguous', 'wrong')
UUID = r'[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}'


class ReviewHandler(BaseHTTPRequestHandler):
    timeout = 10

    def log_message(self, *args):
        pass  # Never log raw request lines, headers or parsing errors.

    def forward(self, body):
        conn = HTTPConnection('127.0.0.1', self.server.port, timeout=30)
        try:
            headers = {h: self.headers[h] for h in ('Content-Type', 'Accept')
                       if h in self.headers}
            headers['Authorization'] = 'Bearer ' + self.server.key
            conn.request(self.command, self.path, body, headers)
            response = conn.getresponse()
            return response.status, response.read(), response.getheader('Retry-After')
        finally:
            conn.close()

    def respond(self, status, data, retry=None, drop=False):
        suffix = ' dropped' if drop else ''
        elapsed = time.monotonic() - self.server.start
        print(f'{self.arrival:.6f} {self.command} {self.route} {status}{suffix} at={elapsed:.6f}',
              file=self.server.trace, flush=True)
        if drop:
            self.close_connection = True
            return
        if not isinstance(data, bytes):
            data = json.dumps(data).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(data)))
        if retry is not None:
            self.send_header('Retry-After', retry)
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        s = self.server
        self.arrival = time.monotonic() - s.start
        path = self.path.partition('?')[0]
        match = s.routes.fullmatch(path)
        self.route = path if match else '[other]'
        post = self.command == 'POST'
        length = int(self.headers.get('Content-Length', 0))
        if not 0 <= length <= 2097152 or 'Transfer-Encoding' in self.headers:
            return self.respond(413, {})
        body = self.rfile.read(length) if post else None
        if s.mode == 'record' or not match or self.headers.get('Authorization') != s.auth:
            return self.respond(403, {})
        collection = path.endswith('/code-reviews')
        member = match['id'] is not None
        error = {'errors': {'detail': 'PRIVATE_MARKER'}}
        if post:
            if not collection:
                return self.respond(403, error)
            s.posts += 1
            if s.mode == 'exhaust':
                review_id = json.loads(body)['review_id']
                if s.posts == 1:
                    s.first_id = review_id
                print(f'same_id={review_id == s.first_id}', file=s.trace)
            if s.mode == 'conflict':
                error['errors'].update(error='review_id_conflict', extra='PRIVATE_MARKER')
                return self.respond(409, error)
            if s.mode == 'forbid':
                return self.respond(403, error)
            if s.mode == 'wrong':
                return self.respond(201, s.other)
            if s.mode == 'long':
                return self.respond(429, error, '11')
            if s.mode in ('lost', 'ambiguous'):
                return self.respond('lost', None, drop=True)
            if s.mode == 'exhaust':
                return self.respond(503, error, '1')
            if s.mode == 'retry-edit' and s.posts == 1:
                time.sleep(0.25)  # Measure the requested wait from the reply, not request arrival.
                self.respond(503, error, '1')
                edited = json.loads(s.file.read_bytes())
                edited['report'] = 'EDITED_DURING_WAIT'
                s.file.write_text(json.dumps(edited))
                print(f'edited at={time.monotonic() - s.start:.6f}', file=s.trace, flush=True)
                return
        elif collection or member:
            if s.mode in ('ambiguous', 'missing') or (s.mode == 'exhaust' and member):
                return self.respond(404, error)
            if s.mode == 'exhaust':
                return self.respond(200, {'data': []})
        status, data, retry = self.forward(body)
        if s.mode == 'redact' and member and status == 200:
            data = json.loads(data)
            data['data'].update(reviewer=None, posted_by=None, findings=None, report=None)
        self.respond(status, data, retry, drop=s.mode == 'drop' and post and status in (200, 201))

    do_POST = do_GET


class ReviewServer(HTTPServer):
    def handle_error(self, request, client_address):
        raise SystemExit('Review proxy failed; check fixtures and run doctor.')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary')
    parser.add_argument('run', type=Path)
    parser.add_argument('name')
    parser.add_argument('mode', choices=MODES)
    parser.add_argument('args', nargs=argparse.REMAINDER)
    a = parser.parse_args()
    if not re.fullmatch(r'[a-zA-Z0-9_-]+', a.name) or not a.args:
        parser.error('give a capture name and CLI arguments')
    scratch = Path(os.environ['GF_SCRATCH'])
    cwd = scratch / 'checkout'
    if not cwd.is_dir() or str(cwd) != os.environ['GF_CHECKOUT']:
        parser.error('launch a fresh scratch checkout')
    offline = a.mode in ('offline', 'ci')
    if offline:
        cwd = scratch / 'offline'
        cwd.mkdir(exist_ok=True)
        if a.args[:1] not in (['validate'], ['schema']) and a.args[:2] not in (['config', 'show'], ['cr', 'validate']):
            parser.error('offline commands: validate, schema, config show, cr validate')
    elif a.args[:2] != ['cr', 'code-reviews'] or a.args[2:3] not in (['upload'], ['list'], ['show']):
        parser.error('expected cr code-reviews upload|list|show')
    out = a.run / 'cli' / a.name
    out.parent.mkdir(exist_ok=True)
    out.with_suffix('.cmd').write_text(f'{a.mode}: goodflows {shlex.join(a.args)}\n')
    with tempfile.TemporaryDirectory(dir=scratch) as home, \
            out.with_suffix('.stdout').open('wb') as stdout, out.with_suffix('.stderr').open('wb') as stderr:
        env = dict(HOME=home, PATH='/usr/local/bin:/usr/bin:/bin', NO_COLOR='1')
        if a.mode == 'ci':
            env['CI'] = 'true'
        if offline:
            code = subprocess.run([a.binary, *a.args], cwd=cwd, env=env, stdout=stdout, stderr=stderr).returncode
            out.with_suffix('.exit').write_text(f'{code}\n')
            print(f'exit {code}  ({out}.stdout, {out}.stderr)')
            return
        with ReviewServer(('127.0.0.1', 0), ReviewHandler) as server, out.with_suffix('.http').open('w') as trace:
            url = re.fullmatch(r'http://(?:127\.0\.0\.1|localhost):(44[0-9]{2})', os.environ['GF_URL'])
            project = os.environ['GF_PROJECT']
            key = os.environ['GOODFLOWS_API_KEY']
            if not url or not re.fullmatch(r'verify-cli-[a-z0-9-]+', project) or not key.startswith('sk_'):
                parser.error('expected this launch’s disposable Web instance and key')
            server.port = int(url[1])
            # Only the proxy sees the disposable key, even if the CLI logs its environment.
            server.key = key
            token = 'sk_' + secrets.token_hex(24)
            server.auth = 'Bearer ' + token
            server.routes = re.compile(fr'/api/v1/projects/{project}/change-requests'
                                       fr'(?:/[0-9]+(?:/code-reviews(?:/(?P<id>{UUID}))?)?)?')
            env.update(GOODFLOWS_URL=f'http://127.0.0.1:{server.server_port}', GOODFLOWS_API_KEY=token)
            if a.mode == 'wrong':
                server.other = (a.run / 'api' / 'other-review.json').read_bytes()
            if a.mode == 'retry-edit':
                if len(a.args) < 4 or a.args[2] != 'upload' or not re.fullmatch(r'\.goodflows/[\w-]+\.json', a.args[3]):
                    parser.error('retry-edit requires upload .goodflows/<name>.json')
                server.file = cwd / a.args[3]
                if not server.file.is_file() or server.file.resolve() != server.file:
                    parser.error('use a regular scratch review, not a symlink')
            server.mode, server.posts, server.trace = a.mode, 0, trace
            server.timeout = 0.05
            server.start = time.monotonic()
            print(f'mode={a.mode}', file=trace)
            with subprocess.Popen([a.binary, *a.args], cwd=cwd, env=env, stdout=stdout, stderr=stderr) as proc:
                try:
                    while proc.poll() is None:
                        server.handle_request()
                finally:
                    if proc.poll() is None:
                        proc.kill()
        out.with_suffix('.exit').write_text(f'{proc.returncode}\n')
        print(f'exit {proc.returncode}  ({out}.stdout, {out}.stderr, {out}.http)')


if __name__ == '__main__':
    main()

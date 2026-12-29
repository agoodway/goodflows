"""Test CR actions using only a disposable Git checkout and a loopback receiver."""

from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread


here = Path(__file__).resolve().parent
binary = here / 'goodflows'
backup = here.parents[1] / '.amp/in/orb-backup'
api = '/api/v1/projects/demo'
cr = api + '/change-requests/7'
hooks = api + '/webhooks'
token = 'synthetic-action-token'
url = 'https://hooks.invalid/secret-route?abc=123'
requests = []
responses = []


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', 0)))
        requests.append((self.command, self.path, json.loads(raw) if raw else None,
                         self.headers.get('Authorization')))
        status, body = responses.pop(0) if responses else (500, {})
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        if status != 204:
            self.wfile.write(json.dumps(body).encode())

    do_GET = do_POST = do_PUT = do_DELETE = receive


def exchange(method, path, data, body=None, status=200):
    return method, path, body, status, {'data': data}


def event(kind, **fields):
    return dict(schema_version=1, type=kind, **fields)


backup.mkdir(parents=True, exist_ok=True)
with TemporaryDirectory(dir=backup, prefix='actions-') as tmp, HTTPServer(('127.0.0.1', 0), Handler) as server:
    root = Path(tmp)
    env = dict(PATH='/usr/bin:/bin', HOME=tmp, AUTH=token, PROJECT='demo',
               ENDPOINT=f'http://127.0.0.1:{server.server_port}', GIT_CONFIG_NOSYSTEM='1',
               GIT_CONFIG_GLOBAL='/dev/null', GIT_ALLOW_PROTOCOL='file')
    (root / 'goodflows.toml').write_text('''
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')
    Thread(target=server.serve_forever, daemon=True).start()

    def git(*args):
        return subprocess.check_output(['git', *args], cwd=root, env=env, text=True).strip()

    def cli(command, *plan, stdin=b'', ok=True, human=False):
        requests.clear()
        responses.extend((status, data) for _, _, _, status, data in plan)
        result = subprocess.run([binary, 'cr', *command.split(), *([] if human else ['--json'])],
                                cwd=root, env=env, input=stdin, timeout=10, capture_output=True)
        output = (result.stdout + result.stderr).decode()
        assert token not in output and 'secret-route' not in output and '\x1b' not in output, command
        assert not responses and requests == [(m, p, b, f'Bearer {token}') for m, p, b, _, _ in plan], (command, requests, output)
        assert (result.returncode == 0) == ok, (command, output)
        if human:
            return result.stdout.decode().rstrip()
        return json.loads(result.stdout)

    git('init', '-b', 'topic')
    git('-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', 'commit', '--allow-empty', '-m', 'base')
    head = git('rev-parse', 'HEAD')
    row = dict(number=7, state='open', title='Test', source_branch='topic', target_branch='main', head=head)
    lookup = [exchange('GET', api + f'/change-requests?state={state}&source_branch=topic&limit=200', entries)
              for state, entries in [('draft', []), ('open', [row])]]
    parent = dict(row, parent=6)
    assert cli('parent 6', *lookup, exchange('PUT', cr + '/parent', parent, {'number': 6})) == event(
        'change_request', action='parent', change_request=dict(parent, url=None))
    assert '#7 open' in cli('parent --clear -n 7', exchange('DELETE', cr + '/parent', row), human=True)
    defect = dict(commit=head, ticket='X-7', severity='high')
    assert cli('defect --commit HEAD --ticket X-7 --severity high',
               exchange('POST', api + '/defects', defect, defect, 201)) == event('defect', defect=defect)
    assert cli('defect --number=7', exchange('POST', api + '/defects', {'id': 'd1'}, {'change_request': 7}), human=True) == 'id: d1'

    types = ['answer_recorded', 'verdict_changed']
    hook = dict(id='h1', change_request=7, types=types, state='disabled', disabled_reason='HTTP 410',
                url_host='hooks.invalid', last_delivery=dict(event_id=12, at='now', status=410, error='failed'))
    wire = dict(hook, url=url, last_delivery=dict(hook['last_delivery'], url=url))
    add = exchange('POST', hooks, wire, dict(url=url, change_request=7, types=types), 201)
    assert cli('webhooks add -n 7 --type answer_recorded --type=verdict_changed', add,
               stdin=f'\n {url} \n\n'.encode()) == event('webhook', action='add', webhook=hook)
    exact = url.ljust(65535, 'a')
    all_hooks = exchange('POST', hooks, dict(wire, change_request=None, types=[]),
                         dict(url=exact, change_request=None, types=[]), 201)
    assert 'all change requests  all types' in cli('webhooks add --all', all_hooks, stdin=(exact + '\n').encode(), human=True)
    rejected = exchange('POST', hooks, dict(error=url), dict(url=url, change_request=None, types=[]), 422)
    cli('webhooks add --all', rejected, stdin=url.encode(), ok=False)
    echo = dict(wire, disabled_reason=f'refused {url}')
    assert cli('webhooks list --all', exchange('GET', hooks, [echo])) == event(
        'webhooks', webhooks=[dict(hook, disabled_reason='refused <webhook URL>')])
    assert cli('webhooks list -n 7', exchange('GET', hooks + '?change_request=7', [wire]), human=True) == (
        'h1  #7  answer_recorded,verdict_changed  hooks.invalid  disabled (HTTP 410)\n'
        '  last delivery: event 12 at now, status 410, failed')
    assert cli('webhooks delete a/b?c', exchange('DELETE', hooks + '/a%2Fb%3Fc', None, status=204)) == event(
        'webhook', action='delete', webhook={'id': 'a/b?c'})
    for bad in [b'', b' \n', b'one\ntwo', b'\xff', b'x' * 65537]:
        cli('webhooks add', stdin=bad, ok=False)
    cli('webhooks list --all', exchange('GET', hooks, wire), ok=False)

    spec = ('GET', '/api/v1/openapi', None, 200, {'paths': {'/{number}/review/reapply': {'post': {}}}})
    answer = dict(answer='approve', head=head, reapplied_from=dict(head='a' * 40, answered_by={'user_id': 8}, answered_at='then'))

    def post(*ids):
        return exchange('POST', cr + '/review/reapply', [answer] * len(ids), dict(item_ids=list(ids), head=head), 201)

    assert cli('reapply -n 7 a:1 b:2', spec, exchange('GET', cr, row), post('a:1', 'b:2')) == event(
        'review_reapply', number=7, head=head, answers=[dict(item_id=i, answer=answer) for i in ['a:1', 'b:2']], skipped=[])
    assert cli(f'reapply -n 7 a:1 --head {head}', spec, post('a:1'), human=True) == (
        f'Re-applied 1 answer at head `{head[:12]}`:\n- `a:1`: approve; re-applied from head `aaaaaaaaaaaa`, first answered by user 8 at then')

    def item(name, paths=False, content=False):
        return dict(id=name, earlier_answer=dict(reapplicable=True, changed_since={'item_paths_changed': paths}, content_changed=content))

    def packet(items, sha=head):
        return exchange('GET', cr + '/review', dict(head=sha, items=items))

    untouched = 'reapply -n 7 --untouched'
    changes = [item('p', True), item('c', False, True), item('x', 'false'), item('y', False, None),
               dict(id='r', earlier_answer={'reapplicable': True}), dict(id='ignored')]
    reasons = ['item_paths_changed', 'content_changed', 'item_paths_unknown', 'content_unknown', 'history_rewritten']
    skipped = [dict(item_id=i['id'], reason=r) for i, r in zip(changes, reasons)]
    assert cli(untouched, packet(changes + [item('yes')]), spec, post('yes')) == event(
        'review_reapply', number=7, head=head, answers=[dict(item_id='yes', answer=answer)], skipped=skipped)
    assert cli(untouched, packet(changes, None)) == event('review_reapply', number=7, head=None, answers=[], skipped=skipped)
    cli(untouched + ' --head stale', packet([item('yes')]), ok=False)
    cli(untouched, packet([item('yes')], None), ok=False)
    cli(untouched, packet([item(str(i)) for i in range(201)]), ok=False)
    cli('reapply -n 7 a', ('GET', '/api/v1/openapi', None, 200, {'paths': {}}), ok=False)
    cli('reapply -n 7 a', spec, exchange('GET', cr, dict(row, number=8)), ok=False)
    cli(f'reapply -n 7 a --head {head}', spec, exchange('POST', cr + '/review/reapply',
        [dict(answer, item_id='b')], dict(item_ids=['a'], head=head)), ok=False)
    for command in ['parent', 'parent 0', 'parent 5 --clear', 'defect', 'defect --commit HEAD -n 7',
                    'defect -n 7 --severity urgent', 'webhooks list -n 7 --all', 'webhooks add --all -n 7',
                    'webhooks delete ..', 'webhooks list --type nope', 'reapply', 'reapply x x', 'reapply --untouched x',
                    'reapply x -n 0', 'reapply x -n 7 --number 8', 'reapply ' + ' '.join(map(str, range(201)))]:
        cli(command, ok=False)
    server.shutdown()
print('Blood CR actions passed')

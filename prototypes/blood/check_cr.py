"""Exercise Blood change requests against loopback, never a configured server."""

from collections import deque
from copy import deepcopy
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import parse_qs, urlsplit
from uuid import uuid4


here = Path(__file__).resolve().parent
binary = here / 'goodflows'
backup = here.parents[1] / '.amp/in/orb-backup'
token = 'synthetic-cr-token'
stamp = '2026-11-01T00:00:00Z'
item_id = 'one_way_door:3f2a'
task_id, lease_id = str(uuid4()), str(uuid4())
digest = 'ab' * 32
api = '/api/v1/projects/demo'
base = f'{api}/change-requests'
cr_path = f'{base}/7'
lease_path = f'{api}/merge-leases/{lease_id}'
requests = []


class Receiver(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def receive(self):
        raw = self.rfile.read(int(self.headers.get('Content-Length', '0')))
        url = urlsplit(self.path)
        request = (self.command, url.path, parse_qs(url.query, keep_blank_values=True), raw)
        requests.append(request)
        if self.server.expected:
            method, path, query, body, status, response = self.server.expected.popleft()
            try:
                assert request[:3] == (method, path, query), request[:3]
                assert self.headers.get('Authorization') == f'Bearer {token}'
                assert self.headers.get('Accept') == 'application/json'
                if body is None:
                    assert raw == b'', raw
                elif isinstance(body, str):
                    assert self.headers.get_content_type() == 'text/markdown'
                    assert raw == body.encode()
                else:
                    assert self.headers.get_content_type() == 'application/json'
                    assert json.loads(raw) == body, raw
            except (AssertionError, ValueError) as error:
                self.server.errors.append(str(error) or 'request header/body mismatch')
        else:
            self.server.errors.append(f'unexpected request: {request!r}')
            status, response = 500, dict(errors=dict(detail='unexpected request'))
        encoded = b'' if response is None else json.dumps(response).encode()
        self.send_response(status)
        if status == 302:
            self.send_header('Location', '/unexpected')
        if encoded:
            self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    do_GET = receive
    do_POST = receive
    do_DELETE = receive
    do_PUT = receive
    do_PATCH = receive


def exchange(method, path, response=None, *, body=None, query=None, status=200):
    return method, path, query or {}, body, status, response


def event(kind, **fields):
    return dict(schema_version=1, type=kind, **fields)


backup.mkdir(parents=True, exist_ok=True)
with TemporaryDirectory(prefix='blood-cr-', dir=backup) as tmp, \
        HTTPServer(('127.0.0.1', 0), Receiver) as server:
    root = Path(tmp)
    repo = root / 'checkout'
    repo.mkdir()
    home = root / 'home'
    home.mkdir()
    env = dict(PATH='/usr/bin:/bin', HOME=str(home), PROJECT='demo', AUTH=token,
               ENDPOINT=f'http://127.0.0.1:{server.server_port}',
               GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL='/dev/null',
               GIT_TERMINAL_PROMPT='0', GIT_ALLOW_PROTOCOL='file')

    def git(*args):
        result = subprocess.run(['git', *args], cwd=repo, env=env,
                                capture_output=True, text=True, timeout=8)
        assert result.returncode == 0, (args, result.stderr)
        return result.stdout.strip()

    origin = root / 'origin.git'
    git('init', '--bare', str(origin))
    git('init', '--initial-branch=main')
    git('config', 'user.email', 'blood@example.invalid')
    git('config', 'user.name', 'Blood check')
    (repo / 'tracked.txt').write_text('base\n')
    git('add', 'tracked.txt')
    git('commit', '-m', 'base')
    base_sha = git('rev-parse', 'HEAD')
    git('remote', 'add', 'origin', str(origin))
    git('push', '-u', 'origin', 'main')
    branch = 'fix/a+b&c'
    git('checkout', '-b', branch)
    (repo / 'tracked.txt').write_text('head\n')
    git('commit', '-am', 'head')
    head = git('rev-parse', 'HEAD')
    git('push', '-u', 'origin', branch)
    (repo / 'goodflows.toml').write_text('''
[reporting]
project_env='PROJECT'
token_env='AUTH'
url_env='ENDPOINT'
[[jobs]]
name='test'
command='false'
''')
    server.expected, server.errors = deque(), []
    worker = Thread(target=server.serve_forever, daemon=True)
    worker.start()

    def cli(*args, plan=(), ok=True, human=False):
        assert not server.expected and not server.errors
        server.expected.extend(plan)
        before = len(requests)
        result = subprocess.run([binary, 'cr', *args, *([] if human else ['--json'])], cwd=repo, env=env,
                                capture_output=True, text=True, timeout=8)
        assert not server.errors, (args, server.errors)
        assert not server.expected, (args, 'requests not sent', list(server.expected),
                                     result.stdout, result.stderr)
        assert len(requests) - before == len(plan), (args, 'request retried')
        assert (result.returncode == 0) == ok, (args, result.returncode,
                                              result.stdout, result.stderr)
        assert not any(value in result.stdout + result.stderr
                       for value in (token, 'private-body', '\x1b')), args
        if human:
            return result.stdout
        output = json.loads(result.stdout)
        if output.get('timed_out'):
            assert result.returncode == 75
        return output

    verdict = dict(state='needs_review', head=head, policy_version=3,
                   reasons=[dict(rule='one_way_door', outcome='needs_review',
                                 subject=[], message='Review this decision')],
                   inputs={}, scenarios=dict(intent=None, diff=None),
                   coverage=dict(version=None, unmapped_areas=[], features=[]),
                   counted_runs=[], review=dict(items=1, cleared=0, requested_changes=0),
                   computed_at=stamp)
    cr = dict(id=str(uuid4()), number=7, url=None, title='X', state='draft',
              source_branch=branch, target_branch='main', change_id=None, links={},
              head=head, parent=None, dependencies=[], opened_by=dict(user_id=None),
              merge=None, inserted_at=stamp, updated_at=stamp, description=None,
              verdict=verdict, history=[])
    answer = dict(id=str(uuid4()), item_id=item_id, kind='one_way_door',
                  rule='one_way_door', head=head, answer='approve', option=None,
                  note=None, channel='cli', carried_from=None, reapplied_from=None,
                  answered_by=dict(user_id=None, key_id=str(uuid4())), inserted_at=stamp)
    task = dict(id=task_id, number=7, item_id=item_id, kind='one_way_door',
                answer='request_change', note='Check rollback', head=head, state='open',
                created_by=dict(user_id=None), created_at=stamp, done_by=None, done_at=None)
    packet = dict(number=7, head=head, base=dict(branch='main', merge_base=base_sha),
                  policy_version=3, verdict='needs_review', passed=[], pending=[], blocked=[],
                  items=[dict(id=item_id, kind='one_way_door', rule='one_way_door',
                              subject=[], message='Review this decision',
                              answers=['approve', 'request_change'], data={}, answer=None,
                              earlier_answer=None)])
    version = dict(source='intent', version=1, digest=digest, approved=False, accepted=False,
                   inserted_at=stamp, scenarios=[dict(id='I1', priority='must')],
                   content='synthetic scenario content', front_matter={}, sections={})
    sets = dict(intent=dict(current=version, versions=[dict(
        version=1, digest=digest, inserted_at=stamp, approved=False, accepted=False)]),
        diff=dict(current=None, versions=[]))
    decision = dict(decision='approve', digest=digest, note=None,
                    decided_by=dict(user_id=None), decided_at=stamp, channel='cli', change=None)
    lease = dict(id=lease_id, change_request=7, target_branch='main', head=head,
                 base=base_sha, state='active', release_reason=None, acquired_at=stamp,
                 expires_at='2026-11-01T00:10:00Z')

    try:
        plan = [exchange('GET', base, dict(data=[], next_cursor=None), query=dict(
                    state=[state], source_branch=[branch], limit=['200']))
                for state in ('draft', 'open')]
        plan.append(exchange('POST', base, dict(data=cr), status=201,
                             body=dict(title='X', source_branch=branch, target_branch='main')))
        opened = cli('open', '--title', 'X', '--target', 'main', plan=plan)
        for key, value in event('change_request', action='open', created=True,
                                change_request=cr).items():
            assert opened[key] == value, opened

        existing = exchange('GET', base, dict(data=[cr], next_cursor=None), query=plan[0][2])
        assert not cli('open', '--title', 'X', plan=[existing, plan[1]])['created']
        assert cli('list', '--state=draft', plan=[exchange(
            'GET', base, dict(data=[cr], next_cursor='more'), query=dict(state=['draft']))])['next_cursor'] == 'more'
        info = exchange('GET', cr_path, dict(data=cr))
        assert cli('status', plan=[existing, plan[1], info])['change_request']['number'] == 7

        claims = f'''---
format: change-claims/2
cr: 7
head: "{head}"
door: two_way
door_reason: "Revert the text edit."
reach: "Readers of tracked.txt"
safe_because:
  - fact: "Only the first line changed."
    location: "tracked.txt:1"
    proof: pointed
left_open: []
questions: []
decisions: []
---

# docs: change the first line
'''
        file = repo / 'cr.md'
        file.write_text(claims)
        validator = here.parents[1] / 'target/debug/goodflows'
        if validator.is_file():
            subprocess.run([validator, 'cr', 'validate', file], cwd=repo, env=env, check=True)
        changed = [dict(path='tracked.txt', status='modified', additions=1, deletions=1,
                        blob=git('rev-parse', 'HEAD:tracked.txt'))]
        facts = dict(format='git-facts/1', head=head, target=dict(branch='main', merge_base=base_sha),
                     commits=[dict(sha=head, parents=[base_sha], changed_files=changed)], diff=dict(files=changed))
        patch = subprocess.check_output(['git', 'diff', '--binary', base_sha, head], cwd=repo, env=env)
        facts['diff']['patch_id'] = subprocess.check_output(
            ['git', 'patch-id', '--verbatim'], input=patch, cwd=repo, env=env).decode().split()[0]
        assert cli('claims', 'cr.md', '-n', '7', plan=[info,
            exchange('POST', f'{cr_path}/git-facts', dict(data=cr), body=facts, status=201),
            exchange('POST', f'{cr_path}/claims', dict(data=cr), body=claims, status=201)])['action'] == 'claims'
        file.write_text(claims.replace(head, base_sha))
        stale = cli('claims', 'cr.md', '-n', '7', ok=False)
        assert f'head is {base_sha} but HEAD is {head}' in stale['message']

        assert cli('status', '-n', '7', plan=[exchange('GET', cr_path, dict(data=cr))]) == event(
            'change_request', action='status', change_request=cr)
        assert cli('verdict', '-n', '7', plan=[exchange(
            'GET', f'{cr_path}/verdict', dict(data=verdict))]) == event(
                'change_request_verdict', number=7, verdict=verdict, local_head=head)
        pending = exchange('GET', f'{cr_path}/verdict', dict(data=verdict))
        assert cli('wait', '-n', '7', '--until', 'mergeable', '--timeout', '0',
                   plan=[pending], ok=False)['timed_out']
        passed = exchange('GET', f'{cr_path}/verdict', dict(data=dict(verdict, state='mergeable', reasons=[])))
        assert not cli('wait', '-n', '7', '--until', 'mergeable,blocked', '--interval', '1',
                       plan=[pending, passed])['timed_out']
        assert item_id in cli('review', '-n', '7', human=True, plan=[exchange(
            'GET', f'{cr_path}/review', dict(data=packet))])
        assert cli('review', '-n', '7', plan=[exchange(
            'GET', f'{cr_path}/review', dict(data=packet))]) == event(
                'review_packet', number=7, packet=packet)
        assert cli('tasks', '-n', '7', plan=[exchange(
            'GET', f'{cr_path}/tasks', dict(data=[task]))]) == event(
                'change_request_tasks', number=7, tasks=[task])

        for action, state in [('ready', 'open'), ('draft', 'draft'),
                              ('close', 'closed'), ('reopen', 'draft')]:
            cr = deepcopy(cr)
            cr['state'] = state
            assert cli(action, '-n', '7', plan=[exchange(
                'POST', f'{cr_path}/{action}', dict(data=cr))]) == event(
                    'change_request', action=action, change_request=cr)

        answer_path = f'{cr_path}/review/items/{item_id}/answers'
        answer_args = ('answer', item_id, 'approve', '-n', '7', '--head', head)
        answer_body = dict(head=head, answer='approve')
        assert cli(*answer_args, plan=[exchange(
            'POST', answer_path, dict(data=answer), body=answer_body, status=201)]) == event(
                'review_answer', number=7, item_id=item_id, answer=answer)
        choice = dict(answer='choose', option='keep', head=head, note='Keep "a"\nand b')
        selected = cli('answer', 'question:9c1b', 'choose', '-n', '7', '--option', 'keep',
                       '--note', choice['note'], plan=[info, exchange(
                           'POST', f'{cr_path}/review/items/question:9c1b/answers',
                           dict(data=dict(answer, item_id='question:9c1b', **choice)), body=choice)])
        assert selected['answer']['option'] == 'keep'
        cli(*answer_args, ok=False, plan=[exchange(
            'POST', answer_path, dict(data=dict(answer, head=base_sha)), body=answer_body)])
        done = dict(task, state='done', done_by=dict(user_id=None), done_at=stamp)
        assert cli('tasks', 'done', task_id, '-n', '7', plan=[exchange(
            'POST', f'{cr_path}/tasks/{task_id}/done', dict(data=done))]) == event(
                'change_request_task', task=done)
        assert cli('scenarios', 'list', '-n', '7', plan=[exchange(
            'GET', f'{cr_path}/scenario-sets', dict(data=sets))]) == event(
                'scenario_sets', number=7, sources=['intent', 'diff'], sets=sets)
        for status in (201, 200):
            assert cli('scenarios', 'approve', '-n', '7', '--digest', digest, plan=[exchange(
                'POST', f'{cr_path}/scenario-sets/intent/approvals', dict(data=decision),
                body=dict(digest=digest), status=status)]) == event(
                    'scenario_decision', number=7, digest=digest, decision=decision,
                    repeated=status == 200)

        acquire_args = ('lease', 'acquire', '-n', '7', '--base', base_sha)
        acquire_body = dict(head=head, base=base_sha)
        cli('lease', 'acquire', '-n', '7', ok=False, plan=[info, exchange(
            'POST', f'{cr_path}/merge-lease', dict(data=dict(lease, base=head)), body=acquire_body)])
        assert cli(*acquire_args, plan=[exchange(
            'POST', f'{cr_path}/merge-lease', dict(data=lease), body=acquire_body,
            status=201)]) == event('merge_lease', action='acquire', lease=lease)
        assert cli('lease', 'heartbeat', lease_id, plan=[exchange(
            'POST', f'{lease_path}/heartbeat', dict(data=lease))]) == event(
                'merge_lease', action='heartbeat', lease=lease)
        assert cli('lease', 'release', lease_id, plan=[exchange(
            'DELETE', lease_path, status=204)]) == event(
                'merge_lease', action='release', lease=dict(id=lease_id, state='released'))

        merged = deepcopy(cr)
        merged.update(state='merged', merge=dict(
            merged_commit=head, target_branch='main', merged_at=stamp, head=head,
            verdict_state='mergeable', policy_version=3, reasons=[],
            merged_without_mergeable_verdict=False, merged_without_lease=False,
            head_count=1, fix_iterations=0, conflict_resolved=False, resolution=None))
        assert cli('merged', '-n', '7', '--commit', head, '--target', 'main', '--lease', lease_id,
                   plan=[exchange('POST', f'{cr_path}/merged', dict(data=merged), body=dict(
                       merged_commit=head, target_branch='main', lease_id=lease_id))]) == event(
                           'change_request', action='merged', change_request=merged)

        newer_head = 'cd' * 20
        cli(*answer_args, ok=False, plan=[exchange('POST', answer_path, dict(errors=dict(
            detail="head is not the change request's current head", head=newer_head)),
            body=answer_body, status=409)])
        cli(*acquire_args, ok=False, plan=[exchange('POST', f'{cr_path}/merge-lease',
            dict(errors=dict(error='stale_head', head=newer_head)),
            body=acquire_body, status=409)])

        invalid = [
            ('status', '-n', '0'), ('status', '-n', '-1'), ('status', '-n', 'seven'),
            ('status', '-n', '7', '--unknown'), ('ready', '-n'),
            ('answer', item_id, 'maybe', '-n', '7', '--head', head),
            ('answer', item_id, 'choose', '-n', '7', '--head', head),
            ('answer', item_id, 'approve', '-n', '7', '--head', head, '--option', 'x'),
            ('answer', '../bad', 'approve', '-n', '7', '--head', head),
            ('tasks', 'done', '../bad', '-n', '7'),
            ('scenarios', 'list', '-n', '7', '--digest', digest),
            ('scenarios', 'approve', '-n', '7', '--digest', 'ABC'),
            ('scenarios', 'approve', '-n', '7', '--digest', 'AB' * 32),
            ('lease', 'heartbeat', '../bad'), ('lease', 'release', '../bad'),
            ('lease', 'acquire', '-n', '7', '--base'), ('merged', '-n', '7'),
        ]
        for args in invalid:
            assert cli(*args, ok=False)['code'] == 'usage', args

        for status in (302, 401, 403, 404, 422, 500):
            cli('status', '-n', '7', ok=False, plan=[exchange(
                'GET', cr_path, dict(errors=dict(detail=f'private-body: Bearer {token}')), status=status)])
        denied = cli('status', '-n', '7', ok=False, plan=[exchange(
            'GET', cr_path, dict(errors=dict(detail='Unauthorized')), status=401)])
        assert 'Unauthorized' in denied['message']
        cli('status', '-n', '7', ok=False, plan=[exchange(
            'GET', cr_path, dict(data='private-body'))])
        assert git('rev-parse', 'HEAD') == head
        assert git('branch', '--show-current') == branch
    finally:
        server.shutdown()
        worker.join(timeout=2)

print('change requests, review, tasks, scenarios, leases and request validation passed')

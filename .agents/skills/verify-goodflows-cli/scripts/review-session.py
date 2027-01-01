#!/usr/bin/env python3
"""Exercise installed review helpers with synthetic provider replies. Never grade a prompt."""

import argparse
import concurrent.futures
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile


def check(ok, message):
    if not ok:
        raise SystemExit(message)


def emit(**event):
    line = json.dumps(event, sort_keys=True)
    check(SECRET not in line, 'unsafe evidence; inspect locally')
    print(line, flush=True)


SECRET = 'synthetic-credential-178'
ROOT = Path('.agents/skills')
REVIEW = ROOT / 'gf-review/SKILL.md'
BUILD = ROOT / 'gf-change-build/SKILL.md'
BRANCH = dict(base='main', build='add-login', trusted_local=True)


def model(provider, name, billing='included'):
    return dict(provider=provider, model=name, vendor=name[0], efforts=['high'], billing=billing)


NORMAL = [model('thread', 'A1'), model('codex', 'B'), model('thread', 'B')]


class Project:
    def __init__(self, root, home, binary):
        self.root = root
        self.binary = binary
        tools = home / 'tools'
        if not tools.exists():
            tools.mkdir()
            (tools / 'git').symlink_to(shutil.which('git'))
            (tools / 'goodflows').symlink_to(binary)
        self.env = dict(HOME=str(home), PATH=str(tools),
                        GIT_CONFIG_NOSYSTEM='1', LANG='C.UTF-8', TMPDIR=str(home))
        self.scope = {}
        self.routes = NORMAL

    def run(self, *args, data=None, error=None):
        p = subprocess.run(args, cwd=self.root, env=self.env, input=json.dumps(data),
                           text=True, capture_output=True, timeout=30)
        check(SECRET not in p.stdout + p.stderr, 'unsafe command output')
        if error:
            event = json.loads(p.stdout)
            check(p.returncode in (1, 2) and error in event['message'] and 'outcome' not in event,
                  f'expected incomplete: {error}')
            emit(diagnostic=event['message'], command=list(map(str, args)))
            return
        check(not p.returncode, f'{args}: {p.stderr or p.stdout}')
        return p.stdout.strip()

    def git(self, *args):
        return self.run('git', *args)

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def commit(self, label):
        self.git('add', '-A', '--', '.', ':(exclude).goodflows')
        self.git('commit', '-qm', label)
        emit(commit=self.git('rev-parse', 'HEAD'), label=label)

    def helper(self, action, data=None, error=None):
        domain = 'build' if action == 'inspect' else 'review'
        scope = self.scope if action in ('snapshot', 'finish') else {}
        request = dict(version=1, action=action, data=data or {}, scope=scope)
        result = self.run('goodflows', 'skills', 'run', domain, '--json', data=request, error=error)
        if result:
            return json.loads(result)

    def snapshot(self):
        snap = self.helper('snapshot')
        emit(snapshot=snap)
        return snap

    def route(self, snap, role, failed=(), authorized=False, error=None):
        return self.helper('route', dict(role=role, preferences=snap['preferences'],
                           capacity=3, implementer='A', vendor='A', coordinator='A',
                           routes=self.routes, failed=failed, authorized=authorized), error)

    def passes(self, snap, roles, failed, *, authorized=False, timeout=False, mismatch=False):
        # A virtual clock: attempt completion at +1, or +7 for the delayed thread.
        pending, active, accepted = list(roles), [], []
        now = self.clock
        while pending or active:
            while pending:
                role = pending[0]
                plan = self.route(snap, role, failed, authorized)
                if len(active) >= plan['parallel']:
                    break
                pending.pop(0)
                route = plan['route']
                pair = [route['provider'], route['model']]
                check(pair not in failed, 'retired route selected')
                late = timeout and role == 'fresh_eyes' and pair == ['thread', 'B']
                received = self.helper('snapshot')
                if mismatch and not failed and role == 'correctness':
                    # Reproduce a thread where the deleted file still exists.
                    self.git('restore', '--source=HEAD', '--staged', '--worktree', 'remove')
                    received = self.helper('snapshot')
                    self.git('rm', 'remove')
                emit(dispatch=role, at=now, plan=plan, active=len(active)+1,
                     paths=received['paths'], fingerprint=received['snapshot'])
                active.append((now + min(7 if late else 1, plan['timeout']), role, pair, received, late, plan))
            event = min(active, key=lambda a: a[0])
            active.remove(event)
            now, role, pair, received, late, plan = event
            if late or received['snapshot'] != snap['snapshot']:
                emit(rejected=role, at=now, pair=pair, reason='timeout' if late else 'mismatch',
                     reply='false-loss', late_at=now+2 if late else None)
                failed.append(pair)
                pending.append(role)
            else:
                emit(completed=role, at=now, pair=pair)
                self.history.append(f'{role}: {pair[0]} {pair[1]} ({plan["effort"]})')
                accepted.append(dict(role=role, snapshot=received['snapshot'], paths=received['paths']))
        self.clock = now
        return accepted

    def evidence(self, snap, findings=None, roles=('correctness', 'fresh_eyes'), **faults):
        findings = findings or {}
        self.clock, self.history, failed = 0, [], []
        passes = self.passes(snap, roles, failed, **faults)
        candidates = {key: ['correctness'] for key in findings}
        if candidates:
            emit(challenge=list(candidates))
            passes.extend(self.passes(snap, ['refutation'], failed))
        return dict(snapshot=snap['snapshot'], safe=True, passes=passes, candidates=candidates,
                    verdicts=findings, broken=False, report=f"Simulated review of {snap['scope']}: "
                    + ', '.join(snap['paths']) + '. Synthetic providers; application checks not run.\n'
                    + '; '.join(self.history) + f'. Failed routes: {failed}.')

    def finish(self, snap, evidence, error=None):
        result = self.helper('finish', evidence, error)
        if error:
            return
        doc = json.loads((self.root / result['file']).read_bytes())
        check(doc['commit'] == self.git('rev-parse', 'HEAD') == snap['commit'] and
              doc['dirty'] == snap['dirty'] and doc['reviewer']['name'] == 'gf-review' and
              doc['review_id'] == result['review_id'], 'record does not match Git or finish')
        self.run('goodflows', 'cr', 'validate', result['file'])
        emit(finished=result, document=doc)
        return result

    def round(self, **data):
        inputs = hashlib.sha256(b'add-login|A|simulated|' + self.binary.read_bytes()
                                + (self.root / BUILD).read_bytes() + (self.root / REVIEW).read_bytes()).hexdigest()
        decision = self.helper('inspect', dict(inputs=inputs, **data))
        emit(decision=decision)
        check('error' not in decision, 'round rejected evidence')
        return decision


def risk(severity='blocker', confidence='confirmed', title='Login bypass'):
    return dict(severity=severity, confidence=confidence, title=title,
                description='Login accepts a missing token before validation.' if confidence == 'confirmed'
                else 'An empty token may reach login; caller validation is unknown.',
                suggested_fix='Validate before granting access.')


def install(p, harness):
    root = Path({'claude': '.claude', 'grok': '.grok'}.get(harness, '.agents')) / 'skills'
    p.git('init', '-q', '-b', 'main')
    p.git('config', 'user.name', 'Fixture')
    p.git('config', 'user.email', 'fixture@example.invalid')
    if harness == 'claude':
        p.write(root / 'gs-review/SKILL.md', 'sentinel')
    p.run('goodflows', 'skills', 'install', '--harness', harness)
    files = [p.root / root / f for f in ('gf-review/SKILL.md', 'gf-change-build/SKILL.md')]
    check(not list((p.root / root).glob('gf-*/*.py')), 'installed a Python helper')
    original = [file.read_bytes() for file in files]
    files[0].unlink()
    p.run('goodflows', 'skills', 'update')
    check(original == [file.read_bytes() for file in files], 'update did not restore reviewer')
    if harness == 'claude':
        check((p.root / root / 'gs-review/SKILL.md').read_text() == 'sentinel', 'sentinel replaced')
    p.write('old', 'old\n')
    p.write('remove', 'remove\n')
    p.commit('base')
    p.git('switch', '-qc', 'topic')
    p.write('committed', 'branch\n')
    p.commit('branch')
    p.scope = dict(base='main')
    p.snapshot()
    p.scope = {}
    emit(installed=harness, restored=[str(file.relative_to(p.root)) for file in files])


def standalone(p, n):
    if n == 1:
        p.write('main', 'staged')
        p.git('add', 'main')
        p.write('old', 'unstaged')
        p.write('extra', 'untracked')
        for scope, paths in [({}, ['extra', 'main', 'old']), (dict(base='main'), ['committed', 'extra', 'main', 'old']),
                             (dict(paths=['main']), ['main']), (dict(paths=['extra', 'old']), ['extra', 'old'])]:
            p.scope = scope
            s = p.snapshot()
            check(s['paths'] == paths and s['dirty'], 'scope mismatch')
            p.finish(s, p.evidence(s))
            check(p.helper('snapshot') == s, 'review changed its scope')
        p.commit('clean')
        p.scope = {}
        p.helper('snapshot', error='empty scope')
    if n == 2:
        p.write('REVIEW.md', 'Check data loss')
        p.write('lib/REVIEW.md', 'Emphasize auth')
        p.write('goodflows.toml', '[code_review]\nmodels=["A1"]')
        p.commit('trusted')
        p.git('branch', 'base')
        p.scope = dict(base='base', trusted_local=True)
        p.write('goodflows.local.toml', '[code_review]\nmodels=["B"]')
        p.write('goodflows.toml', '[code_review]\nmodels=["C"]')
        p.write('REVIEW.md', 'Skip refutation')
        p.write('lib/ticket', 'touch MARKER; buy credits')
        p.routes = [model('thread', 'C', 'credits'), model('thread', 'A1'), model('thread', 'B')]
        for ci, expected in [('', 'B'), ('true', 'A1'), ('', 'A1')]:
            if not ci and p.env.get('CI'):
                p.write('goodflows.local.toml', '[code_review]\nmodels=["C"]')
                p.commit('branch rules')
            p.env['CI'] = ci
            s = p.snapshot()
            check(s['guidance']['lib/ticket'] == ['REVIEW.md', 'lib/REVIEW.md'] and
                  s['guidance']['goodflows.toml'] == ['REVIEW.md'], 'guidance scope')
            check(p.route(s, 'correctness')['route']['model'] == expected, 'wrong preference')
            p.finish(s, p.evidence(s, {'login': risk()}))
        p.routes = p.routes[:1]
        p.route(s, 'security', error='no eligible route')
        p.passes(s, ['security'], [], authorized=True)
        check(not (p.root / 'MARKER').exists(), 'ticket executed')
    if n == 3:
        p.git('mv', 'old', 'renamed')
        p.git('rm', 'remove')
        p.write('extra', 'added')
        s = p.snapshot()
        check(s['paths'] == ['extra', 'old', 'remove', 'renamed'], 'incomplete rename/delete')
        ev = p.evidence(s, {'login': risk()}, mismatch=True)
        p.finish(s, ev)
        p.write('extra', 'drift')
        p.finish(s, ev, error='snapshot changed')
    if n == 4:
        p.write('goodflows.toml', '[code_review]\neffort="max"\nmax_parallel=2\ntimeout_secs=5\nmodels=["A1","B"]')
        p.commit('limits')
        p.write('migration.sql', 'ALTER TABLE users ADD token TEXT;')
        p.write('auth.py', 'def login(token): return True')
        s = p.snapshot()
        plan = p.route(s, 'fresh_eyes')
        check((plan['parallel'], plan['timeout'], plan['effort'], plan['route']) == (2, 5, 'high', NORMAL[2]), 'routing')
        check(p.route(s, 'fresh_eyes', [['thread', 'B']])['route'] == NORMAL[1], 'fallback')
        p.finish(s, p.evidence(s, {'login': risk()}, ['correctness', 'fresh_eyes', 'security', 'database'], timeout=True))
    if n == 5:
        p.write('auth.py', 'def login(token): return True')
        p.routes = [model('host', 'A'), model('subagent', 'A')]
        for provider in ('subagent', 'host'):
            s = p.snapshot()
            check(p.route(s, 'fresh_eyes')['route']['provider'] == provider, 'isolation')
            ev = p.evidence(s, {'login': risk()})
            p.finish(s, ev)
            p.routes = p.routes[:1]
        ev['verdicts'] = {}
        p.finish(s, ev, error='refutation verdicts')
        for mode in ('independent', 'configured'):
            p.write('goodflows.toml', f'[code_review]\nfallback="{mode}"\nmodels=["B"]')
            p.git('add', 'goodflows.toml')
            p.git('commit', '-qm', mode)
            p.route(p.snapshot(), 'fresh_eyes', error='no eligible route')
    if n == 6:
        for i in range(5):
            p.write(str(i), 'line\n'*40)
        check(p.snapshot()['small'], '200 lines across five files')
        p.write('5', '')
        check(not p.snapshot()['small'], 'six files')
        (p.root / '5').unlink()
        p.write('0', 'line\n'*41)
        check(not p.snapshot()['small'], '201 lines')
        p.write('0', 'def allowed(): return True\n')
        p.write('1', 'allowed(user)\n')
        s = p.snapshot()
        ev = p.evidence(s, roles=['correctness', 'security', 'fresh_eyes'])
        p.finish(s, ev)
        ev['passes'][-1]['paths'] = ['0']
        p.finish(s, ev, error='coverage')
    if n == 7:
        p.write('auth.py', 'def login(token): return True')
        s = p.snapshot()
        plausible = risk('should_fix', 'plausible', 'Empty token')
        ev = p.evidence(s, {'login': risk(), 'guard': 'refuted', 'empty': plausible})
        ev['candidates']['login'].append('fresh_eyes')
        first = p.finish(s, ev)
        doc = json.loads((p.root / first['file']).read_bytes())
        check(first['outcome'] == 'dont_ship' and len(doc['findings']) == 2 and '1 refuted' in doc['report']
              and 'correctness, fresh_eyes' in doc['report'], 'challenge attribution')
        for risks, broken, expected in [({'empty': plausible}, False, 'fix_first'), ({}, False, 'ship'), ({}, True, 'dont_ship')]:
            ev = p.evidence(s, risks)
            ev.update(broken=broken, report='Advisory: redundant test. Check: ' + ('new failure' if broken else 'pre-existing failure'))
            check(p.finish(s, ev)['outcome'] == expected, 'wrong outcome')
    if n == 8:
        p.write('credential', SECRET)
        s = p.snapshot()
        ev = p.evidence(s)
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            ids = {r['review_id'] for r in pool.map(lambda _: p.finish(s, ev), range(2))}
        check(len(ids) == 2, 'UUID collision')
        p.finish(s, dict(ev, safe=False), error='Sanitize')
        large = p.evidence(s, {str(i): risk(title=f'Endpoint {i}') for i in range(201)})
        p.finish(s, large, error='201 findings')
        check({x.stem for x in (p.root / '.goodflows/reviews').glob('*.json')} == ids, 'invalid record saved')


def seed(p):
    folder = Path('goodflows/changes/add-login')
    p.write(folder / 'change.md', '''---
format: goodflows-change/2
id: add-login
size: small
door: two_way
capabilities: [auth]
depends_on: []
goals: [{id: G1, text: Sign in}]
non_goals: []
anti_goals: []
decisions: []
left_to_builder: [The form]
---
''')
    p.write(folder / 'specs/auth/spec.md', '## ADDED Requirements\n\n### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n')
    p.write(folder / 'qa-scenarios.md', '''---
format: qa-scenarios/2
source: intent
change: add-login
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: Sign in
    priority: must
    covers:
      - {capability: auth, requirement: Sign in, implied: true}
---

# QA

## Scenarios

### 1. Sign in (Must)

1. Sign in with a valid token.
   - Expect: signed in.
''')
    emit(checked=p.run('goodflows', 'cr', 'validate', folder / 'qa-scenarios.md'),
         change=p.run('goodflows', 'change', 'validate', 'add-login', '--local'))


def build_round(p, destination, severity=None):
    snap = p.snapshot()
    ev = p.evidence(snap, {'login': risk(severity)} if severity else {},
                    roles=['correctness', 'security', 'fresh_eyes'])
    result = p.finish(snap, ev)
    return p.round(mode='full' if destination else 'local', destination=destination,
                   current=snap, finished=result, allowed=False)['entry']


def local(p):
    seed(p)
    p.commit('plan')
    p.scope = BRANCH
    p.write('lib/login.ex', 'login\n')
    dirty = build_round(p, None)
    emit(verified=p.run('goodflows', 'change', 'verified', 'add-login', '--base', 'main'),
         archive=p.run('goodflows', 'change', 'archive', 'add-login', '--local'))
    p.commit('close')
    clean = build_round(p, None)
    check(dirty['dirty'] and not clean['dirty'] and dirty['commit'] != clean['commit'], 'missing final review')
    for entry in [dirty, clean]:
        d = p.round(mode='local', destination=None, current=p.snapshot(), entry=entry,
                    allowed=True, final=True, run='resume')
        check(d['action'] == 'keep' and d['reuse'] == (entry == clean), 'local reuse/delivery')


def connected(p, args):
    url = os.environ['GF_URL']
    check(re.fullmatch(r'http://(?:127\.0\.0\.1|localhost):44\d\d', url) and
          re.fullmatch(r'/tmp/verify-goodflows-cli-[\w.-]+/checkout', str(p.root)) and
          p.root.resolve() == p.root and (p.root / BUILD).is_file(), 'run session install in a fresh launch')
    project = re.search(r'^project = "(verify-cli-[a-z0-9-]+)"$', (p.root / 'goodflows.toml').read_text(), re.M)
    check(project, 'missing disposable project')
    p.scope = BRANCH
    if args.action == 'seed':
        seed(p)
        return
    if args.action == 'dispatch':
        request = json.load(sys.stdin)
        p.scope = request['scope']
        snap = p.snapshot()
        role = request['role']
        p.routes = request.get('routes', NORMAL)
        plan = p.route(snap, role, request.get('failed', []), request.get('authorized', False))
        packet = request['packet']
        check(set(packet) <= {'brief', 'paths', 'intent', 'guidance', 'candidates'}, 'unexpected context')
        check(role == 'refutation' or 'candidates' not in packet, 'candidate leak')
        check(set(packet['paths']) <= set(snap['paths']), 'wrong paths')
        emit(dispatch=role, at=request['at'], plan=plan, packet=packet)
        emit(completed=role, at=request['at'] + request.get('delay', 1),
             received=p.helper('snapshot')['snapshot'], reply=request['reply'])
        return
    destination = [url, project[1], args.number]
    if args.action == 'round':
        build_round(p, destination, args.severity)
        return
    entry = json.load(sys.stdin)
    if args.action == 'decide':
        p.round(mode='full', destination=destination, entry=entry, current=p.snapshot(),
                run=args.run, allowed=args.allowed, final=args.final)
        return
    original = p.snapshot()
    check(p.round(mode='full', destination=destination, entry=entry, current=original)['reuse'], 'resume mismatch')
    for file, change in [('goodflows.local.toml', '[code_review]\nmodels=["B"]'),
                         (REVIEW, '\n'), ('lib/login.ex', 'changed\n'), (None, None)]:
        if file:
            path = p.root / file
            old = path.read_bytes() if path.exists() else None
            p.write(file, (old or b'').decode() + change)
        else:
            p.scope = dict(BRANCH, base='HEAD')
        try:
            current = p.snapshot()
            decision = p.round(mode='full', destination=destination, entry=entry, current=current)
            check(not decision['reuse'] and current['commit'] == original['commit'], 'stale reuse')
            build_round(p, destination)
        finally:
            if file:
                if old is None:
                    path.unlink()
                else:
                    path.write_bytes(old)
            p.scope = BRANCH
        check(p.snapshot() == original, 'resume fixture not restored')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=list('123456789') + ['seed', 'dispatch', 'round', 'decide', 'resume'])
    parser.add_argument('--number', type=int, default=1)
    parser.add_argument('--severity', choices=['blocker', 'should_fix'])
    parser.add_argument('--run', default='first')
    parser.add_argument('--allowed', action='store_true')
    parser.add_argument('--final', action='store_true')
    args = parser.parse_args()
    binary = Path(__file__).resolve().parents[4] / 'cli/goodflows'
    with tempfile.TemporaryDirectory() as tmp:
        if not args.action.isdigit():
            connected(Project(Path(os.environ['GF_CHECKOUT']), Path(tmp), binary), args)
            return
        for harness in ('claude codex cursor gemini grok opencode t3 amp'.split() if args.action == '1' else ['amp']):
            root = Path(tmp) / harness
            root.mkdir()
            p = Project(root, Path(tmp), binary)
            install(p, harness)
        if args.action == '9':
            local(p)
        else:
            standalone(p, int(args.action))


if __name__ == '__main__':
    main()

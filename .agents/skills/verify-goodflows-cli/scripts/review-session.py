#!/usr/bin/env python3
"""Drive installed review helpers through a local build or a connected session, with synthetic provider replies.

tests/gf_review.rs checks the helpers themselves. This never grades a prompt.
"""

import argparse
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
    print(json.dumps(event, sort_keys=True), flush=True)


ROOT = Path('.agents/skills')
REVIEW = ROOT / 'gf-review/SKILL.md'
BUILD = ROOT / 'gf-change-build/SKILL.md'
BRANCH = dict(base='main', build='add-login', trusted_local=True)


def model(provider, name):
    return dict(provider=provider, model=name, vendor=name[0], efforts=['high'], billing='included')


NORMAL = [model('thread', 'A1'), model('codex', 'B'), model('thread', 'B')]


class Project:
    def __init__(self, root, home, binary):
        self.root = root
        self.binary = binary
        tools = home / 'tools'
        tools.mkdir()
        (tools / 'git').symlink_to(shutil.which('git'))
        (tools / 'goodflows').symlink_to(binary)
        self.env = dict(HOME=str(home), PATH=str(tools),
                        GIT_CONFIG_NOSYSTEM='1', LANG='C.UTF-8', TMPDIR=str(home))
        self.scope = {}
        self.routes = NORMAL

    def run(self, *args, data=None):
        p = subprocess.run(args, cwd=self.root, env=self.env, input=json.dumps(data),
                           text=True, capture_output=True, timeout=30)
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

    def helper(self, action, data=None):
        domain = 'build' if action == 'inspect' else 'review'
        scope = self.scope if action in ('snapshot', 'finish') else {}
        request = dict(version=1, action=action, data=data or {}, scope=scope)
        return json.loads(self.run('goodflows', 'skills', 'run', domain, '--json', data=request))

    def snapshot(self):
        snap = self.helper('snapshot')
        emit(snapshot=snap)
        return snap

    def route(self, snap, role, failed=(), authorized=False):
        return self.helper('route', dict(role=role, preferences=snap['preferences'],
                           capacity=3, implementer='A', vendor='A', coordinator='A',
                           routes=self.routes, failed=failed, authorized=authorized))

    def evidence(self, snap, finding=None):
        roles = ['correctness', 'security', 'fresh_eyes'] + (['refutation'] if finding else [])
        history = []
        for role in roles:
            plan = self.route(snap, role)
            emit(dispatch=role, plan=plan, paths=snap['paths'], fingerprint=snap['snapshot'])
            history.append(f"{role}: {plan['route']['provider']} {plan['route']['model']} ({plan['effort']})")
        return dict(snapshot=snap['snapshot'], safe=True, broken=False,
                    passes=[dict(role=role, snapshot=snap['snapshot'], paths=snap['paths']) for role in roles],
                    candidates={'login': ['correctness']} if finding else {},
                    verdicts={'login': finding} if finding else {},
                    report=f"Simulated review of {snap['scope']}: " + ', '.join(snap['paths'])
                    + '. Synthetic providers; application checks not run.\n' + '; '.join(history) + '.')

    def finish(self, snap, evidence):
        result = self.helper('finish', evidence)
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


def risk(severity):
    return dict(severity=severity, confidence='confirmed', title='Login bypass',
                description='Login accepts a missing token before validation.',
                suggested_fix='Validate before granting access.')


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
    result = p.finish(snap, p.evidence(snap, risk(severity) if severity else None))
    return p.round(mode='full' if destination else 'local', destination=destination,
                   current=snap, finished=result, allowed=False)['entry']


def local(p):
    p.git('init', '-q', '-b', 'main')
    p.git('config', 'user.name', 'Fixture')
    p.git('config', 'user.email', 'fixture@example.invalid')
    p.run('goodflows', 'skills', 'install', '--harness', 'amp')
    p.commit('base')
    p.git('switch', '-qc', 'topic')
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
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('action', choices=['9', 'seed', 'dispatch', 'round', 'decide', 'resume'],
                        help='9 runs a local build in a repository of its own; the others need a launch')
    parser.add_argument('--number', type=int, default=1)
    parser.add_argument('--severity', choices=['blocker', 'should_fix'])
    parser.add_argument('--run', default='first')
    parser.add_argument('--allowed', action='store_true')
    parser.add_argument('--final', action='store_true')
    args = parser.parse_args()
    binary = Path(__file__).resolve().parents[4] / 'cli/goodflows'
    with tempfile.TemporaryDirectory() as tmp:
        if args.action == '9':
            root = Path(tmp) / 'checkout'
            root.mkdir()
            local(Project(root, Path(tmp), binary))
        else:
            connected(Project(Path(os.environ['GF_CHECKOUT']), Path(tmp), binary), args)


if __name__ == '__main__':
    main()

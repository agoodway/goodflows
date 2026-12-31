"""Drive installed build transitions against Git and a recording CLI transport."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gf_review import Project, SKILL


CLI = '''#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
if args[:2] in (['config', 'show'], ['cr', 'validate']) or args == ['change', 'validate', 'here', '--local']:
    os.execv(os.environ['OFFLINE'], ['goodflows', *args])
root = Path(os.environ['RECORD'])
with (root / 'calls').open('a') as log:
    print(json.dumps(args), file=log)
fault = os.getenv('FAULT')
if args[:2] == ['change', 'show']:
    if fault == 'ordinary':
        sys.exit('HTTP 503')
    print(json.dumps(dict(change_requests=[dict(number=7, state='draft')])))
    sys.exit()
if args[:2] == ['cr', 'push']:
    sys.exit()
assert args[:2] == ['cr', 'code-reviews'] and args[-3:] == ['-n', '7', '--json']
action = args[2]
if action == 'list':
    print(json.dumps(dict(number=7, reviews=[json.loads(p.read_bytes()) for p in root.glob('*.remote')])))
    sys.exit()
if action == 'upload':
    data = Path(args[3]).read_bytes()
    row = json.loads(data)
    uid = row['review_id']
    ledger = json.loads((root / 'reviews.json').read_bytes())
    assert any(e['review_id'] == uid and e['state'] == 'uncertain' and e['attempted'] for e in ledger)
    with (root / 'sent').open('ab') as sent:
        sent.write(data + b'\\n')
    if fault == '503' or (fault == '403' and uid == ledger[0]['review_id']):
        sys.exit('HTTP ' + fault)
    del row['format']
    row['covers_head'] = False
    (root / (uid + '.remote')).write_text(json.dumps(row))
    if fault == 'recovery403':
        sys.exit('HTTP 403')
    if fault == 'lost':
        sys.exit('connection lost')
else:
    assert action == 'show'
    stored = root / (args[3] + '.remote')
    if fault == 'read':
        sys.exit('HTTP 503')
    if not stored.exists():
        sys.exit('HTTP 404')
    row = json.loads(stored.read_bytes())
    if fault == 'conflict':
        row['report'] += 'changed'
print(json.dumps(dict(number=7, review=row)))
'''


class BuildReview(Project):
    def setUp(self):
        super().setUp()
        skills = self.root / '.agents/skills'
        if 'GOODFLOWS' in os.environ:
            subprocess.run(['goodflows', 'skills', 'install', '--harness', 'amp'], cwd=self.root,
                           env=self.env, check=True, capture_output=True)
        else:
            for name in ('gf-change-build', 'gf-review'):
                shutil.copytree(SKILL.parent / name, skills / name)
        self.builder = skills / 'gf-change-build/round.py'
        self.helper = skills / 'gf-review/review.py'
        self.write('.gitignore', '.goodflows/\n.agents/\n')
        self.commit()
        self.work = self.root / '.goodflows/build/here'
        self.ledger = self.work / 'reviews.json'
        self.write(self.ledger, '[]')
        self.write(self.work / 'calls', '')
        self.write(self.work / 'goodflows', CLI)
        (self.work / 'goodflows').chmod(0o755)
        self.env.update(RECORD=str(self.work), OFFLINE=shutil.which('goodflows', path=self.env['PATH']),
                        PATH=str(self.work) + os.pathsep + self.env['PATH'], FAULT='')
        self.ctx = dict(change='here', mode='full', run='first', inputs='c'*64,
                        destination=['https://example.invalid', 'project', 7])
        self.events = []
        self.write('lib', 'unchecked')

    def head(self):
        return subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=self.root, text=True).strip()

    def entries(self):
        return json.loads(self.ledger.read_bytes())

    def calls(self):
        return [json.loads(line) for line in (self.work / 'calls').read_text().splitlines()]

    def transition(self, step, **kwargs):
        data = dict(self.ctx, step=step, operation='publish' if step == 'publish' else 'advance')
        data.update(kwargs)
        p = subprocess.run([sys.executable, '-I', self.builder], cwd=self.root, env=self.env,
                           input=json.dumps(data), capture_output=True, text=True, check=True)
        result = json.loads(p.stdout)
        self.assertIn('next', result)
        return result

    def review(self, step):
        args = ('--base', 'main', '--build', 'here')
        snap = self.call('snapshot', *args)
        ev = self.evidence(snap)
        lib = (self.root / 'lib').read_text()
        severity = {'unchecked': 'should_fix', 'archive regression': 'blocker'}.get(lib)
        if severity:
            ev['passes'].append(dict(ev['passes'][0], role='refutation'))
            ev['candidates'] = {'1': ['correctness']}
            ev['verdicts'] = {'1': dict(severity=severity, confidence='confirmed', title='Loss',
                                        description='Lost write', suggested_fix='Guard')}
        finished = self.call('finish', *args, data=ev)
        result = self.transition(step, current=snap, finished=finished)
        entry = result['entry']
        self.ledger.write_text(json.dumps(self.entries() + [entry]))
        self.events.append(('review', snap['commit'], result['levels'], snap['paths']))
        return result

    def drive(self, late=False):
        step = 'verify'
        for _ in range(25):
            self.events.append((step, self.head()))
            if step in ('verify', 'final'):
                result = self.transition(step)
                if result['next'] == 'review':
                    result = self.review(step)
                if 'not_verified' in result:
                    self.events.append(('not_verified', result['not_verified']))
            elif step == 'repair':
                self.write('lib', 'guarded ' + self.head())
                result = self.transition(step)
            elif step == 'close':
                self.write('goodflows/changes/archive/2026-01-01-here/change.md', 'here')
                if late:
                    self.write('lib', 'archive regression')
                    late = False
                self.commit()
                result = self.transition(step)
            elif step == 'publish':
                result = self.transition(step, commit=result['commit'])
            elif step == 'ship':
                self.assertEqual(result['commit'], self.head())
                subprocess.run(['goodflows', 'cr', 'push', '--', 'origin', 'HEAD'], cwd=self.root,
                               env=self.env, check=True)
                if (self.root / 'features').exists():
                    return result
                self.write('features', 'maintenance')
                self.commit()
                self.events.append(('maintenance', self.head()))
                result = self.transition('maintenance')
            else:
                return result
            step = result['next']
        self.fail(self.events)

    def test_local(self):
        self.ctx.update(mode='local', destination=None)
        self.assertEqual(self.drive()['next'], 'done')
        first, _, last = self.entries()
        self.assertTrue(first['dirty'])
        self.assertFalse(last['dirty'])
        self.assertEqual(last['commit'], self.head())
        self.assertIn('goodflows/changes/archive/2026-01-01-here/change.md', self.events[-2][3])
        preflight = self.builder.with_name('preflight-prompt.md').read_text()
        self.assertIn('round.py --validate-archive <CHANGE_ID>', preflight)
        snap = self.call('snapshot', '--base', 'main', '--build', 'here')
        resumed = self.transition('final', current=snap, entry=last)
        self.assertEqual(resumed['next'], 'done')
        self.assertTrue(resumed['reuse'])
        self.assertFalse(self.calls())

    def test_archived_validation(self):
        archive = Path('goodflows/changes/archive/2026-01-01-here')
        self.write(archive / 'change.md', '''---
format: goodflows-change/2
id: here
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
        self.write(archive / 'verification.md', '---\nformat: goodflows-verification/1\nchange: here\n'
                   f'base: {self.head()}\ndeltas: {{}}\nfiles: {{}}\nopen: []\n---\n')
        self.write(archive / 'qa-scenarios.md', '''---
format: qa-scenarios/2
source: intent
change: here
specs: uncommitted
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

Sign in.

- Expect: signed in.
''')
        requirement = '### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n'
        delta = archive / 'specs/auth/spec.md'
        self.write(delta, '## ADDED Requirements\n\n' + requirement)
        self.write('goodflows/specs/auth/spec.md', '## Requirements\n\n' + requirement)
        self.commit()
        self.write('lib', 'later fix')
        self.commit()

        def validate():
            result = subprocess.run([sys.executable, '-I', self.builder, '--validate-archive', 'here', archive],
                                    cwd=self.root, env=self.env, text=True, capture_output=True)
            self.assertFalse((self.root / 'goodflows/changes/here').exists())
            self.assertEqual(subprocess.check_output(['git', 'status', '--porcelain'], cwd=self.root), b'')
            return result

        valid = validate()
        self.assertEqual(valid.returncode, 0, valid.stdout + valid.stderr)
        self.write(delta, '## ADDED Requirements\n\n' + requirement.replace('G1', 'G9'))
        self.commit()
        invalid = validate()
        self.assertNotEqual(invalid.returncode, 0)
        self.assertIn('unknown id G9', invalid.stdout + invalid.stderr)
        self.assertFalse(self.calls())

    def test_dirty_final(self):
        snap = self.call('snapshot', '--base', 'main', '--build', 'here')
        self.assertTrue(snap['dirty'])
        for mode in ('local', 'full'):
            self.assertEqual(self.transition('final', current=snap, mode=mode)['next'], 'dirty')
            self.assertEqual(self.transition('verify', current=snap, mode=mode)['next'], 'review')
        self.assertFalse(self.calls())

    def test_missing_reviewer(self):
        self.ctx.update(mode='local', destination=None)
        self.write('.agents/skills/gs-review/SKILL.md', 'sentinel')
        self.write('.agents/skills/gs-review/review.py', 'open("sentinel", "w").close()')
        self.helper.unlink()
        missing = self.drive()
        self.assertEqual(missing['next'], 'done')
        self.assertIn('gf-review', missing['not_verified'])
        self.assertEqual([e[0] for e in self.events],
                         ['verify', 'not_verified', 'close', 'final', 'not_verified', 'done'])
        self.assertFalse(self.entries())
        self.assertFalse((self.root / 'sentinel').exists())
        self.assertFalse(self.calls())

    def test_late_risk_and_maintenance(self):
        self.drive(late=True)
        ship = self.builder.with_name('ship-prompt.md').read_text()
        self.assertIn('compare git rev-parse HEAD with <FINAL_SHA>', ship)
        self.assertIn('FINAL_SHA: <FINAL_SHA>\nLOCAL_HEAD:', ship)
        self.assertIn('\nHEAD: <SHA pushed', ship)
        self.assertIn('VERDICT: not_requested', ship)
        self.assertEqual([e[0] for e in self.events], [
            'verify', 'review', 'repair', 'verify', 'review', 'close', 'final', 'review',
            'repair', 'verify', 'review', 'close', 'final', 'review', 'publish', 'ship',
            'maintenance', 'final', 'review', 'publish', 'ship'])
        reviews = [e for e in self.events if e[0] == 'review']
        self.assertEqual([e[2] for e in reviews], [['warning'], [], ['critical'], [], [], []])
        self.assertIn('features', reviews[-1][3])
        pushed = [e[1] for e in self.events if e[0] == 'ship']
        self.assertEqual(pushed, [reviews[-2][1], self.head()])
        self.assertNotIn(reviews[2][1], pushed)
        entries = self.entries()
        self.assertEqual(len({e['review_id'] for e in entries}), len(reviews))
        self.assertEqual([e['commit'] for e in entries], [e[1] for e in reviews])
        self.assertTrue(all(e['state'] == 'confirmed' for e in entries))
        self.assertEqual((self.work / 'sent').read_bytes().splitlines(),
                         [(self.root / e['file']).read_bytes() for e in entries])
        self.assertEqual([c[2] if c[1] == 'code-reviews' else c[1] for c in self.calls()],
                         ['show'] + ['upload'] * 5 + ['push', 'show', 'upload', 'push'])

    def test_hold_refusal_and_recovery(self):
        self.write('test.py', 'assert True')
        self.write(self.work / 'held.md', 'test test.py::case | question | report | Delete? | Recommend: no')
        self.assertEqual(self.drive()['next'], 'held')
        self.assertFalse(self.calls())
        self.assertEqual((self.root / 'test.py').read_text(), 'assert True')
        entries = self.entries()
        self.assertTrue(all(e['state'] == 'pending' for e in entries))
        self.write(self.work / 'held.md', 'check | not_verified | report | unavailable')
        self.env['FAULT'] = '403'
        res = self.transition('publish', commit=self.head())
        self.assertEqual(res['next'], 'ship')
        self.assertEqual(len(res['issues']), 1)
        self.assertIn(entries[0]['review_id'], res['issues'][0])
        self.transition('publish', commit=self.head(), run='later')
        self.assertEqual([c[2] for c in self.calls() if c[0] == 'cr'], ['upload'] * len(entries) + ['show'])
        self.assertEqual([e['state'] for e in self.entries()], ['refused', 'confirmed', 'confirmed'])
        for e in self.entries():
            self.assertEqual(hashlib.sha256((self.root / e['file']).read_bytes()).hexdigest(), e['digest'])

    def test_recovery_read_refused(self):
        self.write('lib', 'guarded')
        self.commit()
        entry = self.review('final')['entry']
        for fault in ('recovery403', 'read', 'conflict', ''):
            self.env['FAULT'] = fault
            self.transition('publish', commit=self.head(), run=fault or 'resolved')
            self.assertEqual(self.entries()[0]['state'], 'refused' if fault else 'confirmed')
        self.assertEqual([c[2:4] for c in self.calls() if c[0] == 'cr'],
                         [['upload', entry['file']]] + [['show', entry['review_id']]] * 3)

    def test_lost_ack_and_destination(self):
        self.write('lib', 'guarded')
        self.commit()
        self.assertEqual(self.review('final')['next'], 'publish')

        def publish(fault, run, **kwargs):
            self.env['FAULT'] = fault
            return self.transition('publish', commit=self.head(), run=run, **kwargs)

        for dest in [['https://example.invalid', 'project', 9], ['https://other.invalid', 'project', 7],
                     ['https://example.invalid', 'other', 7]]:
            self.assertTrue(publish('', 'other', destination=dest)['issues'])
        self.assertTrue(publish('lost', 'one')['issues'])
        self.assertEqual(publish('', 'one')['next'], 'ship')
        for fault in ('conflict', 'read'):
            self.assertTrue(publish(fault, fault)['issues'])
            self.assertEqual(self.entries()[0]['state'], 'uncertain')
        publish('', 'resume')
        publish('', 'again')
        entry, = self.entries()
        self.assertEqual(entry['state'], 'confirmed')
        self.assertIs(entry['covers_head'], False)
        self.assertEqual([c[2:] for c in self.calls() if c[0] == 'cr'],
                         [['upload', entry['file'], '-n', '7', '--json']] +
                         [['show', entry['review_id'], '-n', '7', '--json']] * 3)

    def test_503_and_proven_absence(self):
        self.write('lib', 'guarded')
        self.commit()
        self.assertEqual(self.review('final')['next'], 'publish')
        self.env['FAULT'] = '503'
        result = self.transition('publish', commit=self.head())
        self.assertEqual(result['next'], 'ship')
        self.assertIn('503', result['issues'][0])
        self.assertEqual(self.entries()[0]['state'], 'uncertain')
        self.env['FAULT'] = 'ordinary'
        result = self.transition('publish', commit=self.head(), run='second')
        self.assertEqual(result['next'], 'blocked')
        self.assertIn('503', result['error'])
        self.env['FAULT'] = ''
        self.transition('publish', commit=self.head(), run='third')
        self.assertEqual([c[2] for c in self.calls() if c[0] == 'cr'], ['upload', 'show', 'list', 'upload'])
        self.assertEqual(self.entries()[0]['state'], 'confirmed')
        first, second = (self.work / 'sent').read_bytes().splitlines()
        self.assertEqual(first, second)


if __name__ == '__main__':
    unittest.main()

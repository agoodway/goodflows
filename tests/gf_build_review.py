"""Drive installed build transitions against Git and a recording loopback server."""
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from gf_review import Project


class Recorder(BaseHTTPRequestHandler):
    reviews = '/api/v1/projects/project/change-requests/7/code-reviews'

    def log_message(self, *args):
        pass

    def reply(self, data=None, status=200):
        self.send_response(status)
        self.send_header('Retry-After', '0')
        self.end_headers()
        self.wfile.write(json.dumps(dict(data=data)).encode())

    def do_GET(self):
        case = self.server.case
        fault = case.env['FAULT']
        if self.path == '/api/v1/projects/project/changes/here':
            case.log.append(['change', 'show'])
            return self.reply(dict(id='here', change_requests=[dict(number=7, state='draft')]), 503 if fault == 'ordinary' else 200)
        if self.path == self.reviews:
            case.log.append(['cr', 'code-reviews', 'list'])
            rows = list(case.remote.values())
            if fault == 'restricted':
                rows = [dict(review_id='00000000-0000-4000-8000-000000000123', reviewer=None, posted_by=None,
                             commit=case.head(), dirty=False, covers_head=True, outcome='ship',
                             finding_counts=dict(blocker=0, should_fix=0, note=0), inserted_at='2026-01-01T00:00:00Z')]
            return self.reply(rows)
        uid = self.path.split('/')[-1]
        case.assertEqual(self.path, self.reviews + '/' + uid)
        case.log.append(['cr', 'code-reviews', 'show', uid])
        if fault in ('read', '503', 'lost', 'recovery403'):
            return self.reply(status=403 if fault == 'recovery403' else 503)
        if uid not in case.remote:
            return self.reply(status=404)
        row = case.remote[uid].copy()
        if fault == 'conflict':
            row['report'] += 'changed'
        self.reply(row)

    def do_POST(self):
        case = self.server.case
        case.assertEqual(self.path, self.reviews)
        data = self.rfile.read(int(self.headers['Content-Length']))
        row = json.loads(data)
        uid = row['review_id']
        ledger = case.entries()
        case.assertTrue(any(e['review_id'] == uid and e['state'] == 'uncertain' and e['attempted'] for e in ledger))
        case.log.append(['cr', 'code-reviews', 'upload', f'.goodflows/reviews/{uid}.json'])
        with (case.work / 'sent').open('ab') as sent:
            sent.write(data + b'\n')
        fault = case.env['FAULT']
        if fault == '503' or (fault == '403' and uid == ledger[0]['review_id']):
            return self.reply(status=int(fault))
        del row['format']
        counts = {s: sum(f['severity'] == s for f in row['findings']) for s in ('blocker', 'should_fix', 'note')}
        row.update(covers_head=False, finding_counts=counts, inserted_at='2026-01-01T00:00:00Z', posted_by=dict(user_id='user', key_id=None))
        case.remote[uid] = row
        self.reply(row, 503 if fault in ('lost', 'recovery403') else 201)


class BuildReview(Project):
    def setUp(self):
        super().setUp()
        skills = self.root / '.agents/skills'
        self.env['PATH'] = self.tools
        subprocess.run([self.binary, 'skills', 'install', '--harness', 'amp'], cwd=self.root,
                       env=self.env, check=True, capture_output=True)
        self.builder = skills / 'gf-change-build/SKILL.md'
        self.helper = skills / 'gf-review/SKILL.md'
        self.write('goodflows.toml', '[reporting]\nproject="project"\n')
        self.write('.gitignore', '.goodflows/\n.agents/\n')
        self.commit()
        self.work = self.root / '.goodflows/build/here'
        self.ledger = self.work / 'reviews.json'
        self.write(self.ledger, '[]')
        self.log, self.remote = [], {}
        server = HTTPServer(('127.0.0.1', 0), Recorder)
        server.case = self
        Thread(target=server.serve_forever, args=(.02,), daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        self.env.update(GOODFLOWS_URL=f'http://127.0.0.1:{server.server_port}', GOODFLOWS_API_KEY='disposable', FAULT='')
        self.ctx = dict(change='here', mode='full', run='first', inputs='c'*64,
                        skills='.agents/skills', destination=[self.env['GOODFLOWS_URL'], 'project', 7])
        self.events = []
        self.write('lib', 'unchecked')

    def head(self):
        return subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=self.root, text=True).strip()

    def entries(self):
        return json.loads(self.ledger.read_bytes())

    def calls(self):
        return self.log

    def request(self, action, data, version=1):
        return subprocess.run([self.binary, 'skills', 'run', 'build', '--json'], cwd=self.root, env=self.env,
                              input=json.dumps(dict(version=version, action=action, data=data)), capture_output=True, text=True)

    def transition(self, step, **kwargs):
        data = dict(self.ctx, step=step)
        data.update(kwargs)
        p = self.request('publish' if step == 'publish' else 'advance', data)
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        result = json.loads(p.stdout)
        self.assertIn('next', result)
        return result

    def review(self, step):
        args = ('--base', 'main', '--build', 'here', '--skills', self.ctx['skills'])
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
        self.assertIn(entry, self.entries())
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
                self.log.append(['cr', 'push'])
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
        self.assertIn('validate-archive', preflight)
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
            result = self.request('validate-archive', dict(change='here', archive=str(archive)))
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

    def test_custom_reviewer_drift_blocks_reuse(self):
        self.write('lib', 'guarded')
        self.commit()
        self.write('.git/info/exclude', '/.custom/\n')
        for root in ['.custom/skills', str(Path(self.tools) / 'user/skills')]:
            with self.subTest(root=root):
                self.ctx.update(skills=root, mode='local', destination=None)
                instructions = self.root / root / 'gf-review/SKILL.md'
                self.write(instructions, self.helper.read_text())
                entry = self.review('final')['entry']
                args = ('--base', 'main', '--build', 'here', '--skills', root)
                snap = self.call('snapshot', *args)
                self.assertTrue(self.transition('final', current=snap, entry=entry)['reuse'])
                instructions.write_text(instructions.read_text() + '\nRevised methodology.\n')
                for current in [snap, self.call('snapshot', *args)]:
                    self.assertEqual(self.transition('final', current=current, entry=entry)['next'], 'review')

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
                         [['upload', entry['file']]] + [['show', entry['review_id']]] * 4)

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
                         [['upload', entry['file']]] + [['show', entry['review_id']]] * 4)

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
        self.assertEqual([c[2] for c in self.calls() if c[0] == 'cr'], ['upload', 'show', 'show', 'list', 'upload'])
        self.assertEqual(self.entries()[0]['state'], 'confirmed')
        first, second = (self.work / 'sent').read_bytes().splitlines()
        self.assertEqual(first, second)

    def test_restricted_legacy(self):
        self.write('lib', 'guarded')
        self.commit()
        entry = self.review('final')['entry']
        self.ledger.write_text(json.dumps([dict(entry, state='uncertain', attempted='legacy')]))
        self.write(self.work / 'held.md', 'risk | question | report | proceed?')
        self.assertEqual(self.transition('publish', commit=self.head())['next'], 'held')
        self.assertFalse(self.calls())
        self.write(self.work / 'held.md', '')
        self.env['FAULT'] = 'restricted'
        self.assertTrue(self.transition('publish', commit=self.head())['issues'])
        self.assertEqual(self.entries()[0]['state'], 'uncertain')
        self.assertFalse((self.work / 'sent').exists())
        self.env['FAULT'] = ''
        for run in ('again', 'confirmed'):
            self.transition('publish', commit=self.head(), run=run)
        self.assertEqual(self.entries()[0]['state'], 'confirmed')
        self.assertEqual((self.work / 'sent').read_bytes(), (self.root / entry['file']).read_bytes() + b'\n')

    def test_install(self):
        root = self.builder.parent.parent
        self.assertFalse(list(root.rglob('*.py')))
        for path in root.rglob('*.md'):
            self.assertNotRegex(path.read_text(), r'(round|session|review|replay)\.py')
        originals = [root / 'gf-change-build/round.py', root / 'gf-verify/session.py']
        for path in originals:
            fixture = Path(__file__).parent / 'fixtures' / (path.name + '.gz')
            path.write_bytes(gzip.decompress(fixture.read_bytes()))
        edited = root / 'gf-setup/replay.py'
        linked = root / 'gf-review/review.py'
        edited.write_text('custom')
        linked.symlink_to(edited)
        self.write(root / 'verify-custom/SKILL.md', 'keep')
        update = subprocess.check_output([self.binary, 'skills', 'update'], cwd=self.root, env=self.env, text=True)
        for path in originals:
            self.assertFalse(os.path.lexists(path))
        for path in (edited, linked):
            self.assertIn(path.name, update)
            self.assertEqual(path.read_text(), 'custom')
        self.assertTrue(linked.is_symlink())
        self.assertEqual((root / 'verify-custom/SKILL.md').read_text(), 'keep')
        p = self.request('publish', dict(self.ctx, commit=self.head()), version=2)
        self.assertEqual(p.returncode, 2)
        self.assertIn('skills update', json.loads(p.stdout)['message'])
        self.assertEqual(self.ledger.read_text(), '[]')
        self.assertFalse(self.calls())

    def test_publish_requires_clean_reviewed_head(self):
        self.write('lib', 'guarded')
        self.commit()
        entry = self.review('final')['entry']
        self.write('lib', 'later')
        self.assertEqual(self.transition('publish', commit=self.head())['next'], 'final')
        self.commit()
        self.assertEqual(self.transition('publish', commit=self.head())['next'], 'final')
        self.assertFalse(self.calls())
        self.assertEqual(self.entries(), [entry])

    def test_replay_sizes(self):
        self.write('lib', 'one\ntwo\n')
        self.commit()
        request = dict(version=1, action='sizes', data=dict(branch='HEAD', limit=1))
        data = subprocess.check_output([self.binary, 'skills', 'run', 'replay', '--json'], cwd=self.root, env=self.env,
                                       input=json.dumps(request), text=True)
        self.assertEqual(json.loads(data)['p90'], [1, 2])
        self.assertFalse(self.calls())

    def test_replay(self):
        self.write('docs/guide.md', 'guide')
        self.commit()
        self.git('mv', 'docs/guide.md', 'README.md')
        self.commit()
        for ignores, expected in [(['README.md'], 'version_zero_only'), (['README.md', 'docs/**'], 'covered')]:
            self.write('policy.toml', 'format="review-policy/1"\n[evidence]\nignore_paths=' + json.dumps(ignores) +
                       '\n[[paths]]\nglob="docs/**"\noutcome="needs_review"\n')
            request = dict(version=1, action='policy', data=dict(branch='HEAD', limit=1, policy='policy.toml'))
            p = subprocess.run([self.binary, 'skills', 'run', 'replay', '--json'], cwd=self.root, env=self.env,
                               input=json.dumps(request), capture_output=True, text=True)
            self.assertEqual(p.returncode, 0, p.stdout)
            row, = json.loads(p.stdout)['landings']
            self.assertEqual((row['files'], row['lines'], row['coverage']), (1, 0, expected))
            self.assertIn('docs/**', str(row['rules']))
            self.assertEqual(row['paths'], ['docs/guide.md', 'README.md'])
        self.assertFalse(self.calls())


if __name__ == '__main__':
    unittest.main()

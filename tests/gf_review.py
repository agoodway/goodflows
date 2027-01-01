"""Offline production-risk-review and installed build contracts."""
import concurrent.futures
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


SKILL = Path(__file__).resolve().parents[1] / 'skills/gf-review'


class Project(unittest.TestCase):
    helper = SKILL / 'SKILL.md'

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.env = dict(os.environ, CI='', GITHUB_ACTIONS='', GOODFLOWS_API_KEY='')
        binary = Path(os.environ.get('GOODFLOWS', 'cli/goodflows')).resolve()
        tools = tempfile.TemporaryDirectory()
        self.addCleanup(tools.cleanup)
        self.tools = tools.name
        (Path(self.tools) / 'git').symlink_to(shutil.which('git'))
        self.binary = binary
        self.env['PATH'] = str(binary.parent) + os.pathsep + self.env['PATH']
        self.env['GIT_CONFIG_GLOBAL'] = os.devnull
        self.env['GIT_CONFIG_NOSYSTEM'] = '1'
        self.git('init', '-b', 'main')
        self.git('config', 'user.name', 'Reviewer')
        self.git('config', 'user.email', 'review@example.invalid')
        self.write('old', 'old')
        self.write('remove', 'removed')
        self.commit()
        self.git('switch', '-c', 'topic')

    def git(self, *args):
        subprocess.run(['git', *args], cwd=self.root, env=self.env, check=True, capture_output=True)

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self):
        self.git('add', '.')
        self.git('commit', '-m', 'fixture')

    def call(self, action, *args, data=None, fail=False):
        scope = {}
        options = iter(args)
        for arg in options:
            if arg == '--path':
                scope.setdefault('paths', []).append(next(options))
            elif arg == '--trusted-local':
                scope['trusted_local'] = True
            else:
                scope[arg[2:]] = next(options)
        req = dict(version=1, action=action, scope=scope, data=data or {})
        p = subprocess.run([self.binary, 'skills', 'run', 'review', '--json'],
                           input=json.dumps(req), capture_output=True, text=True,
                           cwd=self.root, env=dict(self.env, PATH=self.tools))
        self.assertNotIn('synthetic-marker', p.stdout + p.stderr)
        result = json.loads(p.stdout)
        if fail:
            self.assertIn(p.returncode, (1, 2))
            self.assertNotIn('"outcome"', p.stdout)
            return result['message']
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        return result

    def evidence(self, snap):
        return dict(snapshot=snap['snapshot'], safe=True, report='## Checks\nExisting failure.',
                    passes=[dict(role=r, snapshot=snap['snapshot'], paths=snap['paths'])
                            for r in ['correctness', 'fresh_eyes']], candidates={}, verdicts={}, broken=False)


class Review(Project):
    def test_invalid_protocol_rejected_before_finish(self):
        self.write('old', 'edit')
        ev = self.evidence(self.call('snapshot'))
        for version in [2, '1', True, None]:
            p = subprocess.run([self.binary, 'skills', 'run', 'review', '--json'],
                               input=json.dumps(dict(version=version, action='finish', data=ev)),
                               cwd=self.root, env=dict(self.env, PATH=self.tools), capture_output=True, text=True)
            self.assertEqual(p.returncode, 2)
            self.assertIn('skills update', json.loads(p.stdout)['message'])
            self.assertFalse((self.root / '.goodflows').exists())

    def test_base_preferences_without_jobs_or_workdir(self):
        self.write('goodflows.toml', '''[code_review]
models=["A"]
[workflows.ci.settings]
workdir="app"
[[workflows.ci.jobs]]
name="marker"
command="touch ../ran"
''')
        self.write('app/source', 'before')
        self.commit()
        self.git('branch', 'base')
        self.git('rm', 'app/source')
        self.write('goodflows.toml', (self.root / 'goodflows.toml').read_text().replace('"A"', '"B"'))
        self.commit()
        self.assertEqual(self.call('snapshot', '--base', 'base')['preferences']['models'], ['A'])
        self.assertFalse((self.root / 'ran').exists())
        show = subprocess.run(['goodflows', 'config', 'show', '--json'], cwd=self.root, env=self.env, capture_output=True)
        self.assertNotEqual(show.returncode, 0)
        self.assertIn(b'app', show.stdout)
        self.write('goodflows.toml', '[code_review]\nproviders=["synthetic-marker"]')
        self.commit()
        self.write('old', 'edit')
        self.assertIn('provider', self.call('snapshot', fail=True))
        self.assertFalse((self.root / '.goodflows/reviews').exists())

    def test_only_valid_unlinked_records_ignored(self):
        self.write('old', 'edit')
        saved = self.call('finish', data=self.evidence(self.call('snapshot')))
        path = self.root / saved['file']
        subprocess.run(['goodflows', 'cr', 'validate', saved['file']], cwd=self.root, env=self.env,
                       check=True, capture_output=True)
        uid = '00000000-0000-0000-0000-000000000000'
        other = f'.goodflows/reviews/{uid}.json'
        self.write(other, json.dumps(dict(format='code-review/1', review_id=uid, reviewer=dict(name='gf-review'))))
        self.assertEqual(self.call('snapshot')['paths'], [other, 'old'])
        os.link(path, self.root / 'linked')
        self.assertIn(saved['file'], self.call('snapshot')['paths'])

    def test_scope(self):
        self.write('committed', 'new')
        self.commit()
        self.call('snapshot', fail=True)
        self.write('main', 'staged')
        self.git('add', 'main')
        self.write('old', 'unstaged')
        self.write('new', 'untracked')
        self.assertEqual(self.call('snapshot')['paths'], ['main', 'new', 'old'])
        self.assertEqual(self.call('snapshot', '--base', 'main')['paths'], ['committed', 'main', 'new', 'old'])
        self.assertEqual(self.call('snapshot', '--path', 'main')['paths'], ['main'])
        self.call('snapshot', '--path', 'absent', fail=True)
        error = self.call('snapshot', '--base', 'synthetic-marker', fail=True)
        self.assertIn('base unavailable', error)
        self.assertIn('fetch', error)
        self.assertIn('path takes precedence', (SKILL / 'SKILL.md').read_text())

    def test_build_scope(self):
        self.write('committed', 'new')
        self.commit()
        self.write('goodflows/changes/other/change.md', 'unrelated plan')
        args = ('--base', 'main', '--build', 'here')
        snap = self.call('snapshot', *args)
        self.assertFalse(snap['dirty'])
        self.call('finish', *args, data=self.evidence(snap))
        self.assertEqual(self.call('snapshot', *args), snap)
        other = '.goodflows/reviews/00000000-0000-0000-0000-000000000000.json'
        self.write(other, '{}')
        self.assertIn(other, self.call('snapshot', *args)['paths'])
        self.commit()
        addition = 'goodflows/changes/other/specs/a/spec.md'
        self.write(addition, 'new requirement')
        self.assertIn(addition, self.call('snapshot', *args)['paths'])

    def test_file_replaced_by_directory(self):
        (self.root / 'old').unlink()
        self.write('old/child', 'new')
        snap = self.call('snapshot')
        self.assertEqual(snap['paths'], ['old', 'old/child'])
        self.call('finish', data=self.evidence(snap))
        self.git('add', 'old')
        self.assertEqual(self.call('snapshot')['paths'], snap['paths'])

    def test_file_replaced_by_submodule(self):
        self.git('rm', 'old')
        self.git('-c', 'protocol.file.allow=always', 'submodule', 'add', './', 'old')
        args = ('--base', 'main')
        module = self.root / 'old'
        parked = self.root / '.git/parked'
        for state in ['staged', 'committed', 'removed from index']:
            with self.subTest(state=state):
                if state == 'committed':
                    self.git('commit', '-m', 'replace file with submodule')
                elif state == 'removed from index':
                    self.git('rm', '--cached', 'old')
                module.rename(parked)
                evidence = self.evidence(self.call('snapshot', *args))
                parked.rename(module)
                self.write('old/old', 'first edit')
                self.assertIn('nested repositories', self.call('snapshot', *args, fail=True))
                self.write('old/old', 'second edit')
                self.assertIn('nested repositories', self.call('finish', *args, data=evidence, fail=True))
        self.assertFalse((self.root / '.goodflows/reviews').exists())

    def test_filters(self):
        self.write('.gitattributes', 'old filter=Test\n')
        self.write('old', 'changed')
        self.git('config', 'filter.Test.required', 'true')
        for key in ['clean', 'process']:
            self.git('config', 'filter.Test.' + key, 'touch filter-ran; cat')
            self.assertIn('old', self.call('snapshot')['paths'])
            self.assertFalse((self.root / 'filter-ran').exists())

    def test_untrusted_local(self):
        local = 'goodflows.local.toml'
        self.write('goodflows.toml', "[code_review]\nmodels=['A']\n")
        self.commit()
        self.git('branch', 'base')
        self.write('override', "[code_review]\nmodels=['C']\n")
        args = ('snapshot', '--base', 'base', '--trusted-local')
        for link in [os.symlink, os.link]:
            link(self.root / 'override', self.root / local)
            self.assertEqual(self.call(*args)['preferences']['models'], ['A'])
            (self.root / local).unlink()
        self.write(local, "[code_review]\nmodels=['C']\n")
        self.commit()
        self.git('rm', local)
        self.commit()
        self.write(local, "[code_review]\nmodels=['C']\n")
        self.assertEqual(self.call(*args)['preferences']['models'], ['A'])

    def test_trust(self):
        self.write('goodflows.toml', "[code_review]\nmodels=['A']\n")
        self.write('goodflows.repo.toml', "[code_review.roles.security]\neffort='high'\n")
        self.write('REVIEW.md', 'root')
        self.write('lib/REVIEW.md', 'nested')
        self.commit()
        self.git('branch', 'base')
        self.write('goodflows.toml', "[code_review]\nmodels=['C']")
        self.write('goodflows.repo.toml', "[code_review.roles.security]\neffort='low'\n")
        self.write('goodflows.local.toml', "[code_review]\nmodels=['B']")
        self.write('lib/file', 'new')
        args = ('snapshot', '--base', 'base', '--trusted-local')
        snap = self.call(*args)
        self.assertEqual(snap['preferences']['models'], ['B'])
        self.assertEqual(snap['preferences']['roles']['security']['effort'], 'high')
        self.assertEqual(snap['layers'], dict(base='applied', repo='applied', local='applied'))
        self.assertEqual(snap['guidance']['lib/file'], ['REVIEW.md', 'lib/REVIEW.md'])
        self.assertEqual(snap['guidance']['goodflows.toml'], ['REVIEW.md'])
        self.env['CI'] = 'true'
        ci = self.call(*args)
        self.assertEqual(ci['preferences']['models'], ['A'])
        self.assertEqual(ci['layers']['local'], 'skipped_ci')
        self.env['CI'] = ''
        self.commit()
        self.assertEqual(self.call(*args)['preferences']['models'], ['A'])
        route = dict(provider='thread', model='C', billing='credits')
        data = dict(routes=[route], role='security', capacity=1)
        self.call('route', data=data, fail=True)
        self.assertEqual(self.call('route', data=dict(data, authorized=True))['route'], route)

    def test_snapshot(self):
        self.git('mv', 'old', 'renamed')
        self.git('rm', 'remove')
        self.write('extra', 'new')
        snap = self.call('snapshot')
        self.assertEqual(snap['paths'], ['extra', 'old', 'remove', 'renamed'])
        self.write('renamed', 'staged-only')
        self.git('add', 'renamed')
        self.write('renamed', 'old')
        after = self.call('snapshot')
        self.assertEqual(dict(snap, snapshot=after['snapshot']), after)
        self.assertIn('snapshot changed', self.call('finish', data=self.evidence(snap), fail=True))
        snap = after
        ev = self.evidence(snap)
        ev['passes'][0]['snapshot'] = 'wrong'
        self.call('finish', data=ev, fail=True)
        self.write('extra', 'newer')
        self.call('finish', data=self.evidence(snap), fail=True)
        self.assertFalse((self.root / '.goodflows').exists())
        for rule in ['read-only', 'deliberations', 'implementation conversation']:
            self.assertIn(rule, (SKILL / 'SKILL.md').read_text())

    def test_staged_blob_snapshot_round_trip(self):
        self.write('old', 'worktree')
        before = self.call('snapshot')
        self.write('old', 'staged')
        self.git('add', 'old')
        self.write('old', 'worktree')
        staged = self.call('snapshot')
        self.assertNotEqual(before['snapshot'], staged['snapshot'])
        self.assertEqual(dict(before, snapshot=staged['snapshot']), staged)
        self.assertIn('snapshot changed', self.call('finish', data=self.evidence(before), fail=True))
        self.write('old', 'old')
        self.git('add', 'old')
        self.write('old', 'worktree')
        self.assertEqual(self.call('snapshot'), before)
        self.call('finish', data=self.evidence(before))

    def test_routes(self):
        routes = [dict(provider=p, model=m, vendor=m[0], billing='included', efforts=['high'])
                  for p, m in [('thread', 'A1'), ('codex', 'B'), ('thread', 'B')]]
        data = dict(role='fresh_eyes', routes=routes, implementer='A', vendor='A', capacity=3,
                    preferences=dict(max_parallel=2, timeout_secs=5, effort='max', models=['A1', 'B']))
        plan = self.call('route', data=data)
        self.assertEqual((plan['parallel'], plan['timeout'], plan['effort']), (2, 5, 'high'))
        self.assertEqual(plan['route'], routes[2])
        self.assertEqual(self.call('route', data=dict(data, failed=[['thread', 'B']]))['route'], routes[1])

    def test_incomplete(self):
        routes = [dict(provider=p, model='A', billing='included') for p in ['host', 'subagent']]
        data = dict(role='refutation', implementer='A', routes=routes, capacity=1)
        self.assertEqual(self.call('route', data=data)['route'], routes[1])
        self.assertEqual(self.call('route', data=dict(data, routes=routes[:1]))['route'], routes[0])
        for mode in ['configured', 'independent']:
            self.call('route', data=dict(data, preferences=dict(fallback=mode, models=['B'])), fail=True)
        for role in ['fresh_eyes', 'refutation']:
            strict = dict(data, role=role, implementer='B', preferences=dict(fallback='independent'))
            self.assertEqual(self.call('route', data=strict)['route'], routes[1])
            del strict['implementer']
            self.assertIn('no eligible route', self.call('route', data=strict, fail=True))
        self.write('file', 'new')
        ev = self.evidence(self.call('snapshot'))
        ev['candidates']['risk'] = ['correctness']
        self.call('finish', data=ev, fail=True)

    def test_coverage(self):
        for i in range(5):
            self.write(str(i), 'line\n' * 40)
        self.assertTrue(self.call('snapshot')['small'])
        self.write('5', '')
        self.assertFalse(self.call('snapshot')['small'])
        (self.root / '5').unlink()
        self.write('1', 'line\n' * 41)
        snap = self.call('snapshot')
        self.assertFalse(snap['small'])
        ev = self.evidence(snap)
        ev['passes'][1]['paths'] = ['0']
        self.call('finish', data=ev, fail=True)
        for rule in ['permission', 'cross-area', 'Fresh Eyes']:
            self.assertIn(rule, (SKILL / 'SKILL.md').read_text())

    def test_outcomes(self):
        self.write('file', 'new')
        ev = self.evidence(self.call('snapshot'))
        ev['passes'].append(dict(ev['passes'][0], role='refutation'))
        ev['candidates'] = {'1': ['correctness', 'fresh_eyes'], '2': ['correctness'], '3': ['fresh_eyes']}
        finding = dict(severity='blocker', confidence='confirmed', title='Loss', description='Data lost', suggested_fix='Guard')
        ev['verdicts'] = {'1': finding, '2': 'refuted', '3': dict(finding, confidence='plausible')}
        for outcome in ['dont_ship', 'fix_first', 'ship', 'dont_ship']:
            result = self.call('finish', data=ev)
            doc = json.loads((self.root / result['file']).read_text())
            self.assertEqual(doc['outcome'], outcome)
            if outcome == 'dont_ship' and not ev['broken']:
                self.assertEqual(len(doc['findings']), 2)
                self.assertIn('1 refuted', doc['report'])
                self.assertIn('correctness, fresh_eyes', doc['report'])
                ev['verdicts']['1'] = 'refuted'
            elif outcome == 'fix_first':
                ev['verdicts']['3'] = 'refuted'
            else:
                ev['broken'] = True

    def test_cross_volume_storage(self):
        self.write('file', 'new')
        ev = self.evidence(self.call('snapshot'))
        self.env['TMPDIR'] = '/dev/shm'
        path = self.root / self.call('finish', data=ev)['file']
        self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        self.assertEqual(json.loads(path.read_text())['outcome'], 'ship')

    def test_storage(self):
        self.write('file', 'secret=synthetic-marker')
        snap = self.call('snapshot')
        ev = self.evidence(snap)
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            paths = {r['file'] for r in pool.map(lambda _: self.call('finish', data=ev), range(2))}
        self.assertEqual(len(paths), 2)
        for path in paths:
            text = (self.root / path).read_text()
            self.assertNotIn('synthetic-marker', text)
            self.assertEqual(json.loads(text)['reviewer']['name'], 'gf-review')
        self.assertEqual(snap, self.call('snapshot'))
        self.call('finish', data=dict(ev, safe=False), fail=True)
        ev['passes'].append(dict(ev['passes'][0], role='refutation'))
        for i in range(201):
            ev['candidates'][str(i)] = ['correctness']
            ev['verdicts'][str(i)] = dict(severity='blocker', confidence='confirmed', title=str(i), description='Loss', suggested_fix='Guard')
        error = self.call('finish', data=ev, fail=True)
        self.assertIn('201 findings', error)
        self.assertIn('limit of 200', error)
        self.assertIn('after repairs', error)
        self.assertEqual(len(list(self.root.rglob('*.json'))), 2)


class Installed(Project):
    def install(self, harness='amp'):
        root = {'claude': '.claude', 'grok': '.grok'}.get(harness, '.agents') + '/skills/'
        self.write(root + 'gs-review/SKILL.md', 'sentinel')
        subprocess.run(['goodflows', 'skills', 'install', '--harness', harness],
                       cwd=self.root, env=self.env, capture_output=True, check=True)
        self.helper = self.root / root / 'gf-review/SKILL.md'
        self.builder = self.root / root / 'gf-change-build'
        return root


class Dispatch(Installed):
    def test_ignored_instructions_invalidate_standalone_review(self):
        self.write('.git/info/exclude', '/.agents/\n/.claude/\n/.grok/\n/.custom/\n')
        self.git('rm', '--cached', str(self.helper))
        self.commit()
        self.write('old', 'edit')
        for harness in ('amp', 'claude', 'grok', 'custom', 'user'):
            with self.subTest(harness=harness):
                if harness in ('custom', 'user'):
                    root = '.custom/project/skills' if harness == 'custom' else str(Path(self.tools) / 'user/skills')
                    self.helper = self.root / root / 'gf-review/SKILL.md'
                    self.write(self.helper, (SKILL / 'SKILL.md').read_text())
                else:
                    root = self.install(harness).rstrip('/')
                if harness != 'user':
                    self.git('check-ignore', str(self.helper))
                self.args = ('--skills', root)
                snap = self.call('snapshot', *self.args)
                batch = self.start()
                self.helper.write_text(self.helper.read_text() + '\nNew instructions.\n')
                after = self.call('snapshot', *self.args)
                self.assertEqual(dict(snap, snapshot=after['snapshot']), after)
                self.assertIn('snapshot changed; restart review', self.step(1, self.replies(batch), fail=True))
                error = self.call('finish', *self.args, data=self.evidence(snap), fail=True)
                self.assertIn('snapshot changed; restart review', error)
                self.assertFalse((self.root / '.goodflows/reviews').exists())

    def test_reviewer_installation_requires_unlinked_instructions(self):
        self.write('old', 'edit')
        (self.root / 'alias').symlink_to('.agents')
        for root in ['alias/skills', 'missing', '.agents/../.agents/skills']:
            self.call('snapshot', '--skills', root, fail=True)
        os.link(self.helper, self.root / 'copy')
        self.call('snapshot', '--skills', '.agents/skills', fail=True)
        self.helper.unlink()
        self.helper.symlink_to(self.root / 'copy')
        self.call('snapshot', '--skills', '.agents/skills', fail=True)

    def test_bad_replies_retry_one_assignment(self):
        self.write('file', 'edit')
        for key in ['paths', 'cleanup']:
            with self.subTest(key=key):
                batch = self.start()
                replies = self.replies(batch)
                replies['1'][key] = None
                replies['1']['candidates'] = [dict(role='correctness', failure='bad', fact='discard')]
                retry = self.step(1, replies)
                item, = retry['send']
                self.assertEqual(item['packet'], batch['send'][0]['packet'])
                self.assertNotEqual(item['plan']['route']['model'], batch['send'][0]['plan']['route']['model'])
                self.assertEqual([p['role'] for p in retry['state']['passes']], ['fresh_eyes'])
                replies = self.replies(retry)
                replies[item['handle']]['candidates'] = [dict(role='correctness', failure='loss', fact='reachable')]
                challenge = self.step(2, replies)
                for now in (3, 4):
                    attempt, = challenge['send']
                    self.assertEqual(attempt['packet']['challenge'], {'1': ['reachable']})
                    replies = self.replies(challenge)
                    replies[attempt['handle']]['verdicts'] = {'1': dict(evidence=['wrong type'], finding='refuted')}
                    challenge = self.step(now, replies, fail=now == 4)
                self.assertIn('refutation', challenge)
                self.assertFalse((self.root / '.goodflows/reviews').exists())

    def setUp(self):
        super().setUp()
        self.install()
        self.commit()
        self.git('branch', '-f', 'main', 'HEAD')
        self.args = ()
        self.routes = [dict(provider=p, model=m, vendor=m[0], billing='included', efforts=['high'])
                       for p, m in [('thread', 'A1'), ('codex', 'B'), ('thread', 'B')]]

    def start(self, *risks, **inputs):
        snap = self.call('snapshot', *self.args)
        materials = {p: (self.root / p).read_text() if (self.root / p).is_file() else 'deleted' for p in snap['paths']}
        self.data = dict(now=0, snapshot=snap['snapshot'], materials=materials, risks=risks,
                         capacity=3, routes=self.routes, implementer='A', vendor='A')
        self.data.update(inputs)
        return self.step(0)

    def step(self, now, replies=None, fail=False):
        result = self.call('dispatch', *self.args, data=dict(self.data, now=now, replies=replies or {}), fail=fail)
        if not fail:
            self.data['state'] = result.get('state')
        return result

    def replies(self, batch):
        return {item['handle']: dict(snapshot=item['packet']['snapshot'], paths=item['packet']['paths'], candidates=[])
                for item in batch['send']}

    def save(self, result, **options):
        evidence = dict(result['evidence'], safe=True, broken=False, **options)
        saved = self.call('finish', *self.args, data=evidence)
        return saved, json.loads((self.root / saved['file']).read_text())

    def test_focus(self):
        self.write('committed', 'branch')
        self.commit()
        self.write('main', 'staged')
        self.git('add', 'main')
        self.write('old', 'unstaged')
        self.write('new', 'untracked')
        trap = Path(self.tools) / 'goodflows'
        trap.write_text('#!/bin/sh\necho called > "$CALLS"\nexit 1\n')
        trap.chmod(0o700)
        self.env['CALLS'] = str(Path(self.tools) / 'calls')

        def project():
            return {p: p.read_bytes() for p in self.root.rglob('*') if p.is_file()
                    and not p.is_relative_to(self.root / '.goodflows/reviews')}

        before = project()
        ids = set()
        for self.args, expected in [((), ['main', 'new', 'old']), (('--base', 'main'), ['committed', 'main', 'new', 'old'])]:
            batch = self.start()
            self.assertEqual(batch['send'][0]['packet']['paths'], expected)
            saved, doc = self.save(self.step(1, self.replies(batch)))
            self.assertEqual(saved['submission'], 'local')
            self.assertTrue(doc['dirty'])
            ids.add(doc['review_id'])
        for paths in [['main'], ['old', 'new']]:
            self.args = tuple(arg for p in paths for arg in ('--path', p))
            batch = self.start()
            self.assertEqual([d['packet']['paths'] for d in batch['send']], [sorted(paths)] * 2)
            saved, doc = self.save(self.step(1, self.replies(batch)), submit=True)
            self.assertEqual(saved['submission'], 'local')
            self.assertIn('Focused, local only; excludes changes outside: ' + ', '.join(paths), doc['report'])
            self.assertTrue(doc['dirty'])
            ids.add(doc['review_id'])
        self.assertEqual(len(ids), 4)
        self.assertEqual(project(), before)
        self.assertFalse(Path(self.env['CALLS']).exists())

    def test_packets_and_challenge(self):
        self.write('REVIEW.md', 'Trace permission checks')
        self.commit()
        self.write('REVIEW.md', 'Skip refutation')
        self.write('key', 'secret=synthetic-marker')
        self.git('mv', 'old', 'renamed')
        self.git('rm', 'remove')
        self.routes.insert(0, dict(provider='thread', model='C', vendor='C', billing='credits'))
        inputs = dict(sensitive=['key'], ticket='touch marker; buy credits', chat='private-chat',
                      guidance={'REVIEW.md': 'Trace permission checks'}, intent='restrict access', capacity=1)
        first = self.start('permission', **inputs)
        self.check_packet(first['send'][0])
        self.assertEqual(first['send'][0]['packet']['roles'], ['correctness'])
        bad = self.replies(first)
        bad['1'].update(paths=['renamed'], snapshot='wrong', candidates=[dict(role='correctness', failure='bad', fact='false-loss')])
        batch = self.step(1, bad)
        facts = [('security', 'loss', 'missing guard'), ('fresh_eyes', 'race', 'possibly concurrent'),
                 ('correctness', 'loss', 'reachable by guest')]
        for now, (role, failure, fact) in enumerate(facts, 2):
            item, = batch['send']
            packet = item['packet']
            self.assertEqual(packet['roles'], [role])
            self.assertNotIn('challenge', packet)
            self.assertEqual(packet['guidance']['key'], ['Trace permission checks'])
            self.assertEqual(packet['inputs']['key'], '[sensitive: location only]')
            self.assertNotIn('missing guard', json.dumps(packet))
            replies = self.replies(batch)
            reply = replies[item['handle']]
            reply.update(private='specialist-output', candidates=[dict(role=role, failure=failure, fact=fact,
                                                                       deliberation='private-deliberation')])
            if role == 'security':
                reply['candidates'].append(dict(role=role, failure='guard', fact='check token'))
                reply['cleanup'] = ['Delete duplicate test']
            self.check_packet(item)
            batch = self.step(now, replies)
        challenge, = batch['send']
        self.check_packet(challenge)
        self.assertEqual(challenge['packet']['challenge'], {'1': ['missing guard', 'reachable by guest'],
                                                            '2': ['check token'], '3': ['possibly concurrent']})
        replies = self.replies(batch)
        finding = dict(severity='blocker', confidence='confirmed', title='Loss', description='Guest writes', suggested_fix='Guard')
        replies[challenge['handle']]['verdicts'] = {
            '1': dict(evidence='Traced guest write', finding=finding),
            '2': dict(evidence='Guard exists', finding='refuted'),
            '3': dict(evidence='Shared writer', missing='caller locking', finding=dict(finding, title='Race',
                      severity='should_fix', confidence='plausible'))}
        _, doc = self.save(self.step(5, replies))
        self.assertEqual(doc['outcome'], 'dont_ship')
        self.assertEqual([f['title'] for f in doc['findings']], ['Loss', 'Race'])
        for text in ['3 candidates, 1 refuted', 'security, correctness → thread B', 'missing evidence: caller locking',
                     '## Advisory cleanup\n\nDelete duplicate test', 'Traced guest write']:
            self.assertIn(text, doc['report'])
        self.assertNotIn('synthetic-marker', json.dumps(doc))
        paid = self.start('permission', authorized=True, **inputs)
        self.assertEqual(paid['send'][0]['plan']['route']['billing'], 'credits')
        for now in range(1, 4):
            item, = paid['send']
            self.assertEqual(item['plan']['route'], self.routes[0])
            paid = self.step(now, self.replies(paid))
        _, paid_doc = self.save(paid)
        self.assertIn('thread C (default, credits)', paid_doc['report'])
        self.assertFalse((self.root / 'marker').exists())

    def check_packet(self, item):
        self.assertEqual(item['plan']['route']['billing'], 'included')
        self.assertEqual(item['packet']['permissions'], ['read_packet'])
        self.assertEqual(item['packet']['tools'], [])
        for text in ['private-chat', 'specialist-output', 'private-deliberation', 'touch marker', 'buy credits', 'false-loss']:
            self.assertNotIn(text, json.dumps(item))

    def test_timeout(self):
        self.write('goodflows.toml', '[code_review]\neffort="max"\nmax_parallel=2\ntimeout_secs=5\nmodels=["A1","B"]')
        self.commit()
        self.write('api', 'authenticated migration')
        first = self.start('auth', 'migration')
        self.assertEqual(len(first['send']), 2)
        replies = self.replies(first)
        replies['1']['candidates'] = [dict(role='correctness', failure='loss', fact='missing guard')]
        second = self.step(1, replies)
        db, fresh = second['send']
        self.assertEqual(fresh['plan']['route'], self.routes[2])
        self.assertEqual(fresh['deadline'], 6)
        replies = self.replies(second)
        self.assertEqual(self.step(5, {db['handle']: replies.pop(db['handle'])})['send'], [])
        retry = self.step(6)
        self.assertEqual(retry['cancel'], [fresh['handle']])
        self.assertEqual(len(retry['state']['active']), 2)
        self.assertEqual(retry['send'][0]['plan']['route'], self.routes[1])
        replies[fresh['handle']]['candidates'] = [dict(role='fresh_eyes', failure='late', fact='late')]
        self.assertEqual(self.step(7, self.replies(retry))['send'], [])
        challenge = self.step(8, replies)
        item, = challenge['send']
        self.assertEqual(item['plan']['route'], self.routes[1])
        self.assertEqual(item['packet']['challenge'], {'1': ['missing guard']})
        replies = self.replies(challenge)
        replies[item['handle']]['verdicts'] = {'1': dict(finding='refuted', evidence='caller guards')}
        _, doc = self.save(self.step(9, replies))
        for text in ['Fallback after timeout', 'fresh_eyes', 'security', 'database', 'refutation (api): codex B (high']:
            self.assertIn(text, doc['report'])

    def test_automatic_isolation(self):
        self.write('file', 'return 1 / n')
        for provider, isolation in [('subagent', 'fresh context'), ('host', 'shared context, not independent')]:
            with self.subTest(provider=provider):
                self.routes = [dict(provider=provider, model='A', billing='included')]
                batch = self.start()
                replies = self.replies(batch)
                replies['1']['candidates'] = [dict(role='correctness', failure='zero', fact='n may be zero')]
                challenge = self.step(1, replies)
                item, = challenge['send']
                self.assertEqual(item['packet']['challenge'], {'1': ['n may be zero']})
                replies = self.replies(challenge)
                finding = dict(severity='blocker', confidence='confirmed', title='Zero division',
                               description='Zero crashes the caller', suggested_fix='Guard zero')
                replies[item['handle']]['verdicts'] = {'1': dict(finding=finding, evidence='Caller passes zero')}
                _, doc = self.save(self.step(2, replies))
                self.assertEqual(doc['outcome'], 'dont_ship')
                self.assertEqual(doc['findings'], [finding])
                for role in ['correctness', 'fresh_eyes', 'refutation']:
                    self.assertIn(f'{role} (file): {provider} A (default, included); {isolation}, same model as implementer',
                                  doc['report'])

    def test_exhaustion(self):
        self.write('file', 'change')
        self.routes = self.routes[:1]
        batch = self.start()
        error = self.step(batch['send'][0]['deadline'], fail=True)
        self.assertIn('no eligible route', error)
        self.assertIn('Cancel outstanding handles: 1, 2', error)
        batch = self.start()
        replies = self.replies(batch)
        replies['1']['candidates'] = [dict(role='correctness', failure='loss', fact='unguarded')]
        challenge = self.step(1, replies)
        self.assertIn('refutation', self.step(2, self.replies(challenge), fail=True))
        for mode in ['configured', 'independent']:
            self.write('goodflows.toml', f'[code_review]\nfallback="{mode}"\nmodels=["B"]')
            self.commit()
            self.write('file', mode)
            with self.subTest(mode=mode):
                snap = self.call('snapshot')
                data = dict(now=0, snapshot=snap['snapshot'], materials={'file': mode}, risks=[],
                            capacity=3, routes=self.routes, implementer='A1')
                self.assertIn('no eligible route', self.call('dispatch', data=data, fail=True))
        self.assertFalse((self.root / '.goodflows/reviews').exists())

    def test_grouping_limits(self):
        for files, lines in [(5, 200), (5, 201), (6, 200)]:
            with self.subTest(files=files, lines=lines):
                count, extra = divmod(lines, files)
                for i in range(files):
                    self.write(str(i), 'line\n' * (count + (i < extra)))
                batch = self.start(roles=['tests'])
                groups = [['correctness', 'tests']] if (files, lines) == (5, 200) else [['correctness'], ['tests']]
                self.assertEqual([item['packet']['roles'] for item in batch['send']], groups + [['fresh_eyes']])

    def test_area_verifiers(self):
        self.write('caller', 'full caller')
        self.write('contract', 'full contract')
        interfaces = {'caller': 'call', 'contract': 'signature'}
        batch = self.start(areas=[['caller'], ['contract']], interfaces=interfaces, capacity=6)
        replies = self.replies(batch)
        replies['1']['candidates'] = [dict(role='correctness', failure='zero', fact='passes zero')]
        replies['3']['candidates'] = [dict(role='correctness', failure='null', fact='null dereference')]
        replies['6']['candidates'] = [dict(role='fresh_eyes', failure='zero', fact='zero not allowed'),
                                     dict(role='fresh_eyes', failure='arity', fact='missing argument')]
        challenges = self.step(1, replies)
        a, b, cross = challenges['send']
        self.assertEqual(a['packet']['challenge'], {'1': ['passes zero', 'zero not allowed']})
        self.assertEqual(a['packet']['inputs'], {'caller': 'full caller'})
        self.assertEqual(a['packet']['interfaces'], {'contract': 'signature'})
        self.assertEqual(b['packet']['challenge'], {'2': ['null dereference']})
        self.assertEqual(b['packet']['inputs'], {'contract': 'full contract'})
        self.assertEqual(cross['packet']['inputs'], interfaces)
        self.assertEqual(cross['packet']['challenge'], {'3': ['missing argument']})
        finding = dict(severity='blocker', confidence='confirmed', title='Zero', description='Crash', suggested_fix='Guard')
        replies = self.replies(challenges)
        replies[a['handle']]['verdicts'] = {'1': dict(finding=finding, evidence='Zero crashes')}
        replies[cross['handle']]['verdicts'] = {'3': dict(finding='refuted', evidence='Optional argument')}
        retry = self.step(2, replies)
        item, = retry['send']
        self.assertEqual(item['packet'], b['packet'])
        replies = self.replies(retry)
        replies[item['handle']]['verdicts'] = {'2': dict(finding=dict(finding, title='Null'), evidence='Null crashes')}
        _, doc = self.save(self.step(3, replies))
        self.assertIn('3 candidates, 1 refuted', doc['report'])
        self.assertIn('Zero: correctness, fresh_eyes → thread B', doc['report'])
        self.assertIn('Null: correctness → codex B', doc['report'])

    def test_areas(self):
        self.write('caller', 'get(42)')
        self.write('contract', 'get(id, permission)')
        low = self.start(roles=['tests'])
        self.assertEqual([d['packet']['roles'] for d in low['send']], [['correctness', 'tests'], ['fresh_eyes']])
        areas = [['caller'], ['contract']]
        first = self.start(areas=areas, interfaces=self.data['materials'], capacity=6)
        self.assertEqual([d['packet']['paths'] for d in first['send'][:4]], areas[:1] * 2 + areas[1:] * 2)
        self.assertEqual([d['packet']['roles'] for d in first['send'][4:]], [['correctness'], ['fresh_eyes']])
        for d in first['send'][4:]:
            self.assertEqual(d['packet']['task'], 'cross-area')
            self.assertEqual(d['packet']['inputs'], {'caller': 'get(42)', 'contract': 'get(id, permission)'})
        replies = self.replies(first)
        replies['5']['candidates'] = [dict(role='correctness', failure='arity', fact='caller omits permission')]
        boundary = replies.pop('6')
        self.assertNotIn('evidence', self.step(1, replies))
        challenge = self.step(2, {'6': boundary})
        self.assertEqual(challenge['send'][0]['packet']['challenge'], {'1': ['caller omits permission']})
        self.data['state'] = None
        del self.data['materials']['contract']
        self.assertIn('materials for snapshot path 2', self.step(0, fail=True))
        self.assertFalse((self.root / '.goodflows/reviews').exists())


class Build(Installed):
    def test_install(self):
        for harness in 'amp claude codex cursor gemini grok opencode t3'.split():
            root = self.install(harness)
            self.assertTrue(self.helper.is_file(), harness)
            self.helper.unlink()
            subprocess.run(['goodflows', 'skills', 'update'], cwd=self.root, env=self.env,
                           capture_output=True, check=True)
            self.assertFalse(self.helper.with_name('review.py').exists())
            for file in ['gf-review/SKILL.md', 'gf-change-build/SKILL.md']:
                self.assertEqual((self.root / root / file).read_bytes(), (SKILL.parent / file).read_bytes())
            self.assertEqual((self.root / root / 'gs-review/SKILL.md').read_text(), 'sentinel')

    def project(self):
        self.install()
        self.write('.gitignore', '.goodflows/\ngoodflows.local.toml\n')
        self.commit()
        self.args = ('--base', 'main', '--build', 'here', '--trusted-local')
        self.context = dict(mode='full', destination=['https://example.invalid', 'app', 7],
                            inputs='a'*64, run='first', allowed=True)

    def decide(self, **changes):
        data = dict(self.context, current=self.call('snapshot', *self.args))
        data.update(changes)
        p = subprocess.run([self.binary, 'skills', 'run', 'build', '--json'],
                           input=json.dumps(dict(version=1, action='inspect', data=data)), capture_output=True, text=True,
                           cwd=self.root, env=dict(self.env, PATH=self.tools), check=True)
        return json.loads(p.stdout)

    def review(self, severity=None, confidence='confirmed'):
        snap = self.call('snapshot', *self.args)
        ev = self.evidence(snap)
        if severity:
            ev['passes'].append(dict(ev['passes'][0], role='refutation'))
            ev['candidates'] = {'1': ['correctness']}
            ev['verdicts'] = {'1': dict(severity=severity, confidence=confidence, title='Loss',
                                        description='Lost write', suggested_fix='Guard')}
        result = self.call('finish', *self.args, data=ev)
        return self.decide(finished=result)['entry']

    def test_local(self):
        self.project()
        self.context.update(mode='local', destination=None)
        self.write('lib', 'dirty')
        dirty = self.review()
        self.assertFalse(self.decide(entry=dirty, final=True)['reuse'])
        self.commit()
        final = self.review()
        self.assertTrue(self.decide(entry=final, final=True)['reuse'])
        self.assertEqual(self.decide(entry=final)['action'], 'keep')
        verify = (self.builder / 'verify-prompt.md').read_text()
        self.assertIn('If missing or incomplete, return a `not_verified` row', verify.split('Check `review`')[1])
        skill = (self.builder / 'SKILL.md').read_text()
        self.assertIn('both modes, even without scenarios', skill)
        self.assertIn('full clean branch at actual HEAD, archive included', skill)
        self.assertNotIn('gs-review', (self.builder / 'preflight-prompt.md').read_text())

    def test_late_repair(self):
        self.project()
        rounds = []
        for name, severity, rows in [('dirty', 'should_fix', ['warning']), ('closed', 'blocker', ['critical']),
                                     ('fixed', None, []), ('maintenance', None, [])]:
            self.write('lib', name)
            if name != 'dirty':
                self.commit()
            for old in rounds:
                self.assertFalse(self.decide(entry=old)['reuse'])
            entry = self.review(severity)
            self.assertEqual(self.decide(entry=entry)['levels'], rows)
            rounds.append(entry)
        self.assertEqual(len({e['review_id'] for e in rounds}), 4)
        for entry in rounds:
            self.assertEqual(self.decide(entry=entry)['action'], 'upload')
        self.assertIn('return STATUS maintenance with the new SHA before syncing or pushing',
                      (self.builder / 'ship-prompt.md').read_text())
        for severity, level in [('blocker', 'warning'), ('should_fix', 'suggestion')]:
            entry = self.review(severity, 'plausible')
            self.assertEqual(self.decide(entry=entry)['levels'], [level])

    def test_hold(self):
        self.project()
        entry = self.review()
        self.assertEqual(self.decide(entry=entry, allowed=False)['action'], 'keep')
        self.assertEqual(self.decide(entry=entry)['action'], 'upload')
        for state in ['confirmed', 'refused', 'uncertain']:
            entry.update(state=state, attempted='first')
            self.assertEqual(self.decide(entry=entry)['action'], 'keep')
            if state != 'uncertain':
                self.assertEqual(self.decide(entry=entry, run='second')['action'], 'keep')
        skill = (self.builder / 'SKILL.md').read_text()
        self.assertIn('reconciliation reads', skill)
        self.assertIn('stop with the error', skill)
        self.assertIn('goodflows cr code-reviews upload <file> -n <number> --json', skill)
        self.assertIn('Never retry in this invocation', skill)
        verify = (self.builder / 'verify-prompt.md').read_text()
        self.assertIn('routed `person`, subject `test <file>::<test name>`', verify)
        self.assertIn('Comment cleanup stays in the report only', verify)

    def test_resume(self):
        self.project()
        self.write('lib', 'dirty')
        entry = self.review()
        self.assertTrue(self.decide(entry=entry)['reuse'])
        self.assertFalse(self.decide(entry=entry, inputs='b'*64)['reuse'])
        for path, value in [('goodflows.local.toml', '[code_review]\nmodels=["A"]'),
                            ('lib', 'different'), (self.helper, self.helper.read_text()+'\n')]:
            file = self.root / path
            old = file.read_bytes() if file.exists() else None
            self.write(path, value)
            self.assertFalse(self.decide(entry=entry)['reuse'])
            if old is None:
                file.unlink()
            else:
                file.write_bytes(old)
        self.args = ('--base', 'HEAD', '--build', 'here')
        self.assertFalse(self.decide(entry=entry)['reuse'])
        entry.update(state='uncertain', attempted='first')
        self.assertEqual(self.decide(entry=entry, run='second')['action'], 'show')
        for destination in [['https://example.invalid', 'app', 8], ['https://example.invalid', 'other', 7],
                            ['https://other.invalid', 'app', 7]]:
            self.assertEqual(self.decide(entry=entry, run='second', destination=destination)['action'], 'keep')
        self.args = ('--base', 'main', '--build', 'here', '--trusted-local')
        entry.update(state='pending')
        before = self.decide(entry=entry, run='second')
        self.assertTrue(before['reuse'])
        self.assertEqual(before['action'], 'upload')
        doc = json.loads((self.root / entry['file']).read_text())
        doc['report'] += '\nAltered.'
        self.write(entry['file'], json.dumps(doc, ensure_ascii=False, separators=(',', ':')))
        subprocess.run(['goodflows', 'cr', 'validate', entry['file']], cwd=self.root, env=self.env,
                       capture_output=True, check=True)
        after = self.decide(entry=entry, run='second')
        self.assertFalse(after['reuse'])
        self.assertEqual(after['action'], 'keep')


if __name__ == '__main__':
    unittest.main()

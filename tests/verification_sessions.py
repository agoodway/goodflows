"""Drive installed verification helpers with scripted controls and a loopback-only index."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from threading import Thread
import unittest


binary = Path(sys.argv.pop(1)).resolve()
os.environ.update(PATH=f'{binary.parent}:{os.environ["PATH"]}', GIT_CONFIG_NOSYSTEM='1',
                  GIT_CONFIG_GLOBAL=os.devnull)


def call(*args):
    return subprocess.check_output(args, text=True)


def verify(action, **data):
    result = subprocess.run([binary, 'skills', 'run', 'verify', '--json'], capture_output=True,
                            env=dict(os.environ, PATH=str(Path('.git/tools').resolve())),
                            input=json.dumps(dict(version=1, action=action, data=data), default=str), text=True)
    event = json.loads(result.stdout)
    if result.returncode:
        raise ValueError(event['message'])
    return event


class Session:
    def __init__(self, scope, environment, scenarios=None, resume=None):
        start = verify('start', scope=scope, environment=environment, resume=resume,
                       scenarios=None if scenarios is None else scenarios.decode())
        self.folder = Path(start['folder'])
        self.commit, self.changed = start['commit'], start['changed']
        self.owner = start['owner']
        self.results = {}

    def send(self, action, **data):
        event = verify(action, folder=self.folder, owner=self.owner, **data)
        if 'row' in event:
            self.results[event['row']['id']] = event['row']
        return event

    def check(self, key, observe, expected, *, isolated, state_ok=False, resource=None, select=None):
        fields = dict(id=key, expected=expected, isolated=isolated, state_ok=state_ok)
        if self.send('check', **fields).get('observe'):
            if resource:
                with resource():
                    value = observe()
            else:
                value = observe()
            self.send('record', **fields, actual=select(value) if select else value)

    def skip(self, key, reason):
        self.send('skip', id=key, reason=reason)

    def finish(self, **data):
        self.send('finish', **data)

    def close(self):
        self.send('close')

    def reusable(self, environment, scenarios):
        return self.send('reusable', environment=environment, scenarios=scenarios.decode())['reusable']

    def blocked(self, required):
        return self.send('blocked', required=required)['blocked']


class Sessions(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.addCleanup(os.chdir, Path.cwd())
        os.chdir(tmp.name)
        call('git', 'init', '-q')
        Path('.gitignore').write_text('.verify/\n')
        self.skills = Path('.agents/skills')
        self.store = Path('.verify/store')
        self.store.parent.mkdir()
        Path('.git/tools').mkdir()
        Path('.git/tools/git').symlink_to(shutil.which('git'))
        self.commands = []
        Path('kv.py').write_text('''import sys, pathlib
p = pathlib.Path('.verify/store')
if sys.argv[1] == 'put': p.write_text('blue')
if sys.argv[1] == 'get': print(p.read_text())
if sys.argv[1] == 'put': print('stored')
''')
        Path('reader.py').write_text("def read(): return open('.verify/store').read()\n")
        call(binary, 'skills', 'install', '--harness', 'codex')
        self.commit()

    def commit(self):
        call('git', 'add', '.')
        call('git', '-c', 'user.name=Test', '-c', 'user.email=test@example.invalid', 'commit', '-qm', 'fixture')

    def helpers(self):
        return dict(Session=Session, safe_set=lambda b: verify('screen', scenarios=b.decode()),
                    adopt=lambda driver, addition, consent: verify('adopt', driver=driver, addition=addition, consent=consent)['result'],
                    driver=lambda available, preferences: available[verify('driver', available=list(available), preferences=preferences)['driver']],
                    inventory=lambda dirs: verify('inventory', dirs=dirs)['features'],
                    affected=lambda base, dirs: verify('affected', base=base, dirs=dirs),
                    flags=lambda dirs: [arg for d in dirs for arg in ('--dir', str(d))])

    def drive(self, command):
        self.commands.append(command)
        if command == 'read':
            return call(sys.executable, '-B', '-c', 'import reader; print(reader.read())').strip()
        return call(sys.executable, 'kv.py', command).strip()

    def test_install_update_and_migration(self):
        for harness, directory in [('codex', '.agents'), ('claude', '.claude'), ('grok', '.grok')]:
            self.skills = Path(directory, 'skills')
            driver = self.skills / 'verify-kv/SKILL.md'
            sentinel = self.skills / 'gs-extra/SKILL.md'
            for p in [driver, sentinel]:
                p.parent.mkdir(parents=True)
                p.write_text('custom')
            call(binary, 'skills', 'install', '--harness', harness)
            call(binary, 'skills', 'update')
            for name in ['gf-verify', 'gf-create-verification', 'gf-maintain-verification']:
                self.assertTrue((self.skills / name / 'SKILL.md').is_file())
            adopt = self.helpers()['adopt']
            self.assertEqual(adopt(driver, '', consent=True), 'compatible')
            self.assertEqual(adopt(driver, 'Run via gf-verify.', consent=False), 'Run via gf-verify.')
            self.assertEqual(driver.read_text(), 'custom')
            adopt(driver, 'Run via gf-verify.', consent=True)
            self.assertIn('custom', driver.read_text())
            self.assertIn('gf-verify', driver.read_text())
            self.assertEqual(sentinel.read_text(), 'custom')

    def test_concurrent_additive_migration(self):
        driver = self.skills / 'verify-kv/SKILL.md'
        driver.parent.mkdir()
        original = 'custom instructions\n' * 50000
        driver.write_text(original)
        additions = [f'Addition {i}.' for i in range(8)]
        adopt = self.helpers()['adopt']
        with ThreadPoolExecutor(max_workers=8) as pool:
            results = list(pool.map(lambda text: adopt(driver, text, True), additions * 2))
        self.assertEqual(results.count('installed'), len(additions))
        content = driver.read_text()
        self.assertTrue(content.startswith(original))
        self.assertCountEqual(content[len(original):].strip().split('\n\n\n'), additions)

    def test_custom_project_migration(self):
        root = Path('tools/.custom/skills')
        driver = root / 'verify-kv/SKILL.md'
        data = dict(skills=root, driver=driver, addition='new controls', consent=True)
        with self.assertRaises(ValueError):
            verify('adopt', **data)
        shutil.copytree(self.skills / 'gf-verify', root / 'gf-verify')
        self.assertEqual(verify('adopt', **dict(data, consent=False))['result'], 'new controls')
        self.assertFalse(driver.exists())
        self.assertEqual(verify('adopt', **data)['result'], 'installed')
        self.assertEqual(driver.read_text(), 'new controls\n')
        with self.assertRaises(ValueError):
            verify('adopt', **dict(data, skills=self.skills))
        Path('alias').symlink_to(root)
        for other in [Path('alias'), root.resolve(), Path('tools/../tools/.custom/skills')]:
            with self.assertRaises(ValueError):
                verify('adopt', **dict(data, skills=other, driver=other / 'verify-kv/SKILL.md'))
        (root / 'linked').hardlink_to(root / 'gf-verify/SKILL.md')
        with self.assertRaises(ValueError):
            verify('adopt', **data)

    def test_migration_stays_inside_project_driver(self):
        adopt = self.helpers()['adopt']
        outside = Path('outside')
        outside.mkdir()
        target = outside / 'SKILL.md'
        target.write_text('unchanged')
        directory = self.skills / 'verify-kv'
        driver = directory / 'SKILL.md'
        directory.symlink_to(outside.resolve())
        with self.assertRaises(ValueError):
            adopt(driver, 'addition', consent=True)
        directory.unlink()
        directory.mkdir()
        driver.symlink_to(target.resolve())
        for path in [driver, target, directory]:
            with self.assertRaises(ValueError):
                adopt(path, 'addition', consent=True)
        driver.unlink()
        driver.hardlink_to(target)
        with self.assertRaises(ValueError):
            adopt(driver, 'addition', consent=True)
        self.assertEqual(target.read_text(), 'unchanged')

    def maps(self, commands):
        h = self.helpers()
        dirs = []
        for app, actions in [('kv', commands), ('reader', ['read']), ('ios', ['launch'])]:
            driver = self.skills / f'verify-{app}/SKILL.md'
            directory = Path('external') if app == 'reader' else driver.parent / 'features'
            dirs.append(directory)
            h['adopt'](driver, f'---\nname: verify-{app}\ndescription: Drive {app}\n---\nRun gf-verify with {directory}.', consent=True)
            directory.mkdir(exist_ok=True)
            for action in actions:
                recipe = directory / f'{action}.md'
                if not recipe.exists():
                    recipe.write_text(f'---\nid: "{action}"\npaths: ["{app}.py"]\n---\n# {action}\nDrive {action} using disposable store.\n')
        return dirs

    def test_full_discovery(self):
        h = self.helpers()
        for actions in [['put', 'get'], ['put', 'get', 'list']]:
            if 'list' in actions:
                with open('kv.py', 'a') as f:
                    f.write("if sys.argv[1] == 'list': print('key')\n")
            dirs = self.maps(actions)
            self.assertEqual(set(h['inventory'](dirs)), set(actions + ['read', 'launch']))
            run = h['Session']('audit', 'seed')
            self.commands.clear()
            for command in actions + ['read']:
                run.check(command, lambda: self.drive(command), {'put': 'stored', 'list': 'key'}.get(command, 'blue'), isolated=True)
            run.skip('launch', 'missing iOS simulator')
            self.assertEqual(self.commands, actions + ['read'])
            self.assertEqual([r['result'] for r in run.results.values()], ['passed'] * len(self.commands) + ['not_run'])
            self.assertTrue((self.skills / 'verify-ios/SKILL.md').exists())

    def test_safety(self):
        h = self.helpers()
        run = h['Session']('mobile', 'seed')
        for target in ['production', 'unknown', 'unapproved provision', 'raw logger']:
            run.check(target, lambda: self.drive('put'), 'stored', isolated=False)
        self.assertFalse(self.commands)
        raw = 'token=syntheticCanary42 address=privateCanary99'

        @contextmanager
        def target():
            self.store.touch()
            try:
                yield
            finally:
                self.store.unlink()

        def observe():
            self.assertTrue(self.store.exists())
            return 'blue ' + raw

        run.check('safe', observe, 'blue', isolated=True, resource=target, select=lambda value: value.split()[0])
        self.assertFalse(self.store.exists())
        run.check('unsafe', lambda: raw, 'blue', isolated=True, resource=target)
        self.assertFalse(self.store.exists())
        run.check('empty', lambda: ' ', ' ', isolated=True)
        self.assertIn('capture nonempty', run.results['empty']['reason'])
        self.assertIn('select a safe field', run.results['unsafe']['reason'])
        run.check('expectation', lambda: 'blue', raw, isolated=True)
        self.assertIn('placeholder', run.results['expectation']['reason'])
        h['safe_set'](b'Assert token=REDACTED is displayed.')
        for text in ['token=REDACTED&mode=test', 'token=REDACTED, status=ok']:
            h['safe_set'](text.encode())
            run.check('fields', lambda: text, text, isolated=True)
            self.assertEqual(run.results['fields']['result'], 'passed')
        with self.assertRaises(ValueError):
            h['safe_set'](b'token=REDACTED.canary')
        run.check('redacted', lambda: 'token=REDACTED', 'token=REDACTED', isolated=True)
        self.assertEqual(run.results['redacted']['result'], 'passed')
        self.assertEqual(run.results['empty']['result'], 'not_run')
        self.assertEqual(run.results['safe']['result'], 'passed')
        self.assertNotEqual(run.results['unsafe']['result'], 'passed')
        before = list(Path('.verify').rglob('*'))
        with self.assertRaisesRegex(ValueError, 'safe replacement'):
            h['Session']('secret', 'seed', scenarios=raw.encode())
        self.assertEqual(before, list(Path('.verify').rglob('*')))
        for path in before:
            if path.is_file():
                self.assertNotIn('Canary', path.read_text())

    def test_decoded_ids_before_checkpoint(self):
        run = Session('standalone', 'seed')
        checkpoint = run.folder / 'progress.json'
        before = checkpoint.read_bytes()
        for key in ['token="syntheticCanary42"', '"password": "syntheticCanary42"']:
            with self.assertRaisesRegex(ValueError, 'Input withheld') as error:
                run.skip(key, 'missing simulator')
            self.assertNotIn('Canary', str(error.exception))
            self.assertEqual(checkpoint.read_bytes(), before)
        keys = [1, 'mobile', 'token="REDACTED"']
        for key in keys:
            run.skip(key, 'missing simulator')
        self.assertEqual(list(run.results), keys)
        self.assertEqual([r['id'] for r in json.loads(checkpoint.read_bytes())['results']], keys)

    def test_diagnostics_before_checkpoint(self):
        run = self.helpers()['Session']('diagnostics', 'seed')
        for reason in ['token=syntheticCanary42', 'é' * 2049]:
            run.skip(1, reason)
            run.skip(2, reason)
            rows = json.loads((run.folder / 'progress.json').read_text())['results']
            self.assertEqual(len(rows), 2)
            for row in rows:
                self.assertEqual(row['result'], 'not_run')
                self.assertNotIn('Canary', row['reason'])
                self.assertTrue(0 < len(row['reason'].encode()) <= 4096)

    def test_one_combined_run(self):
        h = self.helpers()
        for source in ['intent', 'diff']:
            meta = 'change: "test"\nspecs: uncommitted' if source == 'intent' else 'branch: "topic"\nbase: "main"\nrevision: "abcdef0"'
            text = f'---\nformat: qa-scenarios/2\nsource: {source}\n{meta}\nreview: null\nscenarios:\n'
            body = '\n## Scenarios\n'
            for i, name in enumerate(['Shared', 'Wrong', 'Mobile'], 1):
                text += f'  - id: {i}\n    name: "{name}"\n    priority: must\n'
                if source == 'intent':
                    text += '    covers: [{capability: "kv", requirement: "Read", implied: true}]\n'
                expected = ['stored blue', 'red', 'mobile screen'][i - 1]
                body += f'\n### {i}. {name} (Must)\n\n1. Drive {name}.\n   - Expect: {expected}.\n'
            data = (text + '---\n' + body).encode()
            if source == 'diff':
                Path('dirty').touch()
            run = h['Session']('kv', 'seed', scenarios=data)
            drivers = {'current': self.fail, 'preferred': self.drive}
            drive = h['driver'](drivers, ['unreachable', 'preferred'])
            run.check(1, lambda: drive('put') + ' ' + drive('read'), 'stored blue', isolated=True)
            run.check(2, lambda: drive('get'), 'red', isolated=True)
            run.skip(3, 'missing simulator')
            features = [dict(id=name, entry_point=name, result='failed' if name == 'get' else 'passed')
                        for name in self.commands[-3:]]
            drift = ['get returned an unexpected value']
            run.finish(features=features, drift=drift)
            notes = (run.folder / 'run.md').read_text()
            for key, value in [('features', features), ('drift', drift)]:
                self.assertEqual(json.loads(notes.split('\n' + key + ': ')[1].splitlines()[0]), value)
            self.assertEqual((run.folder / 'scenarios.md').read_bytes(), data)
            self.assertEqual([r['result'] for r in run.results.values()], ['passed', 'failed', 'not_run'])
            self.assertEqual(run.commit, call('git', 'rev-parse', 'HEAD').strip())
            self.assertEqual(bool(run.changed), source == 'diff')
            call(binary, 'cr', 'validate', run.folder)
            self.assertEqual((run.folder / run.results[1]['evidence'][0]).read_text(), 'stored blue')
            if source == 'diff':
                Path('dirty').unlink()
                self.assertFalse(run.reusable('seed', data))
                Path('dirty').touch()
            self.assertEqual(run.reusable('seed', data), source == 'intent')
            self.assertFalse(run.reusable('seed', data + b'\n'))
            self.assertFalse(run.reusable('changed seed', data))
            run.skip(1, 'lost control')
            self.assertFalse(run.reusable('seed', data))
            self.assertFalse((run.folder / 'run.md').exists())
            long = 'é' * 3000
            run.check(1, lambda: long, 'stored blue', isolated=True)
            self.assertLessEqual(len(run.results[1]['reason'].encode()), 4096)
            self.assertIn(long, (run.folder / run.results[1]['evidence'][0]).read_text())
            run.finish()
            self.assertEqual(run.reusable('seed', data), source == 'intent')
            (run.folder / run.results[1]['evidence'][0]).write_text('altered')
            self.assertFalse(run.reusable('seed', data))
        self.assertEqual(self.commands, ['put', 'read', 'get'] * 2)

    read_set = b'''---
format: qa-scenarios/2
source: intent
change: test
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: Read
    priority: must
    covers: [{capability: kv, requirement: Read, implied: true}]
---

## Scenarios

### 1. Read (Must)

1. Read.
   - Expect: blue.
'''

    def test_resume_requires_new_finish(self):
        run = Session('test', 'seed', self.read_set)
        run.check(1, lambda: 'blue', 'blue', isolated=True)
        run.finish()
        run.close()
        resumed = Session('test', 'seed', self.read_set, run.folder)
        self.assertEqual(resumed.folder, run.folder)
        self.assertFalse(resumed.reusable('seed', self.read_set))
        resumed.check(1, self.fail, 'blue', isolated=True, state_ok=True)
        self.assertFalse(resumed.reusable('seed', self.read_set))
        resumed.finish()
        self.assertTrue(resumed.reusable('seed', self.read_set))

    def test_invalid_refinish_preserves_proof(self):
        run = Session('test', 'seed', self.read_set)
        run.check(1, lambda: 'blue', 'blue', isolated=True)
        run.finish()
        notes = run.folder / 'run.md'
        original = notes.read_bytes()
        with self.assertRaisesRegex(ValueError, 'validation'):
            run.finish(features='invalid')
        self.assertEqual(notes.read_bytes(), original)
        self.assertTrue(run.reusable('seed', self.read_set))
        run.finish(features=[])
        self.assertTrue(run.reusable('seed', self.read_set))

    def test_staged_identity(self):
        data = self.read_set

        def stage(content):
            Path('tracked').write_text(content)
            call('git', 'add', 'tracked')
            Path('tracked').write_text('disk')

        stage('one')
        run = Session('test', 'seed', data)
        run.check(1, lambda: 'blue', 'blue', isolated=True)
        run.close()
        resumed = Session('test', 'seed', data, run.folder)
        with self.assertRaisesRegex(ValueError, 'owned'):
            Session('test', 'seed', data, run.folder)
        with self.assertRaises(ValueError):
            run.skip(1, 'stale owner')
        resumed.check(1, self.fail, 'blue', isolated=True, state_ok=True)
        resumed.close()
        stage('two')
        fresh = Session('test', 'seed', data, run.folder)
        self.assertNotEqual(fresh.folder, run.folder)
        fresh.check(1, lambda: 'red', 'blue', isolated=True, state_ok=True)
        fresh.finish()
        call(binary, 'cr', 'validate', fresh.folder)
        self.assertEqual(fresh.results[1]['result'], 'failed')
        self.assertIn('red', (fresh.folder / 'run.md').read_text())
        self.assertEqual((run.folder / run.results[1]['evidence'][0]).read_text(), 'blue')
        stage('three')
        with self.assertRaises(ValueError):
            fresh.finish()

    def test_checkpoint_requires_exclusive_owner_and_matching_proof(self):
        Session = self.helpers()['Session']
        for damage in ['missing hashes', 'wrong expectation', 'missing set', 'wrong path', 'legacy']:
            run = Session('put', 'seed', scenarios=b'reviewed')
            run.check(1, lambda: 'stored', 'stored', isolated=True)
            with self.assertRaisesRegex(ValueError, 'owned'):
                Session('put', 'seed', scenarios=b'reviewed', resume=run.folder)
            run.close()
            path = run.folder / 'progress.json'
            checkpoint = json.loads(path.read_text())
            if damage == 'legacy':
                del checkpoint['index']
            if damage == 'missing hashes':
                checkpoint['hashes'].clear()
            if damage == 'missing set':
                del checkpoint['hashes']['scenarios.md']
            if damage == 'wrong path':
                checkpoint['results'][0]['evidence'] = ['scenarios.md']
            path.write_text(json.dumps(checkpoint))
            resumed = Session('put', 'seed', scenarios=b'reviewed', resume=run.folder)
            if damage == 'legacy':
                self.assertNotEqual(run.folder, resumed.folder)
            self.assertTrue(resumed.blocked([1]))
            expected = 'wrong' if damage == 'wrong expectation' else 'stored'
            self.commands.clear()
            resumed.check(1, lambda: self.drive('put'), expected, isolated=True, state_ok=True)
            self.assertEqual(self.commands, ['put'])
            self.assertEqual(resumed.blocked([1]), expected == 'wrong')

    def test_checkout_and_proof_must_stay_stable(self):
        Session = self.helpers()['Session']
        Path('.gitignore').write_text('')
        with self.assertRaisesRegex(ValueError, '.gitignore'):
            Session('put', 'seed')
        self.assertFalse(Path('.verify/shared').exists())
        call('git', 'restore', '.gitignore')
        Path('link').symlink_to('kv.py')
        with self.assertRaisesRegex(ValueError, 'fingerprint'):
            Session('put', 'seed')
        Path('link').unlink()
        for moment in ['before', 'during', 'after', 'proof']:
            run = Session('put', 'seed')
            edit = Path('edit')

            def observe():
                self.assertNotEqual(moment, 'before')
                if moment == 'during':
                    edit.touch()
                return 'stored'

            if moment == 'before':
                edit.touch()
            if moment in ['before', 'during']:
                with self.assertRaisesRegex(ValueError, 'checkout changed'):
                    run.check(1, observe, 'stored', isolated=True)
                self.assertFalse(json.loads((run.folder / 'progress.json').read_text())['results'])
            else:
                run.check(1, observe, 'stored', isolated=True)
                if moment == 'after':
                    edit.touch()
                else:
                    (run.folder / run.results[1]['evidence'][0]).write_text('wrong')
                with self.assertRaisesRegex(ValueError, 'fresh run'):
                    run.finish()
            edit.unlink(missing_ok=True)

    def test_resume(self):
        h = self.helpers()
        Session = h['Session']
        self.store.write_text('blue')
        drive = h['driver']({'current': self.drive}, [])
        single = Session('get', 'seed')
        single.check('get', lambda: drive('get'), 'blue', isolated=True)
        self.assertEqual(self.commands, ['get'])
        self.assertFalse((single.folder / 'scenarios.md').exists())
        for change in ['none', 'code', 'dirty', 'untracked', 'seed', 'proof', 'store']:
            self.commands.clear()
            if change == 'untracked':
                Path('config').write_text('one')
            run = Session('regression', 'seed')
            run.check('put', lambda: self.drive('put'), 'stored', isolated=True)
            run.close()
            if change in ['code', 'dirty']:
                with open('kv.py', 'a') as f:
                    f.write('# new implementation\n')
            if change == 'untracked':
                Path('config').write_text('two')
            if change == 'proof':
                (run.folder / run.results['put']['evidence'][0]).unlink()
            if change == 'store':
                self.store.unlink()
            resumed = Session('regression', 'new' if change == 'seed' else 'seed', resume=run.folder)
            resumed.check('put', lambda: self.drive('put'), 'stored', isolated=True, state_ok=self.store.exists())
            resumed.check('get', lambda: self.drive('get'), 'blue', isolated=True)
            self.assertEqual(self.commands, ['put'] * (1 if change == 'none' else 2) + ['get'])
            self.assertEqual(list(resumed.results), ['put', 'get'])

    def test_drift_and_publication(self):
        h = self.helpers()
        dirs = self.maps(['put', 'get'])
        self.commit()
        Path('utility').touch()
        with open('kv.py', 'a') as f:
            f.write('# refactor\n')
        report = h['affected']('HEAD', dirs)
        self.assertEqual(report['unmapped'], ['utility'])
        self.assertEqual({row['id'] for row in report['affected']}, {'put', 'get'})
        with open('kv.py', 'a') as f:
            f.write("if sys.argv[1] == 'list': print('key')\n")
        self.assertEqual({'put', 'get', 'list'} - set(h['inventory'](dirs)), {'list'})
        self.maps(['put', 'get', 'list'])
        run = h['Session']('targeted', 'seed')
        run.check('list', lambda: self.drive('list'), 'key', isolated=True)
        self.assertEqual(self.commands, ['list'])
        self.assertIn('list.md', call('git', 'status', '--short', '-uall'))
        requests = []

        class Index(BaseHTTPRequestHandler):
            def do_POST(self):
                requests.append(json.loads(self.rfile.read(int(self.headers['Content-Length']))))
                self.send_response(201)
                self.end_headers()
                self.wfile.write(b'{"data":{"version":1}}')

        with HTTPServer(('127.0.0.1', 0), Index) as server:
            Thread(target=server.serve_forever, daemon=True).start()
            try:
                Path('goodflows.toml').write_text('[reporting]\nproject="demo"\n[[jobs]]\nname="ci"\ncommand="false"\n')
                self.commit()
                self.assertNotEqual(run.commit, call('git', 'rev-parse', 'HEAD').strip())
                env = dict(PATH=os.environ['PATH'], GOODFLOWS_API_KEY='synthetic-token',
                           GOODFLOWS_URL=f'http://127.0.0.1:{server.server_port}')

                def publish():
                    h['inventory'](dirs)
                    subprocess.run([binary, 'features', 'sync', *h['flags'](dirs)], env=env, check=True)

                dirs[1].rename('away')
                with self.assertRaisesRegex(ValueError, 'external'):
                    publish()
                self.assertFalse(requests)
                Path('away').rename(dirs[1])
                publish()
                self.assertEqual(len(requests), 1)
                self.assertEqual({f['id'] for f in requests[0]['features']}, {'list', 'put', 'get', 'read', 'launch'})
                run.close()
                fresh = h['Session']('targeted', 'seed', resume=run.folder)
                fresh.check('list', lambda: self.drive('list'), 'key', isolated=True, state_ok=True)
                self.assertEqual(self.commands, ['list', 'list'])
            finally:
                server.shutdown()

    def test_failed_analysis(self):
        h = self.helpers()
        dirs = self.maps(['put', 'get'])
        self.commit()
        (dirs[0] / 'get.md').write_text('---\nid: []\n---\n')
        Path('kv.py').write_text("print('wrong')\n")
        report = h['affected']('HEAD', dirs)
        self.assertIn('get.md', report['error'])
        self.assertIn('kv.py', report['inspect'])
        run = h['Session']('get', 'seed')
        run.check('get', lambda: self.drive('get'), 'blue', isolated=True)
        run.skip('mobile', 'missing simulator')
        self.assertEqual(run.results['get']['result'], 'failed')
        self.assertTrue(run.blocked(['get']))
        call('git', 'restore', 'kv.py', dirs[0] / 'get.md')
        self.store.write_text('blue')
        run = h['Session']('get', 'seed')
        run.check('get', lambda: self.drive('get'), 'blue', isolated=True)
        run.skip('mobile', 'missing simulator')
        self.assertFalse(run.blocked(['get']))
        self.assertEqual(run.results['mobile']['result'], 'not_run')


if __name__ == '__main__':
    unittest.main()

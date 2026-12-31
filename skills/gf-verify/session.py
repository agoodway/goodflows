"""Local helpers for verification skills. Project adapters supply only reviewed, safe observations."""

from contextlib import nullcontext
import datetime
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
import weakref


def adopt(driver, addition, *, consent):
    """Install a new driver or append a reviewed migration, never replace custom work."""
    root = Path(__file__).absolute().parent.parent
    parts = driver.absolute().relative_to(root).parts
    if (len(parts) != 2 or not parts[0].startswith('verify-') or parts[1] != 'SKILL.md'
            or root.resolve() != root or driver.parent.is_symlink() or driver.is_symlink()
            or driver.exists() and (not driver.is_file() or driver.stat().st_nlink != 1)):
        raise ValueError('Choose a regular project driver under the installed skills root without links')
    if not addition or (driver.exists() and addition in driver.read_text()):
        return 'compatible'
    if not consent:
        return addition
    driver.parent.mkdir(parents=True, exist_ok=True)
    with open(driver, 'a', opener=lambda p, flags: os.open(p, flags | getattr(os, 'O_NOFOLLOW', 0))) as file:
        if file.tell():
            file.write('\n\n')
        file.write(addition + '\n')
    return 'installed'


def flags(dirs):
    return [arg for directory in dirs for arg in ('--dir', str(directory))]


def inventory(dirs):
    report = subprocess.run(['goodflows', 'features', 'validate', '--json', *flags(dirs)],
                            capture_output=True, text=True)
    event = json.loads(report.stdout)
    if report.returncode or event['skipped']:
        errors = event['errors'] + [e for f in event['files'] for e in f['errors'] + f['warnings']]
        raise ValueError('\n'.join(errors))
    return event['features']


def git(*args):
    return subprocess.check_output(['git', *args])


def affected(base, dirs):
    report = subprocess.run(['goodflows', 'features', 'affected', '--base', base, '--json', *flags(dirs)],
                            capture_output=True, text=True)
    if not report.returncode:
        return json.loads(report.stdout)
    try:
        ancestor = git('merge-base', 'HEAD', base).strip()
        paths = git('diff', '--no-renames', '--name-only', '-z', ancestor, '--')
        paths += git('ls-files', '-zo', '--exclude-standard')
        inspect = paths.decode().split('\0')[:-1]
    except subprocess.CalledProcessError:
        inspect = None
    return {'error': report.stdout or report.stderr, 'inspect': inspect}


def digest(data):
    return sha256(data).hexdigest()


def checkout():
    commit = git('rev-parse', 'HEAD').decode().strip()
    status = git('status', '--porcelain', '-z', '-uall', '--no-renames')
    paths = [row[3:].decode() for row in status.split(b'\0') if row]
    tree = sha256(status)
    for name in paths:
        path = Path(name)
        if path.is_symlink() or path.is_dir():
            return commit, paths, None  # A link or submodule can change independently.
        if path.exists():
            tree.update(path.stat().st_mode.to_bytes(4, 'big'))
            tree.update(sha256(path.read_bytes()).digest())
    return commit, paths, tree.hexdigest()


def now():
    return datetime.datetime.now(datetime.timezone.utc)


def driver(available, preferences):
    return next((available[name] for name in preferences if name in available), available['current'])


def safe_set(data):
    """Backstop after the caller's contextual privacy review, not a general secret detector."""
    if re.search(rb'''(?i)(?:(?:password|token|api[_-]?key|secret)["']?\s*[:=]\s*["']?|bearer\s+)(?!REDACTED(?:[\s"'`&,;]|$))[\w.-]{8,}|-----BEGIN [^\n]*PRIVATE KEY''', data):
        raise ValueError('Scenario input withheld. Request a safe replacement through the applicable approval process')


class Session:
    """One owner, serial controls, one text observation per journey. No network or upload."""

    def __init__(self, scope, environment, *, scenarios=None, resume=None):
        if scenarios is not None:
            safe_set(scenarios)
        self.commit, self.changed, tree = checkout()
        if not tree:
            raise ValueError('Cannot fingerprint links or submodules; use a clean checkout')
        self.identity = [scope, environment, self.commit, tree, digest(scenarios or b'')]
        self.results = {}
        self.hashes = {}
        self.pending = {}
        self.finalized = None
        if resume and environment and Path(resume).is_dir():
            self.folder = Path(resume)
            self.claim()
            try:
                saved = json.loads((self.folder / 'progress.json').read_text())
                hashes = saved['hashes']
                passed = {r['id']: r for r in saved['results'] if r['result'] == 'passed'}
                required = {self.proof_name(key) for key in passed}
                if scenarios is not None:
                    required.add('scenarios.md')
                if (saved['identity'] == self.identity and required <= hashes.keys()
                        and hashes.get('scenarios.md') == (digest(scenarios) if scenarios is not None else None)
                        and all(row['evidence'] == [self.proof_name(key)] for key, row in passed.items())
                        and self.intact(hashes)):
                    self.started = saved['started']
                    self.hashes = {name: hashes[name] for name in required}
                    self.pending = passed
                    return
            except (OSError, ValueError, KeyError, TypeError, AttributeError):
                pass
            self.close()
        start = now()
        self.started = start.isoformat()
        self.folder = Path('.verify/shared') / start.strftime('%Y%m%dT%H%M%S%fZ')
        self.claim()
        if scenarios is not None:
            self.save('scenarios.md', scenarios)

    def claim(self):
        if (self.folder.absolute().parent != Path.cwd() / '.verify/shared'
                or self.folder.resolve() != self.folder.absolute()
                or subprocess.run(['git', 'check-ignore', '-q', str(self.folder) + '/']).returncode):
            raise ValueError('Use an ignored .verify/shared run folder; add /.verify/ to .gitignore first')
        self.folder.mkdir(parents=True, exist_ok=True)
        if any(p.is_symlink() or not p.is_file() or p.stat().st_nlink != 1 for p in self.folder.iterdir()):
            raise ValueError('Run folder contains links or unexpected entries; start a fresh run')
        self.owner = (self.folder / '.owner').open('a+b')
        self.close = weakref.finalize(self, self.owner.close)
        try:
            if os.name == 'nt':
                import msvcrt
                msvcrt.locking(self.owner.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(self.owner, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            self.owner.close()
            raise ValueError('Run already owned; wait for the other driver to finish') from None

    def stable(self):
        if self.owner.closed or checkout() != (self.commit, self.changed, self.identity[3]):
            raise ValueError('Owner or checkout changed; start a fresh run')

    def proof_name(self, key):
        return digest(str(key).encode()) + '.txt'

    def save(self, name, content):
        self.stable()
        self.invalidate()
        (self.folder / name).write_bytes(content)
        self.hashes[name] = digest(content)

    def invalidate(self):
        self.finalized = None
        self.hashes.pop('run.md', None)
        (self.folder / 'run.md').unlink(missing_ok=True)

    def intact(self, hashes):
        return all(Path(name).name == name and not (self.folder / name).is_symlink()
                   and (self.folder / name).is_file() and digest((self.folder / name).read_bytes()) == value
                   for name, value in hashes.items())

    def record(self, key, result, reason, evidence, step=None):
        self.stable()
        for value in (key, result, step, *evidence):
            safe_set(str(value).encode())
        if reason is not None:
            try:
                safe_set(reason.encode())
            except ValueError:
                result, reason, evidence, step = 'not_run', 'Unsafe diagnostic withheld; supply a safe summary', [], None
            if len(reason.encode()) > 4096:
                reason = 'Diagnostic exceeds 4096 bytes; supply a shorter summary'
        safe_set(json.dumps(self.identity).encode())
        self.invalidate()
        self.pending.pop(key, None)
        self.results[key] = dict(id=key, result=result, reason=reason, evidence=evidence, failed_step=step)
        progress = dict(identity=self.identity, started=self.started, hashes=self.hashes,
                        results=[*self.pending.values(), *self.results.values()])
        (self.folder / 'progress.json').write_text(json.dumps(progress))
        print(f'{key}: {result}', flush=True)

    def skip(self, key, reason):
        self.record(key, 'not_run', reason, [])

    def check(self, key, observe, expected, *, isolated, state_ok=False, step='1',
              resource=nullcontext, select=None):
        if isolated is not True:
            self.skip(key, 'No approved isolated control with safe capture')
            return
        self.stable()
        name = self.proof_name(key)
        if (state_ok and key in self.pending and expected.strip() and self.intact(self.hashes)
                and self.hashes[name] == digest(expected.encode())):
            self.record(key, 'passed', None, [name])
            return
        with resource():
            actual = observe()
            if select:
                actual = select(actual)
        try:
            safe_set((actual or '').encode())
        except ValueError:
            self.skip(key, 'Unsafe observation withheld; select a safe field before capture')
            return
        try:
            safe_set(expected.encode())
        except ValueError:
            self.skip(key, 'Unsafe expectation withheld; supply a reviewed placeholder')
            return
        if not actual or not actual.strip():
            self.skip(key, 'Empty observation; capture nonempty safe proof of the expected outcome')
            return
        if actual == expected:
            self.save(name, actual.encode())
            self.record(key, 'passed', None, [name])
        else:
            detail = f'Expected {expected}; observed {actual}'.encode()
            self.save(name, detail)
            reason = detail.decode() if len(detail) <= 4096 else 'Mismatch; see evidence for expected and observed values'
            self.record(key, 'failed', reason, [name], str(step))

    def blocked(self, required):
        return any(self.results.get(key, {}).get('result') != 'passed' for key in required)

    def finish(self, *, features=(), drift=()):
        self.stable()
        self.invalidate()
        if not self.intact(self.hashes):
            raise ValueError('Proof or checkout changed; start a fresh run')
        if 'scenarios.md' not in self.hashes:
            return
        coverage = [f'features: {json.dumps(features)}', f'drift: {json.dumps(drift)}']
        safe_set('\n'.join(coverage).encode())
        lines = ['---', 'format: "verify-run-notes/1"', f'commit: "{self.commit}"',
                 f'dirty: {json.dumps(bool(self.changed))}', f'changed_files: {json.dumps(self.changed)}',
                 f'started_at: "{self.started}"', f'finished_at: "{now().isoformat()}"', 'results:']
        index = []
        for row in self.results.values():
            lines.append('  - ' + json.dumps(row))
            index.append(f"- {row['id']}: {row['result']} {row['reason'] or ''} {' '.join(row['evidence'])}")
        self.save('run.md', '\n'.join(lines + coverage + ['---', '', '# Verification', *index, '']).encode())
        subprocess.run(['goodflows', 'cr', 'validate', self.folder], check=True)
        self.finalized = json.dumps([self.results, self.hashes])

    def reusable(self, environment, scenarios):
        safe_set(scenarios)
        commit, changed, _ = checkout()
        return bool(not self.owner.closed and environment and not changed and not self.changed and commit == self.commit
                    and self.identity[1] == environment and self.hashes.get('scenarios.md') == digest(scenarios)
                    and self.finalized == json.dumps([self.results, self.hashes]) and self.intact(self.hashes)
                    and not subprocess.run(['goodflows', 'cr', 'validate', self.folder]).returncode)

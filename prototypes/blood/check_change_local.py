"""Exercise offline change commands in a disposable checkout without a server."""

from datetime import datetime, timezone
from hashlib import sha256
import json
from pathlib import Path
from shutil import rmtree
import subprocess
import sys
from tempfile import TemporaryDirectory


here = Path(__file__).resolve().parent
binary = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else here / 'goodflows'
root = next(p for p in here.parents if (p / 'Cargo.toml').exists())
rust = root / 'target/debug/goodflows'
backup = root / '.amp/in/orb-backup'
backup.mkdir(parents=True, exist_ok=True)


def git(*args):
    return subprocess.check_output(['git', *args], cwd=repo, text=True).strip()


def run(*args, ok=True):
    result = subprocess.run([binary, 'change', *args, '--json'], cwd=repo,
                            text=True, capture_output=True, timeout=15)
    assert result.returncode in ((0,) if ok else (1, 2)), result
    return json.loads(result.stdout)


def compare_validation(*ids):
    for flags in [[], ['--json']]:
        args = ['change', 'validate', '--local', *ids, *flags]
        expected, actual = [subprocess.run([exe, *args], cwd=repo, text=True,
                                           capture_output=True, timeout=15)
                            for exe in (rust, binary)]
        assert expected.returncode == actual.returncode == 1, (expected, actual)
        if flags:
            assert json.loads(expected.stdout) == json.loads(actual.stdout), (expected, actual)
        else:
            assert expected.stdout == actual.stdout, (expected.stdout, actual.stdout)


def archive(ok=False):
    event = run('archive', 'add-login', '--local', ok=ok)
    if not ok:
        assert change.is_dir() and spec.read_text() == original
    return event


with TemporaryDirectory(dir=backup) as tmp:
    repo = Path(tmp)
    git('init', '-q', '-b', 'main')
    changes = repo / 'goodflows/changes'
    change = changes / 'add-login'
    doc = change / 'change.md'
    delta = change / 'specs/auth/spec.md'
    qa = change / 'qa-scenarios.md'
    spec = repo / 'goodflows/specs/auth/spec.md'
    stamp = change / 'verification.md'
    spec.parent.mkdir(parents=True)
    delta.parent.mkdir(parents=True)
    original = '''# Auth

## Requirements

### Requirement: Login
Sign in.

### Requirement: Sign out
End one session.

### Requirement: Remember me
A checkbox.

## Notes

Keep this.
'''
    spec.write_text(original)
    deleted = repo / 'gone'
    deleted.touch()
    git('add', '.')
    git('-c', 'user.name=Test', '-c', 'user.email=test@example.org', 'commit', '--no-gpg-sign', '-qm', 'base')
    deleted.unlink()
    code = repo / 'file with spaces'
    code.write_bytes(b'\x00\xff')
    metadata = '''---
format: goodflows-change/2
id: add-login
size: small
door: two_way
capabilities: [auth]
depends_on: []
goals: [{id: G1, text: Sign in}]
non_goals: []
anti_goals: []
decisions:
  - {id: D1, question: How long?, answer: 30 days, by: user, why: Mobile}
left_to_builder: []
---
'''
    doc.write_text(metadata)
    delta.write_text('''## ADDED Requirements

### Requirement: Expiry
Refs: G1, D1
Expire after 30 days.

#### Scenario: Day 31
Sign in again.

## MODIFIED Requirements
### Requirement: Sign out
Refs: G1
End all sessions.

## REMOVED Requirements
### Requirement: Remember me
Refs: G1

## RENAMED Requirements
- FROM: `### Requirement: Login`
- TO: `### Requirement: Sign in`
''')
    qa.write_text('''---
format: qa-scenarios/2
source: intent
change: "add-login"
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: "Sessions expire"
    priority: must
    covers:
      - {capability: "auth", requirement: "Expiry", scenario: "Day 31"}
      - {capability: "auth", requirement: "Sign out", implied: true}
---

## Scenarios

### 1. Sessions expire (Must)

1. Open the site on day 31.
   - Expect: The sign-in form appears.
2. Sign out in another tab after signing in.
   - Expect: Both sessions end.
''')
    subprocess.run([rust, 'cr', 'validate', qa], cwd=repo, check=True)
    validation = run('validate', '--local')
    assert validation['ok'] and validation['files'][0]['warnings_total'] == 1, validation
    assert validation['schema_version'] == 2
    links = json.loads((root / 'tests/fixtures/workflow-runs/links.json').read_text())
    for value in [json.dumps(links['record']['links']),
                  '{tickets: [GOO-1, "291", "0", "+7", "' + 'G' * 64 + '"], threads: ["https://[::1]:8443/a,b"]}']:
        doc.write_text(metadata.replace('size:', f'links: {value}\nsize:'))
        assert run('validate', '--local')['ok']
    for value in [json.dumps(case['links']) for case in links['invalid']] + [
            '', '[GOO-1]', '{tickets: null}', '{tickets: []}', '{threads: 7}',
            '{tickets: [GOO-1, 291], threads: [7]}', '{tickets: [0x1F]}', '{tickets: [True]}',
            '{tickets: [~]}', '{tickets: [-01]}', '{tickets: ["+00"]}', '{tickets: [1.5]}',
            '{tickets: ["' + 'G' * 65 + '"]}', '{threads: ["https://h.example/' + 'a' * 2048 + '"]}',
            '{threads: ["https://u:s3cret@h.example/x"]}', '{threads: ["https://h/x?t=s3cret"]}',
            '{threads: ["https://h/s3cret", "https://h/s3cret"]}', '{s3cret: [1]}',
            '{threads: ["https://AmpCode.com:443/threads/T-x"]}']:
        doc.write_text(metadata.replace('size:', f'links: {value}\nsize:'))
        compare_validation('add-login')
    for value, problem in [
            ('{s3cret: [1], s3cret: [2]}', 'links repeats a key'),
            ('{threads: [{s3cret: 1, s3cret: 2}]}', 'links.threads[0] repeats a key'),
            ('{tickets: [GOO-1, -99999999999999999999999]}', 'links.tickets[1] holds a number too large'),
            ('{tickets: [{99999999999999999999999: k}]}', 'links.tickets[0] holds a number too large'),
            ('{tickets: [[99999999999999999999999]]}', 'links.tickets[0] cannot be read')]:
        doc.write_text(metadata.replace('size:', f'links: {value}\nsize:'))
        report = json.dumps(run('validate', '--local', 'add-login', ok=False))
        assert problem in report and 's3cret' not in report and '99999' not in report, report
    doc.write_text(metadata)
    summary = repo / 'summary.md'
    summary.write_text('---\nformat: goodflows-change-summary/1\nid: add-login\ntitle: Add login\n'
                       'project: acme\nversion: 3\narchived_at: 2026-11-19T14:30:00Z\ncapabilities: [auth]\n'
                       'links: {threads: ["https://AmpCode.com:443/threads/T-x"]}\n---\nRead it.\n')
    expected, actual = [subprocess.run([exe, 'cr', 'validate', summary, '--json'], cwd=repo,
                                      text=True, capture_output=True, timeout=15) for exe in (rust, binary)]
    assert expected.returncode == actual.returncode == 1 and json.loads(expected.stdout) == json.loads(actual.stdout), (expected, actual)
    summary.unlink()
    broken = changes / 'broken'
    broken.mkdir()
    compare_validation('missing', 'broken', 'add-login')
    (broken / 'change.md').write_text(metadata.replace('size: small', 'status: draft\nextra: x')
                                    .replace('two_way', 'bad').replace('[auth]', '[missing, missing]')
                                    .replace('depends_on: []', 'depends_on: [absent, other, broken]')
                                    + 'TODO and TBD\nTODO\n')
    (broken / 'verification.md').write_text('---\nformat: wrong\nbase: invalid\nfiles: {a: bad}\n---\n')
    (broken / 'qa-scenarios.md').write_text(qa.read_text().replace('must', 'should'))
    for cap in ['auth', 'other']:
        file = broken / f'specs/{cap}/spec.md'
        file.parent.mkdir(parents=True)
        file.write_text('## Unknown\n### Outside\n## MODIFIED Requirements\n### Requirement: Missing\n'
                        'Refs: bad, unknown\n### Requirement: Another\nTBD\n'
                        + ''.join(f'#### Scenario: {n}\n' for n in range(4))
                        + '## RENAMED Requirements\n- TO: `### Requirement: Lost`\n- FROM: bad\n')
    compare_validation()
    rmtree(broken)
    artifact = change / 'artifacts/screenshot.png'
    artifact.parent.mkdir()
    artifact.write_bytes(b'TODO\x00')
    qa.write_text(qa.read_text() + f'\n`artifacts/screenshot.png#sha256={sha256(artifact.read_bytes()).hexdigest()}`\n')
    assert run('validate', '--local')['ok']
    artifact.write_bytes(b'changed')
    compare_validation()
    artifact.write_bytes(b'TODO\x00')
    for file, before, after in [(doc, 'size: small', 'status: approved'),
                                (doc, 'depends_on: []', 'depends_on: [unknown]'),
                                (doc, 'depends_on: []', 'depends_on: [add-login]'),
                                (delta, 'Refs: G1, D1', 'Refs: G9'),
                                (delta, 'Refs: G1, D1', 'Refs: G1'),
                                (delta, 'Sign out', 'Unknown'),
                                (qa, 'priority: must', 'priority: should'),
                                (qa, 'Day 31', 'Day 32'), (doc, 'Mobile', 'TODO')]:
        saved = file.read_text()
        file.write_text(saved.replace(before, after))
        compare_validation('add-login')
        file.write_text(saved)
    archive()
    event = run('verified', 'add-login', '--base', 'main')
    assert event['base'] == git('rev-parse', 'HEAD')
    assert event['files'] == {'gone': None, code.name: sha256(code.read_bytes()).hexdigest()}
    assert event['deltas'] == {'auth': sha256(delta.read_bytes()).hexdigest()}
    saved = stamp.read_text()
    doc.write_text(metadata.replace('size:', 'links: {tickets: ["-01"]}\nsize:'))
    archive()
    doc.write_text(metadata)
    stamp.write_text(saved.replace('open: []', 'open: [unresolved]') + 'Preserve me.\n')
    assert run('verified', 'add-login', '--base=main')['open'] == ['unresolved']
    assert stamp.read_text().endswith('Preserve me.\n')
    archive()
    stamp.write_text(saved.replace('files:', 'extra:'))
    run('verified', 'add-login', '--base=main', ok=False)
    assert 'extra:' in stamp.read_text()
    stamp.write_text(saved)
    for path in [code, delta]:
        data = path.read_bytes()
        path.write_bytes(data + b'\n')
        archive()
        path.write_bytes(data)
    deleted.touch()
    archive()
    deleted.unlink()
    dep = changes / 'required'
    dep.mkdir()
    (dep / 'change.md').write_text(metadata.replace('add-login', 'required'))
    doc.write_text(metadata.replace('depends_on: []', 'depends_on: [required]'))
    dep_delta = dep / 'specs/auth/spec.md'
    dep_delta.parent.mkdir(parents=True)
    dep_delta.write_text('## ADDED Requirements\n### Requirement: Expiry\nRefs: G1\nShort expiry.\n')
    compare_validation('add-login')
    previous = delta.read_text()
    delta.write_text(previous.replace('ADDED', 'MODIFIED'))
    doc.write_text(metadata)
    compare_validation('add-login')
    doc.write_text(metadata.replace('depends_on: []', 'depends_on: [required]'))
    assert run('validate', '--local', 'add-login')['ok']
    delta.write_text(previous)
    archive()
    dep_delta.unlink()
    dep_delta.parent.rmdir()
    dep_delta.parent.parent.rmdir()
    (dep / 'change.md').unlink()
    dep.rmdir()
    history = changes / 'archive'
    history.mkdir()
    (history / '2025-01-01-required.md').touch()
    # A dangling link occupies the final destination after spec writes.
    destination = history / f'{datetime.now(timezone.utc).date()}-add-login'
    destination.symlink_to('missing')
    assert 'nothing was archived' in archive()['message']
    assert destination.is_symlink() and not list((repo / 'goodflows').glob('.local-*'))
    destination.unlink()
    result = archive(ok=True)
    assert result['version'] is None and (repo / result['path'] / 'verification.md').is_file()
    assert not change.exists()
    assert all(result['specs'][0][key] == 1 for key in ('added', 'modified', 'removed', 'renamed'))
    assert spec.read_text() == original.replace('Login', 'Sign in').replace('End one session.', 'End all sessions.').replace(
        '### Requirement: Remember me\nA checkbox.',
        '### Requirement: Expiry\nExpire after 30 days.\n\n#### Scenario: Day 31\nSign in again.')

print('offline change checks passed')

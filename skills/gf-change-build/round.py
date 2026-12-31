"""Build review transitions and delivery. Without an operation, only inspect one round."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def decide(data):
    current = data.get('current', {})
    entry = data.get('entry')
    if entry is None:
        entry = dict(data['finished'], destination=data['destination'], mode=data['mode'],
                     state='pending' if data['mode'] == 'full' else 'local', inputs=data['inputs'],
                     commit=current['commit'], dirty=current['dirty'], build=current['build'])
        if (not entry['build'] or current['scope'] != 'branch'
                or entry['snapshot'] != current['snapshot']):
            raise ValueError

    path = Path(entry['file'])
    if (not re.fullmatch('[0-9a-f-]{36}', entry['review_id'])
            or path != Path('.goodflows/reviews', entry['review_id'] + '.json')
            or any(p.is_symlink() for p in (path, path.parent, path.parent.parent))
            or not path.is_file() or path.stat().st_size > 2097152):
        raise ValueError
    content = path.read_bytes()
    digest = hashlib.sha256(content).hexdigest()
    doc = json.loads(content)
    if (doc['format'] != 'code-review/1' or doc['reviewer']['name'] != 'gf-review'
            or any(entry[key] != doc[key] for key in ('review_id', 'commit', 'dirty', 'outcome'))):
        raise ValueError
    if 'entry' not in data:
        entry['digest'] = digest
    if entry['digest'] != digest:
        raise ValueError

    destination = entry['destination']
    same = data['mode'] == entry['mode'] and data['destination'] == destination
    reuse = (same and current.get('scope') == 'branch' and current.get('build') == entry['build']
             and current.get('snapshot') == entry['snapshot'] and current.get('commit') == entry['commit']
             and current.get('dirty') == entry['dirty'] and not (data.get('final') and entry['dirty'])
             and bool(re.fullmatch('[0-9a-f]{64}', entry['inputs'])) and data.get('inputs') == entry['inputs'])
    action = 'keep'
    if (same and data['mode'] == 'full' and isinstance(destination, list) and len(destination) == 3
            and all(destination) and data.get('allowed') is True and data.get('run')
            and data['run'] != entry.get('attempted')):
        action = {'pending': 'upload', 'uncertain': 'show'}.get(entry['state'], 'keep')
        if entry['state'] == 'refused' and entry.get('reconcile'):
            action = 'show'
    levels = [('critical', 'warning', 'suggestion')[(f['severity'] == 'should_fix') +
              (f['confidence'] == 'plausible')] for f in doc['findings']]
    return dict(entry=entry, reuse=reuse, action=action, levels=levels)


def head():
    return subprocess.check_output(['git', 'rev-parse', '--verify', 'HEAD'], text=True).strip()


def validate_archive(change, archive):
    archive = archive.rstrip('/')
    if (not re.fullmatch('[a-z0-9][a-z0-9-]{0,63}', change) or change == 'archive'
            or not re.fullmatch(r'goodflows/changes/archive/\d{4}-\d\d-\d\d-' + change, archive)):
        sys.exit('Supply the change ID and its dated local archive directory')
    commit = head()
    added = subprocess.check_output(['git', 'log', '--first-parent', '--no-renames', '--diff-filter=A',
                                     '-1', '--format=%H', commit, '--', archive + '/change.md'], text=True).strip()
    if not added:
        sys.exit('Restore the committed archive and its history before resuming')
    env = {k: v for k, v in os.environ.items() if k not in ('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE')}
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(['git', 'init', '-q', '--template='], cwd=tmp, env=env, check=True)
        # Read raw blobs, without checking out branch filters or following links.
        for rev, prefix in ((added + '^', 'goodflows/specs'), (commit, 'goodflows/changes')):
            files = subprocess.check_output(['git', 'ls-tree', '-rz', rev, '--', prefix])
            for row in files.split(b'\0')[:-1]:
                meta, name = row.split(b'\t', 1)
                mode, _, oid = meta.split()
                path = Path(tmp, os.fsdecode(name))
                if mode not in (b'100644', b'100755') or '..' in path.parts or not path.is_relative_to(tmp):
                    sys.exit('Check for links or unsafe paths in the committed validation inputs')
                path.parent.mkdir(parents=True, exist_ok=True)
                with path.open('xb') as output:
                    subprocess.run(['git', 'cat-file', 'blob', oid.decode()], stdout=output, check=True)
        source = Path(tmp, archive)
        active = Path(tmp, 'goodflows/changes', change)
        if active.exists() or not all((source / name).is_file() for name in ('change.md', 'verification.md')):
            sys.exit('Restore the complete local archive at HEAD without an active copy')
        source.rename(active)
        return subprocess.run(['goodflows', 'change', 'validate', change, '--local'], cwd=tmp, env=env).returncode


def advance(data):
    step = data['step']
    if step == 'repair':
        return dict(next='verify')
    if step in ('close', 'maintenance'):
        return dict(next='final', commit=head())
    if step not in ('verify', 'final') or data['mode'] not in ('local', 'full'):
        raise ValueError
    final = step == 'final'
    commit = head()
    current = data.get('current', {})
    if final and current.get('dirty'):
        return dict(next='dirty', commit=commit)
    reviewer = Path(__file__).resolve().parent.parent / 'gf-review'
    reason = data.get('incomplete')
    if not all((reviewer / name).is_file() for name in ('SKILL.md', 'review.py')):
        reason = 'Restore the bundled gf-review skill and rerun verification'
    if reason:
        result = dict(not_verified=reason, levels=[])
    else:
        if current.get('commit') != commit:
            return dict(next='review', commit=commit, final=final)
        if not ('finished' in data or 'entry' in data):
            return dict(next='review', commit=commit, final=final)
        result = decide(dict(data, allowed=False, final=final))
        if not result['reuse'] or result['entry']['build'] != data['change']:
            return dict(next='review', commit=commit, final=final)
    # Sort can hold a finding for a person or exclude it from an intermediate repair.
    routed = set(range(len(result['levels']))) - set(data.get('set_aside', []))
    if routed or data.get('other_repairs'):
        return dict(result, next='repair')
    if not final:
        return dict(result, next='close')
    return dict(result, next='done' if data['mode'] == 'local' else 'publish', commit=commit)


def cli(*args):
    proc = subprocess.run(['goodflows', *args, '--json'], capture_output=True, text=True)
    if proc.returncode:
        error = proc.stderr + proc.stdout
        status = re.search(r'HTTP (\d{3})\b', error)
        return ('409' if 'review_id_conflict' in error else status[1] if status else 'unknown'), {}
    try:
        value = json.loads(proc.stdout)
    except ValueError:
        return 'unknown', {}
    return ('ok', value) if isinstance(value, dict) else ('unknown', {})


def deliver(entry, action, number):
    def request(*args):
        return cli('cr', 'code-reviews', *args, '-n', str(number))

    uid = entry['review_id']
    if action == 'show':
        status, reply = request('show', uid)
        if entry['state'] == 'refused' and status != 'ok':
            return f'show ({status}): inspect refusal manually; no automatic upload'
        if status == '404':
            status, reply = request('list')
            rows = reply.get('reviews')
            if (status != 'ok' or reply.get('number') != number or not isinstance(rows, list)
                    or any(not isinstance(r, dict) or not r.get('review_id') or r['review_id'] == uid for r in rows)):
                return 'Check access and the original review list before retrying'
            action = 'upload'
    if action == 'upload':
        status, reply = request('upload', entry['file'])
        if status.startswith('4') and status not in ('408', '429'):
            # The CLI reports the same status for POST and its internal recovery GET.
            entry.update(state='refused', reconcile=True)
            return f'HTTP {status}: check original ID next run; no automatic upload'
    row = reply.get('review')
    if (status != 'ok' or reply.get('number') != number or not isinstance(row, dict)
            or row.get('review_id') != uid):
        return f'{action} ({status}): reconcile the original ID next run'
    if action == 'show':
        doc = json.loads(Path(entry['file']).read_bytes())
        keys = ('review_id', 'commit', 'dirty', 'reviewer', 'outcome', 'findings', 'report')
        if any(row.get(k) != doc[k] for k in keys):
            return 'Inspect restricted or conflicting evidence at the original request'
    entry.update(state='confirmed', covers_head=row.get('covers_head'))
    entry.pop('reconcile', None)
    return None


def publish(data):
    if data['mode'] != 'full':
        raise ValueError
    change = data['change']
    if not re.fullmatch('[a-z0-9][a-z0-9_-]*', change):
        raise ValueError
    root = Path('.goodflows/build', change)
    ledger = root / 'reviews.json'
    held = root / 'held.md'
    if (any(p.is_symlink() for p in (*ledger.parents, ledger, held))
            or subprocess.check_output(['git', 'ls-files', '--', str(ledger), str(held)])):
        raise ValueError
    if held.exists():
        for line in held.read_text().splitlines():
            if not line.strip():
                continue
            subject, kind, *_ = map(str.strip, line.split('|'))
            if kind == 'question' and subject not in data.get('exempt', []):
                return dict(next='held', subject=subject)
    if head() != data['commit']:
        return dict(next='final', commit=head())
    entries = json.loads(ledger.read_bytes()) if ledger.exists() else []
    if not isinstance(entries, list):
        raise ValueError

    def save():
        with tempfile.NamedTemporaryFile('w', dir=root, delete=False) as tmp:
            json.dump(entries, tmp)
        Path(tmp.name).replace(ledger)

    status, change_info = cli('change', 'show', change)
    if status != 'ok':
        return dict(next='blocked', error=f'change show ({status}): restore server access and resume')
    number = data['destination'][2]
    linked = any(cr['number'] == number and cr['state'] in ('draft', 'open')
                 for cr in change_info['change_requests'])
    issues = []
    for entry in entries:
        if entry['state'] not in ('pending', 'uncertain', 'refused'):
            continue
        if not linked or entry['destination'] != data['destination'] or entry['build'] != change:
            issues.append('Restore the original linked destination for ' + entry['review_id'])
            continue
        try:
            action = decide(dict(data, entry=entry, allowed=True))['action']
        except (OSError, ValueError, TypeError, KeyError, AttributeError):
            issues.append('Check original document and ledger proof for ' + entry['review_id'])
            continue
        if action != 'keep':
            if entry['state'] == 'pending':
                entry['state'] = 'uncertain'
            entry['attempted'] = data['run']
            save()
            issue = deliver(entry, action, number)
            if issue:
                issues.append(entry['review_id'] + ': ' + issue)
            save()
    return dict(next='ship', commit=data['commit'], issues=issues)


if __name__ == '__main__':
    if sys.argv[1:2] == ['--validate-archive']:
        try:
            sys.exit(validate_archive(*sys.argv[2:]))
        except (OSError, ValueError, TypeError, subprocess.CalledProcessError):
            sys.exit('Check the archive path, pre-archive history and installed goodflows, then retry validation')
    try:
        data = json.load(sys.stdin)
        operation = {None: decide, 'advance': advance, 'publish': publish}[data.get('operation')]
        print(json.dumps(operation(data)))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, IndexError, subprocess.CalledProcessError):
        print(json.dumps(dict(action='keep', reuse=False, error='Check original review file and ledger proof')))

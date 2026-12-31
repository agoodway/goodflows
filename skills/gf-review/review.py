"""Offline helpers for the gf-review coordinator. Run at the Git root."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import uuid


def require(condition, message):
    if not condition:
        raise SystemExit('Incomplete review: ' + message)


def run(*args, cwd=None, error='check base and local GoodFlows configuration'):
    result = subprocess.run(args, cwd=cwd, capture_output=True)
    require(not result.returncode, error)
    return result.stdout


def git(*args, error=None):
    options = ['--no-optional-locks', '--literal-pathspecs', '-c', 'core.fsmonitor=false']
    if args[0] == 'diff':
        keys = names('config', '-z', '--name-only', '--list')
        drivers = {key.rsplit('.', 1)[0] for key in keys if re.fullmatch(r'filter\..+\.(clean|process)', key)}
        for driver in drivers:
            options.extend(['-c', driver + '.clean=', '-c', driver + '.process=', '-c', driver + '.required=false'])
    return run('git', *options, *args, error=error or f'git {args[0]} failed; check repository and readable inputs')


def names(*args):
    return git(*args).decode().split('\0')[:-1]


def preferences(tree, head, base, trusted):
    stem = '.goodflows' if '.goodflows.toml' in tree and 'goodflows.toml' not in tree else 'goodflows'
    shared, repo, local = [stem + suffix for suffix in ('.toml', '.repo.toml', '.local.toml')]
    with tempfile.TemporaryDirectory() as tmp:
        for name in [shared, repo]:
            if name in tree:
                mode, blob = tree[name]
                require(mode.startswith('100'), 'verify configuration without links')
                (Path(tmp) / name).write_bytes(git('cat-file', 'blob', blob))
        if shared not in tree:
            (Path(tmp) / shared).touch()
        path = Path(local)
        if (trusted and local not in tree and path.is_file() and not path.is_symlink()
                and path.stat().st_nlink == 1 and not git('ls-files', '-z', '--', local)
                and not git('ls-tree', head, '--', local)
                and not git('log', '-1', '--format=%H', base + '..' + head, '--', local)):
            (Path(tmp) / local).write_bytes(path.read_bytes())
        command = ['goodflows', 'config', 'show', '--json', '--config', shared]
        result = subprocess.run(command, cwd=tmp, capture_output=True)
        event = json.loads(result.stdout)
        if result.returncode:
            require(event.get('message') == 'no jobs defined', 'check base and local GoodFlows configuration')
            # config show requires a job even for a preferences-only project. Never execute it.
            with (Path(tmp) / shared).open('ab') as stream:
                stream.write(b'\n[[jobs]]\nname="review-config"\ncommand=":"\n')
            event = json.loads(run(*command, cwd=tmp))
        return event['config'].get('code_review', {}), {v['role']: v['state'] for v in event['layers']}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def generated(name):
    if not re.fullmatch(r'\.goodflows/reviews/[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\.json', name):
        return False
    path = Path(name)
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 2097152:
        return False
    try:
        doc = json.loads(path.read_bytes())
        return (doc['format'] == 'code-review/1' and doc['review_id'] == path.stem
                and doc['reviewer']['name'] == 'gf-review')
    except (KeyError, TypeError, ValueError, RecursionError):
        return False


def snapshot(args):
    require(not git('rev-parse', '--show-prefix').strip(), 'run at the project root')
    require(not git('ls-files', '-u'), 'resolve index conflicts first')
    head = git('rev-parse', '--verify', 'HEAD', error='HEAD unavailable; commit a baseline first').decode().strip()
    base = head
    if args.base:
        ref = git('rev-parse', '--verify', '--end-of-options', args.base + '^{commit}',
                  error='base unavailable; check the ref or fetch it before reviewing').decode().strip()
        base = git('merge-base', head, ref, error='no merge base; fetch history or choose a related ref').decode().strip()
    require(not args.build or args.base, 'supply the build base')
    require(not (args.path and args.base), 'focus only on uncommitted work')
    paths = []
    for name in args.path:
        p = Path(name)
        require(name and not p.is_absolute() and '..' not in p.parts and os.path.lexists(p), 'check the requested path')
        paths.append(str(p))
    diff = ['diff', '--no-ext-diff', '--no-textconv', '--no-renames', '--ignore-submodules=none', '--numstat', '-z']
    changed = set()
    lines = 0
    binary = False
    for layer in [('--cached', head), (), (base, head)]:
        if layer == (base, head):
            dirty = bool(changed)
        for entry in names(*diff, *layer, '--', *paths):
            plus, minus, name = entry.split('\t', 2)
            changed.add(name)
            if plus == '-':
                binary = True
            else:
                lines += int(plus) + int(minus)
    untracked = set(names('ls-files', '--others', '--exclude-standard', '-z', '--', *paths))
    if args.build:
        plans = 'goodflows/changes/'
        tracked = names('ls-files', '-z', '--', plans)
        for commit in {base, head}:
            tracked.extend(names('ls-tree', '--name-only', '-rz', commit, '--', plans))
        included = {args.build, 'archive'} | {p.split('/')[2] for p in tracked}
    for name in untracked.copy():
        if generated(name):
            untracked.remove(name)
        elif args.build and re.match(r'goodflows/changes/[^/]+/', name) and name.split('/')[2] not in included:
            untracked.remove(name)
    changed.update(untracked)
    require(changed, 'empty scope; select changed paths or a branch base')
    tree = {}
    for row in names('ls-tree', '-rz', base):
        info, name = row.split('\t', 1)
        mode, _, blob = info.split()
        tree[name] = (mode, blob)
    settings, layers = preferences(tree, head, base, args.trusted_local)
    guidance = {}
    contents = {}
    index = names('ls-files', '-s', '-z', '--', *paths)
    indexed_modes = {row.split('\t', 1)[1]: row.split(' ', 1)[0] for row in index}
    for name in sorted(changed):
        p = Path(name)
        guidance[name] = []
        for parent in reversed(p.parents):
            guide = str(parent / 'REVIEW.md')
            if guide in tree:
                require(tree[guide][0].startswith('100'), 'verify base REVIEW.md without links')
                guidance[name].append(guide)
        if any(parent.is_symlink() for parent in p.parents) or not os.path.lexists(p):
            contents[name] = None
            continue
        if p.is_symlink():
            data = os.fsencode(os.readlink(p))
        elif p.is_dir():
            mode = indexed_modes.get(name) or git('ls-tree', head, '--', name)[:6].decode()
            require(mode != '160000' and (mode.startswith(('100', '120')) or name in tree),
                    'verify nested repositories separately')
            contents[name] = None
            continue
        else:
            require(p.is_file(), 'verify nested repositories and special files separately')
            data = p.read_bytes()
        if name in untracked:
            lines += len(data.splitlines())
            binary |= b'\0' in data
        contents[name] = (p.lstat().st_mode, digest(data))
    result = dict(commit=head, base=base, scope=paths or ('branch' if args.base else 'worktree'),
                  build=args.build, dirty=dirty or bool(untracked), paths=sorted(changed),
                  guidance=guidance, preferences=settings, layers=layers,
                  small=not binary and lines <= 200 and len(changed) <= 5)
    methodology = [digest(Path(__file__).with_name(f).read_bytes()) for f in ('SKILL.md', 'review.py')]
    result['snapshot'] = digest(json.dumps([result, index, contents, methodology], sort_keys=True).encode())
    return result


def route(data):
    prefs = data.get('preferences', {})
    role = data['role']
    settings = {**prefs, **prefs.get('roles', {}).get(role, {})}
    strict = prefs.get('fallback')
    second = role in ('fresh_eyes', 'refutation')
    levels = ['minimal', 'low', 'medium', 'high', 'xhigh', 'max']
    effort = settings.get('effort', 'default')
    choices = []
    for r in data['routes']:
        provider, model = r['provider'], r.get('model')
        if [provider, model] in data.get('failed', []) or provider in data.get('offline', []):
            continue
        if r.get('billing') != 'included' and data.get('authorized') is not True:
            continue
        different = model and data.get('implementer') and model != data['implementer']
        if second and strict == 'independent' and (not different or provider == 'host'):
            continue
        ranking = []
        for field, value in [('models', model), ('providers', provider)]:
            order = settings.get(field, [])
            if strict == 'configured' and order and value not in order:
                break
            ranking.append(order.index(value) if value in order else len(order))
        else:
            actual = 'default'
            if effort != 'default':
                supported = [e for e in levels[:levels.index(effort) + 1] if e in r.get('efforts', [])]
                if not supported:
                    continue
                actual = supported[-1]
            target = data.get('implementer') or data.get('coordinator')
            cross = (second and prefs.get('prefer_cross_vendor', True) and data.get('vendor')
                     and r.get('vendor') and r['vendor'] != data['vendor'])
            diverse = model and target and model != target
            tier = 3 if provider == 'host' else 0 if cross else 1 if diverse else 2
            choices.append(((tier, *ranking, provider != 'thread'), r, actual))
    require(choices, 'no eligible route for ' + role + '; check model, isolation, effort, billing and fallback restrictions')
    _, selected, actual = min(choices, key=lambda x: x[0])
    require(data['capacity'] > 0, 'coordinate from a parent with available capacity')
    return dict(route=selected, effort=actual, parallel=min(data['capacity'], prefs.get('max_parallel', 6)),
                timeout=prefs.get('timeout_secs', 600))


def assignments(snap, data):
    risks = set(data['risks'])
    roles = ['correctness']
    if risks & {'permission', 'permissions', 'auth', 'identity', 'trust', 'secret'}:
        roles.append('security')
    if 'migration' in risks:
        roles.append('database')
    if risks & {'public_api', 'concurrency'}:
        roles.append('architecture')
    roles.extend(role for role in data.get('roles', []) if role not in roles and role not in ('refutation', 'fresh_eyes'))
    overrides = snap['preferences'].get('roles', {})
    compatible = all(overrides.get(role, {}) == overrides.get('correctness', {}) for role in roles)
    groups = [roles] if snap['small'] and not risks and compatible else [[role] for role in roles]
    groups.append(['fresh_eyes'])
    areas = data.get('areas', [snap['paths']])
    require(all(areas) and set().union(*areas) == set(snap['paths']), 'missing area coverage; map all changed paths')
    jobs = [dict(roles=group, paths=paths, task='area', area=i)
            for i, paths in enumerate(areas) for group in groups]
    if len(areas) > 1:
        jobs.extend(dict(roles=[role], paths=snap['paths'], task='cross-area') for role in ('correctness', 'fresh_eyes'))
    return jobs


def packet(job, snap, data, state):
    boundary = job['task'] == 'cross-area' or (job['task'] == 'refutation' and job['area'] is None)
    materials = data['interfaces'] if boundary else data['materials']
    inputs = {}
    for path in job['paths']:
        if path in data.get('sensitive', []):
            inputs[path] = '[sensitive: location only]'
        else:
            require(isinstance(materials.get(path), str) and materials[path], 'missing input for ' + path + '; restore coverage')
            inputs[path] = materials[path]
    guidance = {path: [data['guidance'][g] for g in snap['guidance'][path]] for path in inputs}
    result = dict(**job, snapshot=snap['snapshot'], inputs=inputs, guidance=guidance, intent=data.get('intent', ''),
                  permissions=['read_packet'], tools=[])
    if job['task'] == 'refutation':
        result['challenge'] = {k: state['facts'][k] for k in job['ids']}
        if not boundary and len(data.get('areas', [])) > 1:
            result['interfaces'] = {p: data['interfaces'][p] for p in snap['paths']
                                    if p not in inputs and p not in data.get('sensitive', [])}
    return result


def accept(state, attempt, reply, snap):
    job = attempt['job']
    if (reply.get('snapshot') != snap['snapshot'] or sorted(reply.get('paths', [])) != sorted(job['paths'])
            or reply.get('gaps') or reply.get('failed')):
        return False
    if job['task'] == 'refutation':
        verdicts = reply.get('verdicts', {})
        if not isinstance(verdicts, dict) or verdicts.keys() != set(job['ids']):
            return False
        for key, verdict in verdicts.items():
            if not isinstance(verdict, dict) or not verdict.get('evidence'):
                return False
            finding = verdict.get('finding')
            if finding == 'refuted':
                continue
            if (not isinstance(finding, dict) or finding.get('confidence') not in ('confirmed', 'plausible')
                    or finding.get('severity') not in ('blocker', 'should_fix')
                    or not all(finding.get(k) for k in ('title', 'description', 'suggested_fix'))):
                return False
            if finding['confidence'] == 'plausible' and not verdict.get('missing'):
                return False
        for key, verdict in verdicts.items():
            state['verdicts'][key] = verdict['finding']
            state['verifiers'][key] = attempt['by']
            note = f"{key}: {verdict['evidence']}"
            if verdict.get('missing'):
                note += '; missing evidence: ' + verdict['missing']
            state['notes'].append(note)
    else:
        candidates = reply.get('candidates')
        if not isinstance(candidates, list) or any(
                not isinstance(c, dict) or c.get('role') not in job['roles']
                or not all(isinstance(c.get(k), str) and c[k].strip() for k in ('failure', 'fact')) for c in candidates):
            return False
        for c in candidates:
            key = state['ids'].setdefault(c['failure'], str(len(state['ids']) + 1))
            raisers = state['candidates'].setdefault(key, [])
            if c['role'] not in raisers:
                raisers.append(c['role'])
            state['facts'].setdefault(key, []).append(c['fact'])
            # Prefer a full local area over an interface-only pass for duplicates.
            if state['owners'].get(key) is None:
                state['owners'][key] = job.get('area')
        state['cleanup'].extend(reply.get('cleanup', []))
    for role in job['roles']:
        state['passes'].append(dict(role=role, paths=job['paths'], snapshot=snap['snapshot']))
    state['notes'].append(f"{job['task']} {', '.join(job['roles'])} ({', '.join(job['paths'])}): {attempt['by']}")
    return True


def dispatch(snap, data):
    now = data['now']
    state = data.get('state')
    if state is None:
        state = dict(snapshot=data['snapshot'], pending=assignments(snap, data), active={}, serial=0,
                     failed=[], offline=[], passes=[], ids={}, facts={}, owners={}, candidates={},
                     verdicts={}, verifiers={}, notes=[], cleanup=[])
    require(state['snapshot'] == snap['snapshot'], 'snapshot changed; restart review')
    require(now >= state.get('now', 0), 'use a monotonic dispatch clock')
    state['now'] = now
    pending, active = state['pending'], state['active']
    cancel, send = [], []
    for handle, attempt in list(active.items()):
        reply = data.get('replies', {}).get(handle)
        expired = now >= attempt['deadline']
        if reply is not None:
            del active[handle]
        if attempt.get('retired') or (reply is None and not expired):
            continue
        if not expired and accept(state, attempt, reply, snap):
            continue
        if reply is None:
            attempt['retired'] = True
            cancel.append(handle)
        if handle in data.get('unavailable', []):
            state['offline'].append(attempt['pair'][0])
        state['failed'].append(attempt['pair'])
        state['notes'].append(f"Fallback after {'timeout' if expired else 'unusable reply'}: {attempt['by']}")
        pending.append(attempt['job'])
    if not pending and not active:
        if state['facts'] and not state['verdicts']:
            areas = data.get('areas', [snap['paths']])
            groups = {}
            for key, area in state['owners'].items():
                groups.setdefault(area, []).append(key)
            for area, ids in groups.items():
                paths = snap['paths'] if area is None else areas[area]
                pending.append(dict(roles=['refutation'], paths=paths, task='refutation', area=area, ids=ids))
        else:
            evidence = {k: state[k] for k in ('snapshot', 'passes', 'candidates', 'verdicts', 'verifiers')}
            notes = state['notes']
            if state['cleanup']:
                notes.extend(['\n## Advisory cleanup', *state['cleanup']])
            return dict(evidence=dict(evidence, report='\n\n'.join(notes)))
    while pending and len(active) < min(data['capacity'], snap['preferences'].get('max_parallel', 6)):
        job = pending.pop(0)
        plan = route(dict(data, role=job['roles'][0], preferences=snap['preferences'],
                          failed=state['failed'], offline=state['offline']))
        r = plan['route']
        state['serial'] += 1
        handle = str(state['serial'])
        deadline = now + plan['timeout']
        by = f"{r['provider']} {r.get('model') or 'unknown'} ({plan['effort']}, {r.get('billing', 'unknown')})"
        by += '; shared context, not independent' if r['provider'] == 'host' else '; fresh context'
        if r.get('model') and r['model'] == data.get('implementer'):
            by += ', same model as implementer'
        active[handle] = dict(job=job, deadline=deadline, pair=[r['provider'], r.get('model')], by=by)
        send.append(dict(handle=handle, deadline=deadline, plan=plan, packet=packet(job, snap, data, state)))
    require(active, 'coordinate from a parent with available capacity')
    return dict(state=state, send=send, cancel=cancel)


def finish(args, evidence):
    require(evidence['safe'] is True, 'sanitize evidence before saving')
    snap = snapshot(args)
    require(snap['snapshot'] == evidence['snapshot'], 'snapshot changed; restart review')
    roles = set()
    covered, fresh = set(), set()
    for item in evidence['passes']:
        require(item['snapshot'] == snap['snapshot'], 'retry mismatched reviewer')
        role = item['role']
        roles.add(role)
        if role != 'refutation':
            (fresh if role == 'fresh_eyes' else covered).update(item['paths'])
    require(covered == fresh == set(snap['paths']), 'complete specialist and Fresh Eyes coverage')
    candidates, verdicts = evidence['candidates'], evidence['verdicts']
    require(candidates.keys() == verdicts.keys() and (not candidates or 'refutation' in roles),
            'obtain missing refutation verdicts')
    findings, credits = [], []
    for key, finding in verdicts.items():
        require(candidates[key] and set(candidates[key]) <= roles, 'identify raising reviewers')
        if finding != 'refuted':
            require(finding['severity'] in ('blocker', 'should_fix') and finding.get('suggested_fix'),
                    'supply corrected severity and fix')
            findings.append(finding)
            verifier = evidence['verifiers'][key] if 'verifiers' in evidence else evidence.get('verifier') or 'refutation'
            credits.append(f"- {key}: {finding['title']}: {', '.join(candidates[key])} → {verifier}")
    blocker = any(f['confidence'] == 'confirmed' and f['severity'] == 'blocker' for f in findings)
    require(type(evidence['broken']) is bool and evidence['report'].strip(), 'supply checks and report')
    outcome = 'dont_ship' if blocker or evidence['broken'] else 'fix_first' if findings else 'ship'
    scope = ('Focused, local only; excludes changes outside: ' + ', '.join(args.path) if args.path else snap['scope'])
    report = (f"# {outcome}\n\nScope: {scope}\n\n{evidence['report']}\n\n{len(candidates)} candidates, "
              f"{len(candidates) - len(findings)} refuted.\n" + '\n'.join(credits))
    reviewer = {'name': 'gf-review'}
    if evidence.get('model'):
        reviewer['model'] = evidence['model']
    uid = str(uuid.uuid4())
    doc = dict(format='code-review/1', review_id=uid, commit=snap['commit'], dirty=snap['dirty'],
               reviewer=reviewer, outcome=outcome, findings=findings, report=report)
    body = json.dumps(doc, ensure_ascii=False, separators=(',', ':')).encode()
    folder = Path('.goodflows/reviews')
    target = folder / (uid + '.json')
    require(not git('ls-files', '--', str(target)), 'review destination is tracked')
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / target.name
        path.write_bytes(body)
        error = (f'{len(findings)} findings exceed the limit of 200; keep all repair details locally and review again after repairs'
                 if len(findings) > 200 else 'invalid review; check fields and size against goodflows schema show code-review/1')
        run('goodflows', 'cr', 'validate', str(path), cwd=tmp, error='goodflows cr failed validation: ' + error)
        for directory in (folder.parent, folder):
            require(not directory.is_symlink(), 'use a review directory without links')
            directory.mkdir(mode=0o700, exist_ok=True)
        path.chmod(0o600)
        try:
            os.link(path, target)
        except OSError:
            # Temporary storage may be on another volume. Keep exclusive creation.
            with os.fdopen(os.open(target, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600), 'wb') as stream:
                stream.write(body)
    result = dict(file=str(target), review_id=uid, outcome=outcome, snapshot=snap['snapshot'])
    if not args.build:
        result['submission'] = 'request' if not args.path and evidence.get('submit') is True else 'local'
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['snapshot', 'route', 'dispatch', 'finish'])
    parser.add_argument('--base', help='branch review against merge base with this ref')
    parser.add_argument('--build', help='exclude unrelated untracked plans in this build')
    parser.add_argument('--path', action='append', default=[], help='focus worktree on this path (repeatable)')
    parser.add_argument('--trusted-local', action='store_true', help='allow verified developer-local preferences')
    options = parser.parse_args()
    try:
        if options.action == 'snapshot':
            output = snapshot(options)
        elif options.action == 'route':
            output = route(json.load(sys.stdin))
        elif options.action == 'dispatch':
            data = json.load(sys.stdin)
            outstanding = [h for h in (data.get('state') or {}).get('active', {}) if h not in data.get('replies', {})]
            try:
                output = dispatch(snapshot(options), data)
            except (SystemExit, Exception):
                if outstanding:
                    print('Cancel outstanding handles: ' + ', '.join(outstanding), file=sys.stderr)
                raise
        else:
            output = finish(options, json.load(sys.stdin))
        print(json.dumps(output))
    except (OSError, ValueError, TypeError, KeyError, AttributeError):
        sys.exit('Incomplete review: check readable scope, helper input and writable local storage; see SKILL.md')

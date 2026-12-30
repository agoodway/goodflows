"""Exercise Tab in real interactive shells (requires util-linux script, bash, zsh and fish)."""

import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


blood = Path(__file__).with_name('goodflows').resolve()
shells = {
    'bash': ('bash --noprofile --norc -i', 'goodflows() { echo "$*" >> results; }'),
    'zsh': ('zsh -fi', 'goodflows() { echo "$*" >> results; }'),
    'fish': ('fish --no-config -i', 'function goodflows; echo $argv >> results; end'),
}
cases = {
    'val': 'validate',
    'completions z': 'completions zsh',
    'reports up': 'reports upload',
    'reports upload ar': 'reports upload artifacts/',
    'reports upload artifacts --con': 'reports upload artifacts --config',
    'reports upload artifacts --bu': 'reports upload artifacts --budget',
    'init --for': 'init --force',
    'init --wor': 'init --workflow',
    'init --template ge': 'init --template generic',
    'init --template=el': 'init --template=elixir',
    'init --config proj': 'init --config project.toml',
    'list --work': 'list --workflows',
    'validate ci --jo': 'validate ci --jobs',
    'run ci --dry': 'run ci --dry-run',
    'run --spr': 'run --sprite',
    'sprite col': 'sprite collect',
    'sprite collect T --output ar': 'sprite collect T --output artifacts/',
    'run ci --fail-f': 'run ci --fail-fast',
    'run -c proj': 'run -c project.toml',
    'config sh': 'config show',
    'config show --sou': 'config show --sources',
    'events --fol': 'events --follow',
    'age': 'agents',
    'mc': 'mcp',
    'mcp --rej': 'mcp --reject-overrides',
    'mcp --jso': 'mcp --jso',
    'schema sh': 'schema show',
    'schema show qa': 'schema show qa-scenarios/2',
    'schema show qa-scenarios/2 --source in': 'schema show qa-scenarios/2 --source intent',
    'skills up': 'skills update',
    'skills install --harness cl': 'skills install --harness claude',
    'run --output f': 'run --output failures',
    'run --output=st': 'run --output=stream',
    'run --log-dir ar': 'run --log-dir artifacts/',
    'history --reg': 'history --regression-percent',
    'history sta': 'history stats',
    'history list --cur': 'history list --cursor',
    'policy cal': 'policy calibration',
    'policy hi': 'policy history',
    'change verif': 'change verified',
    'change tags cr': 'change tags create',
    'change specs pu': 'change specs push',
    'features sy': 'features sync',
    'cr rev': 'cr review',
    'cr lease ac': 'cr lease acquire',
    'cr scenarios ap': 'cr scenarios approve',
    'cr scenarios up': 'cr scenarios upload',
    'cr runs up': 'cr runs upload',
    'cr lease res': 'cr lease resolution',
    'cr webhooks de': 'cr webhooks delete',
    'cr tasks do': 'cr tasks done',
    'cr questions an': 'cr questions answer',
    'cr questions add Q --ri': 'cr questions add Q --risk',
    'cr merge-approval re': 'cr merge-approval record',
    'logs id --str': 'logs id --stream',
    'timings first.jsonl sec': 'timings first.jsonl second.jsonl',
    'wait id --tim': 'wait id --timeout',
    'last --js': 'last --json',
    'cancel id --tim': 'cancel id --tim',
    'status id --dry': 'status id --dry',
    'init --inter': 'init --interactive',
    'migrate --dr': 'migrate --dry-run',
    'run rel': 'run release',
    'list --base-only rel': 'list --base-only rel',
    'history def': 'history default',
    'validate --env sta': 'validate --env staging',
    'run --env ': 'run --env staging',
    'run release --env=sta': 'run release --env=staging',
    'run release --jobs=pub': 'run release --jobs=publish',
    'run release --jobs package,pu': 'run release --jobs package,publish',
    'run release --jobs publish,': 'run release --jobs publish,package',
    'list --require-passed bu': 'list --require-passed build',
    'run --config project.toml --jobs ot': 'run --config project.toml --jobs other',
    'run --config=project.toml --jobs ot': 'run --config=project.toml --jobs other',
    'run --jobs pub': 'run --jobs pub',
}

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    os.mkfifo(root / 'blocked.toml')
    (root / 'broken.toml').write_text('[[incomplete')
    for path in ('missing.toml', 'broken.toml', 'blocked.toml'):
        silent = subprocess.run([blood, '__complete', 'pos', '', 'run', '--config', path], cwd=root,
                                capture_output=True, timeout=2, check=True)
        assert not silent.stdout and not silent.stderr
    (root / 'project.toml').write_text("[[jobs]]\nname='other'\ncommand='true'\n")
    (root / 'goodflows.toml').write_text('''
[environments.staging.settings]
parallelism=2
[[jobs]]
name='build'
command='true'
[[jobs]]
name='$(touch injected)'
command='touch executed'
''')
    (root / 'goodflows.repo.toml').write_text('''
[[workflows.release.jobs]]
name='package'
command='touch executed'
[[workflows.release.jobs]]
name='publish'
command='touch executed'
''')
    assert subprocess.check_output([blood, '__complete', 'jobs', '', 'run'], cwd=root) == b'build\n'
    started = subprocess.check_output([blood, 'run', '--jobs=build', '--detach', '--json'], cwd=root)
    uid = json.loads(started)['run_id']
    subprocess.check_output([blood, 'wait', uid, '--json'], cwd=root, timeout=5)
    cases[f'status {uid[:8]}'] = f'status {uid}'
    cases[f'cancel {uid[:8]}'] = f'cancel {uid[:8]}'
    (root / 'artifacts').mkdir()
    (root / 'artifact.txt').touch()
    (root / 'second.jsonl').touch()
    bad = subprocess.run([blood, 'completions', 'unknown'], cwd=root, capture_output=True)
    assert bad.returncode == 2 and not bad.stdout, bad
    for shell, (command, setup) in shells.items():
        script = subprocess.check_output([blood, 'completions', shell], cwd=root)
        (root / 'completion').write_bytes(script)
        results = root / 'results'
        results.write_text('')
        # Record the arguments after Tab without executing workflows.
        lines = ''.join(f'goodflows {prefix}\t\n' for prefix in cases)
        session = subprocess.run(['script', '-qec', command, '/dev/null'], cwd=root,
                                 env=dict(os.environ, HOME=tmp, TERM='xterm', INPUTRC='/dev/null',
                                          PATH=f'{blood.parent}:{os.environ["PATH"]}'),
                                 input=f'{setup}\nsource ./completion\n{lines}exit\n',
                                 text=True, capture_output=True, timeout=15, check=True)
        actual = results.read_text().splitlines()
        assert len(actual) == len(cases), (shell, actual, session.stdout)
        for (prefix, expected), result in zip(cases.items(), actual):
            # Zsh removes the trailing directory slash on Enter.
            assert result.rstrip('/') == expected.rstrip('/'), (shell, prefix, expected, result)
        assert not (root / 'executed').exists() and not (root / 'injected').exists()
        print(f'Blood {shell} completions passed')

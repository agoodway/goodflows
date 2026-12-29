"""Exercise Tab in real interactive shells (requires util-linux script, bash, zsh and fish)."""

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
    'init --for': 'init --force',
    'init --wor': 'init --workflow',
    'init --template ge': 'init --template generic',
    'init --template=el': 'init --template=elixir',
    'init --config proj': 'init --config project.toml',
    'list --work': 'list --workflows',
    'validate ci --jo': 'validate ci --jobs',
    'run ci --dry': 'run ci --dry-run',
    'run --output f': 'run --output failures',
    'run --output=st': 'run --output=stream',
    'run --log-dir ar': 'run --log-dir artifacts/',
    'history --reg': 'history --regression-percent',
    'timings first.jsonl sec': 'timings first.jsonl second.jsonl',
    'wait id --tim': 'wait id --timeout',
    'last --js': 'last --json',
    'cancel id --tim': 'cancel id --tim',
    'status id --dry': 'status id --dry',
}

with TemporaryDirectory() as tmp:
    root = Path(tmp)
    (root / 'project.toml').touch()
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
                                 env=dict(os.environ, HOME=tmp, TERM='xterm', INPUTRC='/dev/null'),
                                 input=f'{setup}\nsource ./completion\n{lines}exit\n',
                                 text=True, capture_output=True, timeout=15, check=True)
        actual = results.read_text().splitlines()
        assert len(actual) == len(cases), (shell, actual, session.stdout)
        for (prefix, expected), result in zip(cases.items(), actual):
            # Zsh removes the trailing directory slash on Enter.
            assert result.rstrip('/') == expected.rstrip('/'), (shell, prefix, expected, result)
        print(f'Blood {shell} completions passed')

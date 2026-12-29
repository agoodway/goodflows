"""Check offline planning and optionally compare inspection JSON with Rust."""

import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


here = Path(__file__).resolve().parent
blood = here / 'goodflows'
rust = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    config = root / 'goodflows.toml'
    env = dict(os.environ, PATH=f'{root}:{os.environ["PATH"]}', PROJECT='invalid/project',
               GOODFLOWS_API_KEY='private-token')

    def run(command, code=0, binary=blood):
        p = subprocess.run([binary, *command.split(), '--json'], cwd=root, env=env,
                           capture_output=True, text=True, timeout=5)
        assert p.returncode == code, (command, p.stdout, p.stderr)
        assert 'private-token' not in p.stdout + p.stderr and 'op://' not in p.stdout + p.stderr
        return json.loads(p.stdout)

    config.write_bytes((here / 'demo.toml').read_bytes())
    layer = root / 'goodflows.repo.toml'
    layer.write_bytes((here / 'demo.repo.toml').read_bytes())
    for command in ('validate', 'validate ci', 'validate default --jobs=test', 'list ci',
                    'list default --env=small', 'list --workflows', 'list --workflows --env=small',
                    'list --base-only', 'list default --jobs=join --parallelism=3 --no-fail-fast',
                    'validate default --jobs=test --require-passed=test'):
        data = run(command)
        if rust:
            assert data == run(command, binary=rust), (command, data)
    plan = run('run ci --dry-run --env=small')
    assert plan['config_layers']['repo'] == 'applied'
    assert plan['jobs'][0]['caches'][0]['key']['files'] == ['package.lock']
    child, = plan['workflows']
    assert child['name'] == 'default' and child['jobs'][-1]['depends_on'] == ['test (1/2)', 'test (2/2)']
    assert run('run ci --dry-run --jobs=prepare')['workflows'] == []
    for command in ('run --dry-run --detach', 'validate --jobs=test', 'list ci --workflows'):
        assert run(command, 2)['code'] == 'usage'
    layer.unlink()

    config.write_text('''[[jobs]]
name='checks'
shell=false
[[jobs.steps]]
id='direct'
condition={shell='test -f input'}
command='touch evaluated'
[[jobs.steps]]
id='script'
shell=true
command='echo ok > result'
''')
    listed = run('list')
    assert listed['jobs'] == run('run --dry-run')['jobs']
    if rust:
        assert listed == run('list', binary=rust)
        for command in ['list', 'validate']:
            assert subprocess.check_output([blood, command], cwd=root) == subprocess.check_output([rust, command], cwd=root)
    for path in ['missing', 'goodflows.toml']:
        config.write_text(f"[environments.unused.settings]\nworkdir='{path}'\n[[jobs]]\nname='a'\ncommand='touch evaluated'\n")
        assert run('run', 2)['code'] == 'config_invalid'
    assert not (root / 'evaluated').exists()

    op = root / 'op'
    op.write_text('#!/bin/sh\ntouch read-secret\nexit 1\n')
    op.chmod(0o700)
    config.write_text('''
[settings]
history=true
[settings.secrets]
KEY='op://vault/item/field'
[reporting]
project_env='PROJECT'
history=true
[[jobs]]
name='test'
condition='touch condition'
command='touch command'
secrets=['KEY']
''')
    assert run('validate')['jobs'] == 1
    assert run('list')['reporting']['project_env'] == 'PROJECT'
    assert run('run --dry-run --require-reporting')['jobs'][0]['secrets'] == ['KEY']
    assert set(root.iterdir()) == {config, op}

    config.write_text('''
[environments.small.partitions]
test=2
[[workflows.split.jobs]]
name='test'
partitions=3
command='true'
[[workflows.single.jobs]]
name='test'
command='true'
[[workflows.single.jobs]]
name='lint'
command='touch ran'
''')
    for binary in [blood, rust] if rust else [blood]:
        run('list --workflows', binary=binary)
        run('validate split --env=small', binary=binary)
        run('validate single --env=small', 2, binary)
        run('run single --env=small --jobs=lint', 2, binary)
        assert not (root / 'ran').exists()
        run('validate', 2, binary)
        typo = run('run split --env=small --jobs=tset', 2, binary)
        assert (typo['workflow'], typo['environment'], typo['hint']) == ('split', 'small', "did you mean 'test'?")
        assert 'hint' not in run('run split --jobs=unrelated', 2, binary)

    config.write_text("require_passed=['TSET','lint','lint','']\n[[jobs]]\nname='test'\ncommand='true'\n"
                      "[[jobs]]\nname='lint'\ncommand='true'\n")
    problems = run('validate', 2)['problems']
    assert len(problems) == 3 and "did you mean 'test'?" in problems[0]
    if rust:
        assert problems == run('validate', 2, rust)['problems']

    config.write_text("[[jobs]]\nname='bad'\ncommand=''\ntimeout_secs=0\ndepends_on=['missing']\n")
    assert len(run('validate', 2)['problems']) == 3
    config.write_text(''.join(f"[[jobs]]\nname='{name}'\ncommand='true'\ndepends_on=['{dep}']\n"
                              for name, dep in [('later', 'a'), ('a', 'b'), ('b', 'a')]))
    cycle = run('run --dry-run', 2)['message']
    assert 'a -> b -> a' in cycle and 'later' not in cycle

print('Blood inspection checks passed')

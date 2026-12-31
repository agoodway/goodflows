"""Check offline resources and project-local installs, optionally against Rust."""

import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

from check_reference import reference

here = Path(__file__).resolve().parent
repo = here.parent
blood = here / 'goodflows'
rust = reference(blood)


def exercise(binary, root):
    root.mkdir()
    (root / 'goodflows.toml').write_text('invalid config!')
    results = []

    def run(*args, env=None, code=0, human=False):
        cmd = [binary, *args] if human else [binary, *args, '--json']
        p = subprocess.run(cmd, cwd=root, env=env or {}, capture_output=True, timeout=5)
        assert p.returncode == code, (cmd, p.returncode, p.stderr, p.stdout[:300])
        value = p.stdout if human else json.loads(p.stdout)
        results.append((args, value))
        return value

    catalog = run('schema', 'list')
    assert run('--version', human=True) == f"goodflows {catalog['goodflows_version']}\n".encode()
    assert len(catalog['formats']) == 7
    assert any(entry['format'] == 'code-review/1' for entry in catalog['formats'])
    run('schema', 'list', human=True)
    for entry in catalog['formats']:
        for source in entry['sources'] or ['']:
            flags = ['--source', source] if source else []
            doc = run('schema', 'show', entry['format'], *flags)
            assert doc['format'] == entry['format'] and doc['source'] == (source or None)
            assert doc['validate'] == entry['validate'] and doc['template']
            assert run('schema', 'show', *([f'--source={source}'] if source else []), entry['name']) == doc
            assert doc['template'].encode() in run('schema', 'show', entry['name'], *flags, human=True)
    for args in [('qa-scenarios',), ('feature-file', '--source', 'intent'), ('review-policy/2',), ('unknown',)]:
        assert run('schema', 'show', *args, code=2)['code'] == 'usage'
    assert run('agents', human=True).endswith((repo / 'src/agents_guide.md').read_bytes())
    assert run('agents', code=2)['code'] == 'usage'
    assert run('skills', 'update', code=2)['code'] == 'no_skills_installed'
    mixed = dict(AGENT='amp', CLAUDECODE='1', AI_AGENT='claude-code_2', GROK_SESSION_ID='private')
    assert run('skills', 'install', env=mixed, code=2)['code'] == 'ambiguous_harness'
    assert list(root.iterdir()) == [root / 'goodflows.toml']

    guide = root / 'AGENTS.md'
    guide.write_bytes(b'keep\r\n<!-- goodflows:formats -->\r\nstale\r\n<!-- /goodflows:formats -->\r\ntail')
    first = run('skills', 'install', env={'CODEX_HOME': 'home'})
    assert first['source'] == 'default' and first['harnesses'] == []
    assert guide.read_bytes().startswith(b'keep\r\n<!-- goodflows:formats -->\n')
    assert guide.read_bytes().endswith(b'<!-- /goodflows:formats -->\ntail')
    assert 'AGENTS.md' not in run('skills', 'install')['files']
    assert not (root / '.amp').exists()
    (root / 'plugin-root').mkdir()
    (root / '.amp').symlink_to('plugin-root')
    claude = root / 'CLAUDE.md'
    claude.write_text('  @AGENTS.md  \n')
    assert 'CLAUDE.md' not in run('skills', 'install', '--harness=claude', env=mixed)['files']
    claude.write_text('custom')
    run('skills', 'install', '--harness', 'grok', human=True)
    shared = dict(AMP_CURRENT_THREAD_ID='thread', CODEX_THREAD_ID='id', CURSOR_AGENT='1',
                  GEMINI_CLI='1', OPENCODE='1', T3CODE_PROJECT_ROOT='project')
    assert run('skills', 'install', env=shared)['harnesses'] == ['amp', 'codex', 'cursor', 'gemini', 'opencode', 't3']
    plugin = root / '.amp/plugins/goodflows.ts'
    assert plugin.read_bytes() == (repo / '.amp/plugins/goodflows.ts').read_bytes()
    plugin.unlink()
    plugin.symlink_to(guide)
    previous = guide.read_bytes()
    retired = root / '.agents/skills/gf-change-explore'
    retired.mkdir()
    (retired / 'SKILL.md').write_text('old')
    (root / '.grok/skills/gf-setup/replay.py').write_text('outdated')
    updated = run('skills', 'update')
    assert updated['removed'] == ['.agents/skills/gf-change-explore'] and not retired.exists()
    assert 'CLAUDE.md' in updated['files'] and claude.read_text().startswith('custom\n\n')
    assert not plugin.is_symlink() and guide.read_bytes() == previous
    assert plugin.read_bytes() == (repo / '.amp/plugins/goodflows.ts').read_bytes()
    assert updated['directories'] == ['.agents/skills', '.claude/skills', '.grok/skills']
    for directory in updated['directories']:
        for original in (repo / 'skills').glob('*/*'):
            if original.is_file():
                installed = root / directory / original.relative_to(repo / 'skills')
                assert installed.read_bytes() == original.read_bytes(), (binary, original)
    run('skills', 'update', human=True)
    results.append(('tree', {p.relative_to(root): p.read_bytes() for p in root.rglob('*') if p.is_file()}))
    return results


with TemporaryDirectory() as tmp:
    root = Path(tmp)
    actual = exercise(blood, root / 'blood')
    if rust:
        expected = exercise(rust, root / 'rust')
        for (args, got), (_, want) in zip(actual, expected, strict=True):
            assert got == want, args
    paths = [()]
    root_flags = set()
    option = re.compile(r'^ +(?:-., )?(--[a-z][-a-z0-9]*)', re.M)
    for path in paths:
        help_text = subprocess.check_output([blood, *path, '--help'], cwd=root / 'blood', text=True)
        assert 'Usage: goodflows' in help_text, path
        assert subprocess.check_output([blood, 'help', *path], cwd=root, text=True) == help_text
        catalog = help_text
        if rust:
            catalog = subprocess.check_output([rust, *path, '--help'], cwd=root, text=True)
            usage = next(line for line in catalog.splitlines() if line.startswith('Usage:'))
            assert usage in help_text.splitlines(), (path, usage)
            flags = set(option.findall(catalog))
            missing = flags - root_flags - set(option.findall(help_text))
            assert not missing, (path, missing)
            if not path:
                root_flags = flags
        commands = catalog.partition('Commands:\n')[2].partition('\n\n')[0]
        paths.extend((*path, name) for name in re.findall(r'^  ([a-z0-9-]+) ', commands, re.M) if name != 'help')
    assert ('cr', 'scenarios', 'upload') in paths
    print(f'Checked help for {len(paths)-1} command paths')

    outside = root / 'outside'
    outside.mkdir()
    for name in ('.agents', '.amp'):
        project = root / f'linked-{name}'
        project.mkdir()
        (project / name).symlink_to(outside)
        p = subprocess.run([blood, 'skills', 'install', '--harness', 'amp'], cwd=project, capture_output=True)
        assert p.returncode != 0 and not list(outside.iterdir())
        if name == '.amp':
            assert p.returncode == 1 and b'.amp is a symbolic link out of this directory' in p.stderr
            assert (project / 'AGENTS.md').exists()

print('Offline schema, agent guide, skill installation and updates passed')

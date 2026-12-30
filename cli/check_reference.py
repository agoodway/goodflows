"""Resolve an explicitly supplied historical CLI for compatibility checks."""

from filecmp import cmp
from pathlib import Path
import sys


def reference(binary, index=1):
    if len(sys.argv) <= index:
        return None
    path = Path(sys.argv[index]).resolve()
    if not path.is_file():
        raise SystemExit(f'Reference CLI not found: {path}')
    if cmp(binary, path, shallow=False):
        raise SystemExit('Pass a distinct historical CLI, not the binary under test')
    return path

"""Build a Blood release archive and checksum locally. Never upload them."""

import argparse
import gzip
import hashlib
from pathlib import Path
import platform
import re
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory


here = Path(__file__).resolve().parent
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('target', choices=[f'{arch}-{os}' for arch in ('x86_64', 'aarch64')
                                       for os in ('unknown-linux-gnu', 'apple-darwin')])
parser.add_argument('output', type=Path)
args = parser.parse_args()
target = args.target
arch = target.split('-')[0]
version = (here / 'VERSION').read_text().strip()
subprocess.run([sys.executable, here / 'refresh_bundle.py', '--check'], check=True)
if subprocess.check_output(['blood', '--version'], text=True).split()[1] != '0.0.26':
    parser.error('install Blood 0.0.26')
subprocess.run(['blood', 'pkg', 'fetch'], cwd=here, check=True)
subprocess.run(['blood', 'lint', '--frozen'], cwd=here, check=True)

args.output.mkdir(parents=True, exist_ok=True)
with TemporaryDirectory(dir=args.output) as tmp:
    stage = Path(tmp).resolve()
    binary = stage / 'goodflows'
    subprocess.run(['blood', 'build', '--release', '--frozen', '--target', target, '-o', binary],
                   cwd=here, check=True)
    data = binary.read_bytes()
    if b'GOODFLOWS_TEST_' in data:
        parser.error('refusing to package a test build')
    if target.endswith('linux-gnu'):
        machine = {'x86_64': 62, 'aarch64': 183}[arch]
        if not data.startswith(b'\x7fELF\x02\x01') or int.from_bytes(data[18:20], 'little') != machine:
            parser.error(f'expected a Linux {arch} executable')
        symbols = subprocess.check_output(['readelf', '-V', binary], text=True)
        versions = [tuple(map(int, v.split('.'))) for v in re.findall(r'GLIBC_([0-9.]+)', symbols)]
        if not versions or max(versions) > (2, 36):
            parser.error('expected a glibc executable compatible with Debian 12')
    else:
        subprocess.run(['lipo', binary, '-verify_arch', 'arm64' if arch == 'aarch64' else arch], check=True)
    if platform.machine().replace('arm64', 'aarch64') == arch:
        if subprocess.check_output([binary, '--version'], text=True).strip() != f'goodflows {version}':
            parser.error('built executable does not match VERSION')

    archive = stage / f'goodflows-blood-v{version}-{target}.tar.gz'
    with archive.open('wb') as raw, gzip.GzipFile(filename='', fileobj=raw, mode='wb', mtime=0) as gz, \
            tarfile.open(fileobj=gz, mode='w', format=tarfile.USTAR_FORMAT) as tar:
        for path in (binary, here / 'README.md', here.parents[1] / 'LICENSE'):
            entry = tarfile.TarInfo(path.name)
            entry.size = path.stat().st_size
            entry.mode = 0o755 if path == binary else 0o644
            with path.open('rb') as src:
                tar.addfile(entry, src)
    checksum = stage / (archive.name + '.sha256')
    checksum.write_text(f'{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n')
    for file in (archive, checksum):
        print(file.replace(args.output / file.name))

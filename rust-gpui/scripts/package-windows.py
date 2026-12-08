import argparse
import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = 'x86_64-pc-windows-msvc'


def require(condition, message):
    if not condition:
        raise ValueError(message)


def release_packages():
    metadata = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--locked', '--offline', '--format-version', '1',
         '--filter-platform', TARGET, '--no-default-features', '--features', 'native-ui'], cwd=ROOT))
    nodes = {node['id']: node for node in metadata['resolve']['nodes']}
    selected = set()
    pending = [metadata['resolve']['root']]
    while pending:
        package_id = pending.pop()
        if package_id in selected:
            continue
        selected.add(package_id)
        pending.extend(dependency['pkg'] for dependency in nodes[package_id]['deps']
                       if any(kind['kind'] != 'dev' for kind in dependency['dep_kinds']))
    tree = subprocess.check_output(
        ['cargo', 'tree', '--locked', '--offline', '--target', TARGET, '--no-default-features',
         '--features', 'native-ui', '--edges', 'normal,build', '--prefix', 'none',
         '--format', '{p}|{f}'], cwd=ROOT, text=True)
    release_keys = set()
    for line in tree.splitlines():
        package, separator, features = line.partition('|')
        fields = package.split()
        require(separator and len(fields) >= 2 and fields[1].startswith('v'),
                f'Unexpected Cargo release dependency: {line}')
        release_keys.add((fields[0], fields[1][1:]))
        enabled = set(features.split(' ', 1)[0].split(','))
        require(not {'ui-tests', 'test-support', 'screen-capture', 'draftnote-test-metrics'} & enabled,
                f'Test or capture features enabled: {package}')
    packages = sorted((item for item in metadata['packages'] if item['id'] in selected and
                       (item['name'], item['version']) in release_keys),
                      key=lambda item: (item['name'], item['version']))
    require(len(packages) == len(release_keys), 'Cargo metadata and release dependency graph disagree')
    version = next(item['version'] for item in packages if item['name'] == 'draftnote-gpui')
    return version, packages


def package(binary, output):
    require(sys.platform == 'win32', 'Packaging requires Windows')
    binary = binary.resolve(strict=True)
    output = output.resolve()
    require(output != ROOT and output not in ROOT.parents, 'Output must not be the source root or an ancestor')
    archive = output / 'draftnote-win-amd64.zip'
    require(not archive.exists(), 'Refusing to overwrite an existing Windows archive')
    data = binary.read_bytes()
    require(data[:2] == b'MZ' and len(data) >= 64, 'Expected a Windows executable')
    offset = struct.unpack_from('<I', data, 0x3c)[0]
    require(offset + 24 <= len(data) and data[offset:offset + 4] == b'PE\0\0', 'Invalid PE header')
    require(struct.unpack_from('<H', data, offset + 4)[0] == 0x8664, 'Expected a Windows x64 executable')
    version, _ = release_packages()
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.windows-package-', dir=output) as temporary:
        stage = Path(temporary)
        shutil.copy2(binary, stage / 'draftnote-win-amd64.exe')
        packaged = stage / archive.name
        with zipfile.ZipFile(packaged, 'x', compression=zipfile.ZIP_DEFLATED, compresslevel=9,
                             strict_timestamps=False) as bundle:
            bundle.write(stage / 'draftnote-win-amd64.exe', 'draftnote-win-amd64.exe')
        with zipfile.ZipFile(packaged) as bundle:
            require(bundle.testzip() is None, 'Windows archive checksum failure')
            require(bundle.namelist() == ['draftnote-win-amd64.exe'],
                    'Windows archive must contain only the executable')
            require(bundle.read('draftnote-win-amd64.exe') == data, 'Packaged executable differs from build')
        packaged.rename(archive)
    with archive.open('rb') as stream:
        checksum = hashlib.file_digest(stream, 'sha256').hexdigest()
    print(json.dumps({'version': version, 'architecture': 'x64', 'archive': str(archive),
                      'sha256': checksum, 'signing': 'unsigned'}))


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--output', type=Path, default=ROOT / 'dist')
    args = parser.parse_args()
    package(args.binary, args.output)

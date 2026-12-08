import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = 'aarch64-apple-darwin'
FEATURES = ['native-ui']


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha256(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def release_packages():
    metadata = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--locked', '--offline', '--format-version', '1',
         '--filter-platform', TARGET, '--no-default-features', '--features', ','.join(FEATURES)], cwd=ROOT))
    nodes = {node['id']: node for node in metadata['resolve']['nodes']}
    selected = set()
    pending = [metadata['resolve']['root']]
    while pending:
        package_id = pending.pop()
        if package_id in selected:
            continue
        selected.add(package_id)
        node = nodes[package_id]
        pending.extend(dependency['pkg'] for dependency in node['deps']
                       if any(kind['kind'] != 'dev' for kind in dependency['dep_kinds']))
    tree = subprocess.check_output(
        ['cargo', 'tree', '--locked', '--offline', '--target', TARGET, '--no-default-features',
         '--features', ','.join(FEATURES), '--edges', 'normal,build', '--prefix', 'none',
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


def symbols(binary):
    data = binary.read_bytes()
    require(data[:4] == b'\xcf\xfa\xed\xfe', 'Expected little-endian 64-bit Mach-O')
    require(struct.unpack_from('<I', data, 4)[0] == 0x100000c, 'Expected arm64 Mach-O')
    count = struct.unpack_from('<I', data, 16)[0]
    offset = 32
    result = {'debug': 0, 'linker_marker': 0, 'local': 0, 'external': 0, 'undefined': 0, 'dwarf': False}
    for _ in range(count):
        command, size = struct.unpack_from('<II', data, offset)
        require(size >= 8 and offset + size <= len(data), 'Invalid Mach-O load command')
        if command == 0x19:
            result['dwarf'] |= data[offset + 8:offset + 24].rstrip(b'\0') == b'__DWARF'
        if command == 0x2:
            _, _, symoff, nsyms, stroff, strsize = struct.unpack_from('<6I', data, offset)
            result['symbols'] = nsyms
            result['string_bytes'] = strsize
            for index in range(nsyms):
                kind = data[symoff + index * 16 + 4]
                string_index = struct.unpack_from('<I', data, symoff + index * 16)[0]
                name_start = stroff + string_index
                name = data[name_start:data.find(b'\0', name_start)]
                if kind == 0x3c and name == b'radr://5614542':
                    result['linker_marker'] += 1
                elif kind & 0xe0:
                    result['debug'] += 1
                elif kind & 0x0e == 0:
                    result['undefined'] += 1
                elif kind & 1:
                    result['external'] += 1
                else:
                    result['local'] += 1
        offset += size
    require('symbols' in result, 'Mach-O symbol table missing')
    return result


def dynamic_symbols(binary):
    return subprocess.check_output(['/usr/bin/nm', '-g', '-j', str(binary)])


def verify_bundle(app, version):
    contents = app / 'Contents'
    resources = contents / 'Resources'
    plist = plistlib.loads((contents / 'Info.plist').read_bytes())
    expected = {'CFBundleName': 'draftnote', 'CFBundleDisplayName': 'draftnote',
                'CFBundleIdentifier': 'com.draftnote.gpui', 'CFBundleExecutable': 'draftnote-gpui',
                'CFBundleIconFile': 'Draftnote.icns', 'CFBundleShortVersionString': version,
                'LSMinimumSystemVersion': '14.0'}
    for key, value in expected.items():
        require(plist.get(key) == value, f'Bundle metadata mismatch: {key}')
    executable = contents / 'MacOS/draftnote-gpui'
    require(os.access(executable, os.X_OK), 'Packaged binary is not executable')
    summary = symbols(executable)
    require(not summary['dwarf'] and summary['debug'] == 0 and summary['local'] <= 1,
            f'Unstripped release symbols: {summary}')
    signature = subprocess.check_output(['/usr/bin/codesign', '-d', '--verbose=4', str(app)],
                                        text=True, stderr=subprocess.STDOUT)
    require('Signature=adhoc' in signature, 'Expected ad-hoc bundle signature')
    subprocess.run(['/usr/bin/codesign', '--verify', '--strict', str(app)], check=True)
    require((resources / 'Draftnote.icns').read_bytes() == (ROOT / 'assets/appicon.icns').read_bytes(),
            'Packaged Dock icon differs from the product asset')
    expected_files = {'Contents/Info.plist', 'Contents/MacOS/draftnote-gpui',
                      'Contents/Resources/Draftnote.icns',
                      'Contents/_CodeSignature/CodeResources'}
    actual_files = {str(path.relative_to(app)) for path in app.rglob('*') if path.is_file()}
    require(actual_files == expected_files, 'Missing or unexpected runtime app files')
    expected_entries = set(expected_files)
    for name in expected_files:
        expected_entries.update(str(parent) for parent in Path(name).parents if str(parent) != '.')
    require({str(path.relative_to(app)) for path in app.rglob('*')} == expected_entries,
            'Missing or unexpected runtime app directories')
    require(not any(path.is_symlink() for path in app.rglob('*')), 'Unexpected runtime symlink')
    return summary


def verify_image(image, app, version, output):
    information = plistlib.loads(subprocess.check_output(['/usr/bin/hdiutil', 'imageinfo', '-plist', str(image)]))
    require(information['Format'] == 'UDZO', 'Expected compressed read-only DMG')
    with tempfile.TemporaryDirectory(prefix='.verify-dmg-', dir=output) as temporary:
        mount = Path(temporary) / 'mount'
        mount.mkdir()
        subprocess.run(['/usr/bin/hdiutil', 'attach', '-readonly', '-nobrowse', '-noautoopen',
                        '-mountpoint', str(mount), str(image)], check=True, capture_output=True)
        try:
            require({path.name for path in mount.iterdir()} == {app.name, 'Applications'},
                    'Missing or unexpected DMG contents')
            link = mount / 'Applications'
            require(link.is_symlink() and os.readlink(link) == '/Applications', 'DMG Applications link missing')
            mounted = mount / app.name
            verify_bundle(mounted, version)
            require(sha256(mounted / 'Contents/MacOS/draftnote-gpui') == sha256(app / 'Contents/MacOS/draftnote-gpui'),
                    'DMG executable differs from signed app')
        finally:
            subprocess.run(['/usr/bin/hdiutil', 'detach', str(mount)], check=True, capture_output=True)


def verify_output(output, version, dmg):
    app = output / 'draftnote.app'
    expected = {app.name}
    image = output / f'draftnote-{version}.dmg'
    if dmg:
        expected.add(image.name)
    require({path.name for path in output.iterdir()} == expected, 'Missing or unexpected package artifacts')
    summary = verify_bundle(app, version)
    if dmg:
        verify_image(image, app, version, output)
    print(json.dumps({'verified': True, 'architecture': 'arm64', 'bundle': str(app),
                      'readonly_dmg': dmg, 'symbols': summary,
                      'signing': 'ad-hoc', 'notarized': False}))


def install_bundle_identity(bundle, version, icon):
    contents = bundle / 'Contents'
    resources = contents / 'Resources'
    resources.mkdir(parents=True)
    shutil.copy2(icon, resources / 'Draftnote.icns')
    plist = {'CFBundleName': 'draftnote', 'CFBundleDisplayName': 'draftnote',
             'CFBundleIdentifier': 'com.draftnote.gpui', 'CFBundleExecutable': 'draftnote-gpui',
             'CFBundleIconFile': 'Draftnote.icns', 'CFBundlePackageType': 'APPL',
             'CFBundleShortVersionString': version, 'CFBundleVersion': version,
             'LSMinimumSystemVersion': '14.0', 'NSHighResolutionCapable': True,
             'NSSupportsAutomaticGraphicsSwitching': True}
    with (contents / 'Info.plist').open('wb') as stream:
        plistlib.dump(plist, stream)


def package(binary, output, dmg=False, verify=False, verify_only=False):
    if sys.platform != 'darwin':
        raise SystemExit('Packaging requires macOS')
    require(output != ROOT and output not in ROOT.parents, 'Output must not be the source root or an ancestor of it')
    version, _ = release_packages()
    if verify_only:
        verify_output(output, version, dmg)
        return
    binary = binary.resolve(strict=True)
    output.mkdir(parents=True, exist_ok=True)
    require(not any(output.iterdir()), 'Refusing to overwrite or mix existing package artifacts')
    app = output / 'draftnote.app'
    with tempfile.TemporaryDirectory(prefix='.package-', dir=output) as temporary:
        stage = Path(temporary)
        bundle = stage / app.name
        install_bundle_identity(bundle, version, ROOT / 'assets/appicon.icns')
        contents = bundle / 'Contents'
        (contents / 'MacOS').mkdir()
        executable = contents / 'MacOS/draftnote-gpui'
        shutil.copy2(binary, executable)
        symbols(executable)
        dynamic_before = dynamic_symbols(executable)
        subprocess.run(['/usr/bin/strip', '-S', '-x', str(executable)], check=True)
        require(dynamic_symbols(executable) == dynamic_before, 'Stripping changed external definitions or imports')
        subprocess.run(['/usr/bin/codesign', '--force', '--sign', '-', str(executable)], check=True)
        subprocess.run(['/usr/bin/codesign', '--force', '--sign', '-', str(bundle)], check=True)
        subprocess.run(['/usr/bin/codesign', '--verify', '--strict', str(bundle)], check=True)
        bundle.rename(app)
    print(app)
    if dmg:
        image = output / f'draftnote-{version}.dmg'
        with tempfile.TemporaryDirectory(prefix='.dmg-', dir=output) as temporary:
            stage = Path(temporary)
            shutil.copytree(app, stage / app.name)
            (stage / 'Applications').symlink_to('/Applications', target_is_directory=True)
            subprocess.run(['/usr/bin/hdiutil', 'create', '-volname', 'draftnote', '-srcfolder',
                            str(stage), '-format', 'UDZO', '-imagekey', 'zlib-level=9', str(image)], check=True)
        print(image)
    if verify:
        verify_output(output, version, dmg)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path)
    parser.add_argument('--output', type=Path, default=ROOT / 'dist')
    parser.add_argument('--dmg', action='store_true')
    parser.add_argument('--verify', action='store_true')
    parser.add_argument('--verify-only', action='store_true')
    args = parser.parse_args()
    target = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target'))
    package(args.binary or target / 'release/draftnote-gpui', args.output.resolve(),
            args.dmg, args.verify, args.verify_only)

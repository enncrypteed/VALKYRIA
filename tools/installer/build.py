"""Build the offline VALKYRIA installer from the two current Windows binaries."""
from pathlib import Path
import argparse
import csv
import hashlib
import json
import os
import re
import shutil
import subprocess
import tomllib
import uuid

HERE = Path(__file__).resolve().parent
SOURCE = HERE.parents[1]
LAUNCHER = SOURCE / 'crates/valkyria-launcher'
BRANDING = SOURCE / 'branding'
VERSION = tomllib.loads((LAUNCHER / 'Cargo.toml').read_text('utf-8'))['package']['version']
FRAMEWORK = Path(os.environ['WINDIR']) / 'Microsoft.NET/Framework64/v4.0.30319'
FILES = ('VALKYRIA Launcher.exe', 'valkyria-muninn.exe', 'LICENSE', 'LICENSE.ru.txt',
         'geologica-OFL.txt', 'Inter-OFL.txt', 'Manrope-OFL.txt', 'onest-OFL.txt')


def sha(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def stage_release(release, work):
    """Stage only program binaries and notices, outside the user's installation."""
    client = work / 'payload'
    client.mkdir(exist_ok=True)
    shutil.copyfile(release / 'valkyria-launcher.exe', client / 'VALKYRIA Launcher.exe')
    shutil.copyfile(release / 'valkyria-muninn.exe', client / 'valkyria-muninn.exe')
    for name in FILES[2:]:
        directory = SOURCE if name.startswith('LICENSE') else SOURCE / 'crates/valkyria-ui/assets'
        shutil.copyfile(directory / name, client / name)
    return client


def languages(out):
    packs = (LAUNCHER / 'src/desktop/languages.rs').read_text('utf-8')
    legal = (LAUNCHER / 'src/desktop/legal.rs').read_text('utf-8')
    revision = re.search(r'const REVISION: &str = "([^"]+)"', legal)[1]
    with (HERE / 'strings.tsv').open(encoding='utf-8') as f:
        data = list(csv.DictReader(f, delimiter='\t'))
    keys = ('name', 'back', 'close', 'docs', 'terms', 'privacy', 'license', 'agree',
            'optional', 'launch', 'launch_hint', 'online', 'online_hint', 'language')
    for lang in data:
        code = lang['code']
        pack = packs.split('code: "' + code + '",', 1)[1].split('documents:', 1)[0]
        for k in keys:
            lang[k] = json.loads(re.search(r'^\s*' + k + r': (".*"),\s*$', pack, re.M)[1])
        for doc in ('terms', 'privacy', 'eula'):
            lang[doc + '_body'] = (LAUNCHER / 'legal' / (doc + '.' + code + '.txt')).read_text('utf-8')
        if not all(lang.values()):
            raise ValueError('Missing translation for ' + code)
    if {d['code'] for d in data} != set(re.findall(r'code: "(\w+)",', packs)):
        raise ValueError('Installer languages do not match launcher')
    out.write_text(json.dumps(data, ensure_ascii=False), 'utf-8')
    return revision


def main():
    parser = argparse.ArgumentParser()
    inputs = parser.add_mutually_exclusive_group()
    inputs.add_argument('--client', type=Path, default=SOURCE.parent / 'Build/Client')
    inputs.add_argument('--release-dir', type=Path, help='Stage both .exe files directly from Cargo output')
    parser.add_argument('--out', type=Path, default=SOURCE.parent / 'Build')
    parser.add_argument('--work', type=Path, default=SOURCE / 'target/installer')
    parser.add_argument('--wix', default=shutil.which('wix'))
    parser.add_argument('--preview', action='store_true', help='Build the isolated UI test executable')
    args = parser.parse_args()
    work = args.work.resolve()
    client = args.client.resolve()
    work.mkdir(parents=True, exist_ok=True)
    args.out.mkdir(parents=True, exist_ok=True)
    fonts = LAUNCHER / 'ui/fonts'
    revision = languages(work / 'strings.json')
    msi = work / 'VALKYRIA.msi'
    product = '{' + str(uuid.uuid4()).upper() + '}'
    alternate = work / 'Relocate.msi'
    cabinet = work / 'VALKYRIA.cab'
    if not args.preview:
        if not args.wix:
            parser.error('Supply --wix or install the WiX 5 tool')
        if args.release_dir:
            client = stage_release(args.release_dir, work)
        for file in FILES:
            if not (client / file).is_file():
                raise FileNotFoundError(client / file)
        # A move must be a transactional major upgrade, even on a second run
        # of this exact setup. Both product identities use the same cabinet.
        for package, code in ((msi, product), (alternate, '{' + str(uuid.uuid4()).upper() + '}')):
            subprocess.run([args.wix, 'build', str(HERE / 'Product.wxs'), '-arch', 'x64',
                            '-d', 'Version=' + VERSION, '-d', 'Product=' + code, '-d', 'Client=' + str(client),
                            '-d', 'Icon=' + str(BRANDING / 'launcher.ico'),
                            '-d', 'Fonts=' + str(fonts),
                            '-cc', str(work / 'cabs'), '-o', str(package)], check=True)
            if package == msi:
                shared_hash = sha(cabinet)
            elif sha(cabinet) != shared_hash:
                raise ValueError('Both installer packages must use the same payload')
    config = work / 'BuildInfo.cs'
    config.write_text('internal static class BuildInfo {\n'
                      '    public const string Product = "' + product + '";\n'
                      '    public const string Revision = "' + revision + '";\n'
                      '    public const string Version = "' + VERSION + '";\n'
                      '    public const string PackageHash = "' + ('' if args.preview else sha(msi)) + '";\n'
                      '    public const string MoveHash = "' + ('' if args.preview else sha(alternate)) + '";\n'
                      '    public const string CabinetHash = "' + ('' if args.preview else shared_hash) + '";\n'
                      '}\n', 'utf-8')
    exe = work / ('Preview.exe' if args.preview else 'VALKYRIA-Setup.exe')
    references = ['System.dll', 'System.Core.dll', 'System.Xaml.dll', 'System.Web.Extensions.dll',
                  'WPF/WindowsBase.dll', 'WPF/PresentationCore.dll',
                  'WPF/PresentationFramework.dll']
    # WPF resolves private pack fonts from the entry assembly's .g.resources.
    font_bundle = work / (exe.stem + '.g.resources')
    helper = work / 'BuildFonts.exe'
    subprocess.run([FRAMEWORK / 'csc.exe', '/nologo', '/out:' + str(helper),
                    HERE / 'BuildFonts.cs'], check=True)
    subprocess.run([helper, fonts, font_bundle], check=True)
    resources = {font_bundle.name: font_bundle, 'Manrope-OFL.txt': fonts / 'Manrope-OFL.txt',
                 'strings': work / 'strings.json', 'window': HERE / 'Setup.xaml',
                 'wing': BRANDING / 'valk-64.png', 'word': SOURCE / 'crates/valkyria-ui/assets/valkyria.a8'}
    if not args.preview:
        resources.update(package=msi, relocate=alternate, cabinet=cabinet)
    command = [str(FRAMEWORK / 'csc.exe'), '/nologo', '/target:winexe', '/platform:x64', '/optimize+',
               '/codepage:65001', '/win32manifest:' + str(HERE / 'setup.manifest'),
               '/win32icon:' + str(BRANDING / 'launcher.ico'), '/out:' + str(exe)]
    command.extend('/reference:' + str(FRAMEWORK / ref) for ref in references)
    command.extend('/resource:' + str(path) + ',' + name for name, path in resources.items())
    if args.preview:
        command.extend(['/define:PREVIEW', str(HERE / 'SetupChecks.cs')])
    command.extend([str(HERE / 'Setup.cs'), str(HERE / 'FolderPicker.cs'), str(config)])
    subprocess.run(command, check=True)
    if not args.preview:
        dest = args.out / exe.name
        if exe != dest:
            shutil.copyfile(exe, dest)
        dest.with_suffix('.exe.sha256').write_text(sha(dest) + '  ' + dest.name + '\n', 'ascii')
        print(dest, sha(dest))
    else:
        print(exe)


if __name__ == '__main__':
    main()

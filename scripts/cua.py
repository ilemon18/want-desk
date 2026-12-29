"""Pin and stage the official Cua Driver sidecars. Never invoke its global installer."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import tarfile
import urllib.request
import zipfile

PIN = Path(__file__).with_suffix('.json')
CACHE = PIN.parent.parent / 'target' / 'cua'
REPO = 'trycua/cua'
ASSETS = {
    'macos': ('darwin-universal-binary.tar.gz', ['cua-driver']),
    'windows': ('windows-x86_64-binary.zip', ['cua-driver.exe', 'cua-driver-uia.exe']),
}


def pin(version):
    if not re.fullmatch(r'\d+\.\d+\.\d+', version):
        raise ValueError('Expected X.Y.Z')
    url = f'https://api.github.com/repos/{REPO}/releases/tags/cua-driver-rs-v{version}'
    with urllib.request.urlopen(url, timeout=30) as response:
        release = json.load(response)
    if release['draft'] or release['prerelease']:
        raise ValueError('Expected stable release')
    hashes = {a['name']: a['digest'] for a in release['assets']}
    data = {'version': version}
    for suffix, _ in ASSETS.values():
        digest = hashes[f'cua-driver-rs-{version}-{suffix}']
        if not re.fullmatch('sha256:[0-9a-f]{64}', digest):
            raise ValueError('Missing SHA-256')
        data[suffix] = digest[7:]
    PIN.write_text(json.dumps(data, indent=2) + '\n', encoding='utf8')


def stage(platform):
    lock = json.loads(PIN.read_text(encoding='utf8'))
    version = lock['version']
    suffix, names = ASSETS[platform]
    archive = CACHE / f'cua-driver-rs-{version}-{suffix}'
    CACHE.mkdir(parents=True, exist_ok=True)
    if not archive.exists():
        url = f'https://github.com/{REPO}/releases/download/cua-driver-rs-v{version}/{archive.name}'
        tmp = archive.with_suffix('.part')
        with urllib.request.urlopen(url, timeout=120) as src, tmp.open('wb') as dst:
            shutil.copyfileobj(src, dst)
        tmp.replace(archive)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != lock[suffix]:
        archive.unlink()
        raise ValueError('Cua Driver SHA-256 mismatch')
    windows = platform == 'windows'
    with (zipfile.ZipFile(archive) if windows else tarfile.open(archive)) as bundle:
        for name in names:
            if not windows and not bundle.getmember(name).isfile():
                raise ValueError(name)
            src = bundle.open(name) if windows else bundle.extractfile(name)
            path = CACHE / name
            with src, path.open('wb') as dst:
                shutil.copyfileobj(src, dst)
            path.chmod(0o755)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument('--pin', metavar='X.Y.Z')
    group.add_argument('--stage', choices=ASSETS)
    args = parser.parse_args()
    if args.pin:
        pin(args.pin)
    else:
        stage(args.stage)

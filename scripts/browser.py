"""Stage only the pinned Node runtime, licenses and production browser driver."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import urllib.request
import zipfile

root = Path(__file__).resolve().parents[1]
pin = json.loads((root / 'scripts/browser.json').read_text())
cache = root / 'target/browser'
cache.mkdir(parents=True, exist_ok=True)


def node(suffix):
    name = f"node-v{pin['version']}-{suffix}"
    archive = cache / name
    if not archive.exists():
        urllib.request.urlretrieve(f"https://nodejs.org/dist/v{pin['version']}/{name}", archive)
    if hashlib.sha256(archive.read_bytes()).hexdigest() != pin[suffix]:
        archive.unlink()
        raise ValueError('Node SHA-256 mismatch')
    if suffix.endswith('.zip'):
        with zipfile.ZipFile(archive) as z:
            for file in ('node.exe', 'LICENSE'):
                (cache / file).write_bytes(z.read(name[:-4] + '/' + file))
    else:
        with tarfile.open(archive) as t:
            for file, dest in [('bin/node', suffix.split('.')[0]), ('LICENSE', 'LICENSE')]:
                (cache / dest).write_bytes(t.extractfile(name[:-7] + '/' + file).read())


if __name__ == '__main__':
    if sys.argv[1] == 'macos':
        for arch in ('arm64', 'x64'):
            node(f'darwin-{arch}.tar.gz')
        subprocess.run(['lipo', '-create', 'darwin-arm64', 'darwin-x64', '-output', 'node'], cwd=cache, check=True)
        (cache / 'node').chmod(0o755)
    else:
        node('win-x64.zip')
    dest = cache / 'driver'
    if dest.exists():
        shutil.rmtree(dest)
    shutil.copytree(root / 'browser-driver/src', dest / 'src')
    for file in ('package.json', 'package-lock.json'):
        shutil.copy(root / 'browser-driver' / file, dest)
    shutil.copy(cache / 'LICENSE', dest / 'NODE-LICENSE')
    subprocess.run([shutil.which('npm'), 'ci', '--ignore-scripts', '--omit=dev', '--no-audit'], cwd=dest, check=True)

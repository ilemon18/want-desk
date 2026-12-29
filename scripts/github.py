"""Manage WantDesk CI and prepare local update files."""
import argparse
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import release

REPO = 'ilemon18/want-desk'


def bundle(repo):
    release.check()
    version = release.current()
    tag = 'v' + version
    root = release.ROOT / 'release'
    output = root / tag
    if output.exists():
        raise FileExistsError(f'{output} already exists. Move it before rebuilding.')
    root.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root) as temp:
        stage = Path(temp)
        for source, suffix in [('WantDesk-macOS.dmg', 'macos'), ('WantDesk-Setup.exe', 'win')]:
            package = root / source
            shutil.copyfile(package, stage / f'wantdesk-{suffix}-{version}{package.suffix}')
        release.manifest(tag, repo, stage)
        stage.rename(output)
    return output


def command(action):
    if action == 'status':
        return ['gh', 'run', 'list', '--repo', REPO, '--limit', '10']
    if action == 'ci':
        return ['gh', 'workflow', 'run', 'ci.yml', '--repo', REPO, '--ref', 'main']
    raise ValueError('Unknown command')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest='action', required=True)
    actions.add_parser('status', help='List recent runs')
    actions.add_parser('ci', help='Build and test main')
    manifest = actions.add_parser('manifest', help='Bundle both installers and latest.json locally')
    manifest.add_argument('--repo', default=REPO, help='Repository bound into both installers')
    options = parser.parse_args()
    try:
        if options.action == 'manifest':
            print(bundle(options.repo))
            sys.exit(0)
        args = command(options.action)
        sys.exit(subprocess.run(args).returncode)
    except (OSError, ValueError) as error:
        sys.exit(str(error))

"""Prepare a reviewable release commit and generate GitHub release assets."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
VERSION = r'(?:0|[1-9][0-9]{0,4})(?:\.(?:0|[1-9][0-9]{0,4})){2}'


def require(ok, message):
    if not ok:
        raise ValueError(message)


def read(path):
    return (ROOT / path).read_text(encoding='utf-8')


def write(path, content):
    path = ROOT / path
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding='utf-8', newline='\n')


def version(v):
    require(re.fullmatch(VERSION, v), f'invalid stable version: {v}')
    require(v not in ('0.1.0', '0.1.1', '0.1.2'), 'reserved legacy tag')
    parts = tuple(map(int, v.split('.')))
    require(max(parts) <= 65535, 'version component too large')
    return parts


def current():
    return tomllib.loads(read('Cargo.toml'))['package']['version']


def check(tag=None):
    v = current()
    version(v)
    packages = tomllib.loads(read('Cargo.lock'))['package']
    require([p['version'] for p in packages if p['name'] == 'wantdesk'] == [v], 'Cargo.lock mismatch')
    if tag is not None:
        require(tag == 'v' + v, 'prepare a matching release before tagging')


def prepare(v):
    check()
    require(version(v) > version(current()), 'version must increase')
    for path, prefix in [('Cargo.toml', r'\[package\]\s+'), ('Cargo.lock', r'\[\[package\]\]\s+')]:
        pattern = rf'({prefix}name\s*=\s*"wantdesk"\s+version\s*=\s*")[^"]+"'
        content, count = re.subn(pattern, lambda m: m[1] + v + '"', read(path))
        require(count == 1, f'unexpected layout: {path}')
        if path == 'Cargo.toml':
            cargo = content
        else:
            lock = content
    write('Cargo.toml', cargo)
    write('Cargo.lock', lock)
    check('v' + v)


def from_tag(tag):
    require(tag.startswith('v'), 'expected vX.Y.Z')
    value = tag[1:]
    version(value)
    if value != current():
        prepare(value)
    check(tag)


def manifest(tag, repo, directory='release'):
    check(tag)
    require(re.fullmatch(r'[A-Za-z0-9-]+/[A-Za-z0-9_.-]+', repo), 'bad repository')
    v = current()
    assets = {}
    for platform, ext in [('macos', 'dmg'), ('win', 'exe')]:
        name = f'wantdesk-{platform}-{v}.{ext}'
        file = ROOT / directory / name
        size = file.stat().st_size
        require(0 < size <= 512 * 1024**2, 'bad asset size')
        with file.open('rb') as stream:
            digest = hashlib.file_digest(stream, 'sha256').hexdigest()
        assets['macos_dmg' if ext == 'dmg' else platform] = dict(size=size, sha256=digest,
            url=f'https://github.com/{repo}/releases/download/{tag}/{name}')
    data = dict(product="WantDesk", version=v, platforms=assets)
    write(Path(directory) / 'latest.json', json.dumps(data, ensure_ascii=False, indent=2) + '\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('action', choices=['from-tag', 'prepare', 'check', 'manifest', 'version'])
    parser.add_argument('value', nargs='?')
    parser.add_argument('--repo')
    args = parser.parse_args()
    try:
        if args.action == 'from-tag':
            from_tag(args.value or '')
        elif args.action == 'prepare':
            prepare(args.value or '')
        elif args.action == 'manifest':
            manifest(args.value or '', args.repo or '')
        elif args.action == 'version':
            print(current())
        else:
            check(args.value)
    except (ValueError, OSError) as e:
        sys.exit(str(e))

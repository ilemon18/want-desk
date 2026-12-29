import json
import plistlib
import tomllib
from pathlib import Path
import shutil
import tempfile
import unittest
import release
import cua
from unittest.mock import patch


class DriverRelease(unittest.TestCase):
    def test_pin_and_reject_corrupt_driver(self):
        ver = '1.2.3'
        assets = [{'name': f'cua-driver-rs-{ver}-{suffix}', 'digest': 'sha256:' + 'a'*64}
                  for suffix, _ in cua.ASSETS.values()]
        (release.ROOT / 'target').mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=release.ROOT / 'target') as directory:
            root = Path(directory)
            data = root / 'release.json'
            data.write_text(json.dumps(dict(assets=assets, prerelease=False, draft=False)))
            with patch.object(cua, 'PIN', root / 'pin.json'), patch.object(cua, 'CACHE', root):
                with patch.object(cua.urllib.request, 'urlopen', return_value=data.open('rb')):
                    cua.pin(ver)
                self.assertEqual(json.loads(cua.PIN.read_text())['version'], ver)
                for os_name, (suffix, files) in cua.ASSETS.items():
                    (root / f'cua-driver-rs-{ver}-{suffix}').write_bytes(b'corrupt')
                    with self.assertRaisesRegex(ValueError, 'SHA-256'):
                        cua.stage(os_name)
                    self.assertFalse((root / files[0]).exists())


class DesktopIdentity(unittest.TestCase):
    def test_app_names_and_upgrade_identity(self):
        config = json.loads(release.read('tauri.conf.json'))
        mac = plistlib.loads(release.read('scripts/Info.plist').encode())
        windows = release.read('scripts/WantDesk.iss').splitlines()
        cargo = tomllib.loads(release.read('Cargo.toml'))['package']
        self.assertEqual(config['productName'], 'WantDesk')
        self.assertEqual(config['app']['windows'][0]['title'], config['productName'])
        self.assertEqual(cargo['name'], 'wantdesk')
        self.assertEqual(cargo['default-run'], 'wantdesk')
        for binary in ('wantdesk-cli', 'wantdesk-mcp'):
            self.assertTrue((release.ROOT / 'src/bin' / (binary + '.rs')).is_file())
            self.assertTrue(any(binary + '.exe' in line for line in windows))
        self.assertEqual(mac['CFBundleDisplayName'], config['productName'])
        self.assertEqual(mac['CFBundleExecutable'], cargo['default-run'])
        self.assertTrue((release.ROOT / 'icons' / mac['CFBundleIconFile']).is_file())
        self.assertIn('AppName=' + config['productName'], windows)
        self.assertEqual(config['identifier'], 'io.netpilot.desktop')
        self.assertEqual(mac['CFBundleIdentifier'], config['identifier'])
        self.assertIn('AppId=' + config['identifier'], windows)
        self.assertIn('_netpilot._udp', mac['NSBonjourServices'])


class Contract(unittest.TestCase):
    def setUp(self):
        original = release.ROOT
        (original / 'target').mkdir(exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=original / 'target')
        self.addCleanup(temp.cleanup)
        self.addCleanup(setattr, release, 'ROOT', original)
        release.ROOT = Path(temp.name)
        for name in ('Cargo.toml', 'Cargo.lock'):
            shutil.copy(original / name, release.ROOT)

    def test_tag_drives_build_version(self):
        release.from_tag('v' + release.current())
        release.from_tag('v65000.10.1')
        release.check('v65000.10.1')
        for tag in ('65000.10.2', 'vv65000.10.2', 'v65000.10.2-beta', 'v65000.10.0',
                    'v0.1.0', 'v0.1.1', 'v0.1.2', 'v65536.0.0'):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                release.from_tag(tag)
        release.check('v65000.10.1')

    def test_packages_and_update_manifest_only(self):
        release.prepare('65000.10.1')
        tag = 'v65000.10.1'
        with self.assertRaises(ValueError):
            release.prepare('65000.10.1')
        with self.assertRaises(ValueError):
            release.check('v1.2.3')
        with self.assertRaises(FileNotFoundError):
            release.manifest(tag, 'o/r')
        for filename in ('macos-65000.10.1.dmg', 'win-65000.10.1.exe'):
            release.write('release/wantdesk-' + filename, 'abc')
        release.manifest(tag, 'o/r')
        m = json.loads(release.read('release/latest.json'))
        self.assertEqual(set(m), {'product', 'version', 'platforms'})
        self.assertEqual(m['product'], 'WantDesk')
        self.assertEqual(m['version'], '65000.10.1')
        self.assertEqual({p.name for p in (release.ROOT / 'release').iterdir()},
                         {'wantdesk-win-65000.10.1.exe', 'wantdesk-macos-65000.10.1.dmg', 'latest.json'})
        self.assertEqual(set(m['platforms']), {'macos_dmg', 'win'})
        self.assertEqual(m['platforms']['win']['sha256'], 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad')
        self.assertEqual(m['platforms']['macos_dmg']['url'], 'https://github.com/o/r/releases/download/v65000.10.1/wantdesk-macos-65000.10.1.dmg')

    def test_version_preparation_is_reproducible(self):
        files = ['Cargo.toml', 'Cargo.lock']
        original = {path: release.read(path) for path in files}
        version = '65000.10.1'
        release.prepare(version)
        expected = {path: release.read(path) for path in files}
        for path, data in original.items():
            release.write(path, data)
        release.prepare(version)
        release.check('v' + version)
        self.assertEqual(expected, {path: release.read(path) for path in files})
        self.assertEqual({p.name for p in release.ROOT.iterdir()}, set(files))

    def test_empty_and_invalid(self):
        for value in ('', release.current(), '0.0.0', 'v1.0.0', '01.2.3', '1.2.3-beta', '../../x', '1.2.99999'):
            with self.assertRaises(ValueError):
                release.prepare(value)


if __name__ == '__main__':
    unittest.main()

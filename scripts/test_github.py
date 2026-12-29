import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import github


class GitHubWorkflows(unittest.TestCase):
    def test_ci_triggers(self):
        workflow = Path(__file__).resolve().parents[1] / '.github/workflows/ci.yml'
        lines = workflow.read_text().splitlines()
        events = lines[lines.index('on:') + 1:lines.index('permissions:')]
        triggers = {line.strip() for line in events if line.startswith('  ') and line[2:3].isalpha()}
        self.assertEqual(triggers, {'pull_request:', 'workflow_dispatch:', 'workflow_call:'})
        self.assertEqual(events[events.index('  pull_request:') + 1].strip(), 'types: [opened, reopened]')

    def test_dispatch_targets(self):
        repo = ['--repo', 'ilemon18/want-desk']
        self.assertEqual(github.command('status'), ['gh', 'run', 'list', *repo, '--limit', '10'])
        run = ['gh', 'workflow', 'run']
        self.assertEqual(github.command('ci'), [*run, 'ci.yml', *repo, '--ref', 'main'])

    def test_manifest_cli(self):
        project = Path(__file__).resolve().parents[1]
        (project / 'target').mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=project / 'target') as tmp:
            root = Path(tmp)
            (root / 'scripts').mkdir()
            for name in ('scripts/github.py', 'scripts/release.py', 'Cargo.toml', 'Cargo.lock'):
                shutil.copyfile(project / name, root / name)
            subprocess.run([sys.executable, 'scripts/release.py', 'from-tag', 'v65000.10.1'],
                           cwd=root, check=True)
            packages = root / 'release'
            packages.mkdir()
            (packages / 'WantDesk-macOS.dmg').write_bytes(b'mac')
            cmd = [sys.executable, 'scripts/github.py', 'manifest']
            missing = subprocess.run(cmd, cwd=root, capture_output=True)
            self.assertNotEqual(missing.returncode, 0)
            self.assertIn(b'WantDesk-Setup.exe', missing.stderr)
            self.assertFalse(list(packages.rglob('latest.json')))
            (packages / 'WantDesk-Setup.exe').write_bytes(b'windows')
            output = Path(subprocess.check_output(cmd, cwd=root, text=True).strip())
            data = json.loads((output / 'latest.json').read_text())
            self.assertEqual(data['product'], 'WantDesk')
            version = data['version']
            self.assertEqual(version, '65000.10.1')
            self.assertEqual(output, packages / f'v{version}')
            for platform, name, content in [
                ('win', f'wantdesk-win-{version}.exe', b'windows'),
                ('macos_dmg', f'wantdesk-macos-{version}.dmg', b'mac'),
            ]:
                self.assertEqual((output / name).read_bytes(), content)
                self.assertEqual(data['platforms'][platform], {
                    'size': len(content), 'sha256': hashlib.sha256(content).hexdigest(),
                    'url': f'https://github.com/ilemon18/want-desk/releases/download/v{version}/{name}',
                })
            self.assertNotEqual(subprocess.run(cmd, cwd=root, capture_output=True).returncode, 0)

    def test_unknown_command(self):
        with self.assertRaises(ValueError):
            github.command('unknown')


if __name__ == '__main__':
    unittest.main()

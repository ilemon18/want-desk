# CI, packaging and client updates

## Initial setup

Use Python 3.11+ and stable Rust. The official repository is [ilemon18/want-desk](https://github.com/ilemon18/want-desk). Use `main` as the default branch and enable Actions. Review repository visibility, rights and licenses before publishing source. Private repositories support builds and archives, but anonymous clients cannot download private releases. Never embed access tokens in clients.

For an existing checkout, verify that both origin URLs are `git@github.com:ilemon18/want-desk.git` with `git remote -v`. If origin is missing, add it with `git remote add origin git@github.com:ilemon18/want-desk.git`. For the first authorized push use `git push --no-follow-tags -u origin main`. Do not transfer legacy tags to WantDesk.

## GitHub CLI and CI

[CI](../.github/workflows/ci.yml) runs when a pull request opens or reopens, on manual dispatch and during releases. Branch pushes and additional commits to open pull requests do not trigger CI. It checks documentation and CLI commands, runs tests and builds macOS and Windows packages. Download the `WantDesk-macOS` and `WantDesk-Windows` artifacts from the workflow run. These jobs have read-only repository access.

With an authenticated GitHub CLI, use `python3 scripts/github.py status` to list recent runs or `python3 scripts/github.py ci` to run CI on remote `main`. Both commands target `ilemon18/want-desk`.

## Update files

After both builds pass, CI bundles the installers and `latest.json` in the `WantDesk-updates` artifact. For a local bundle, place `WantDesk-macOS.dmg` and `WantDesk-Setup.exe` from the same commit as the checkout in `release/`. Run `python3 scripts/github.py manifest` without GitHub credentials. Use `--repo OWNER/NAME` only if both builds are bound to that repository. The command uses the checkout version and refuses to overwrite an existing `release/vX.Y.Z/` directory.

## Publish from a tag

Only on an explicit release request, select the reviewed commit on main and push one new stable tag to the official repository. For example, for the first WantDesk version:

```sh
git tag -a v0.0.1 -m "WantDesk v0.0.1"
git push origin refs/tags/v0.0.1
```

The [release workflow](../.github/workflows/release.yml) runs [CI](../.github/workflows/ci.yml) on the tagged commit. Each checkout runs `python scripts/release.py from-tag "$TAG"` before building or bundling. The tag must be `vX.Y.Z` at or above the source version. CI changes Cargo.toml and Cargo.lock only on the runner. No version commit or tag is pushed back. For a separate local version bump use `python3 scripts/release.py prepare X.Y.Z`.

Only the final job gets write access. It creates a GitHub Release for the existing tag with an empty body and three individual attachments, `latest.json`, `wantdesk-macos-X.Y.Z.dmg` and `wantdesk-win-X.Y.Z.exe`. It checks for newer stable releases before selecting Latest. Protect version tags and workflow changes. Push versions in order and wait for each publication to finish.

On failure, check for existing drafts and releases before rerunning the same workflow. Do not move published tags or replace existing assets. Use a new version for fixes. Verify public downloads and [client updates](verification.md) after publication. Keep internal notes and generated files out of commits.

## Rename compatibility

WantDesk retains the application ID, credentials, local data directory, LAN service and protocol identifiers. WantDesk starts at 0.0.1. Install manually when switching from Desk-On-LAN or NetPilot. Keep legacy version numbers 0.1.0 through 0.1.2 reserved. Mark WantDesk releases as latest and accept only manifests with `product` set to `WantDesk` so earlier products cannot appear as upgrades.

## Update contract

Actions binds the current GitHub repository into the application. For local packaging set `WANTDESK_REPOSITORY=ilemon18/want-desk` before building, using only a repository you control. The old `NETPILOT_REPOSITORY` variable remains a fallback. Unbound builds disable online updates and require manual installation of a bound build.

Settings allow manual checks and optional automatic checks and downloads. Automation defaults off. Debug builds support manual checks only. Check immediately on enablement, at startup and every six hours while running. Retry failures after 15 minutes. The desktop scheduler works in the tray and pauses while a download awaits installation.

Use system curl over HTTPS for GitHub Releases `latest/download/latest.json`. Accept only fixed URLs matching the bound repository, version and platform. Cap downloads at 512 MiB. Verify length and SHA-256 before caching and again before installation. The manifest and packages trust the same repository. Digests cannot protect against repository compromise.

Resolve active sessions and pending approvals before installation. macOS ships DMG only. Use `platforms.macos_dmg`. Windows uses `platforms.win`. CI copies the app from the DMG, verifies signing and compares the main executable.

On macOS mount the DMG read-only, copy `WantDesk.app`, unmount and check signature integrity, identifier and version. Stage under the same writable parent. Replace and reopen after exit. Attempt restoration on failure. The previous app remains in the hidden sibling `.wantdesk-<pid>/previous.app` for manual restoration. Windows exits and starts a cancellable interactive wizard. Recheck after download, verification or staging failures. Reuse cache only after size and digest checks. Exclude device grants and local configuration from packages.

Default macOS builds use ad hoc signing and Windows builds are unsigned. CI lacks Developer ID notarization and Authenticode certificates. Before public distribution configure production signing, review dependency licenses and test upgrades and recovery on both platforms.

## Desktop builds

Windows and macOS share the root Cargo project and React frontend. Use Node 24 and stable Rust from the repository root. Rebuild after frontend edits to refresh embedded assets.

```sh
npm ci --prefix frontend
npm run build --prefix frontend
cargo run --locked --bin wantdesk
```

Both packaging scripts build the frontend and write to `release/`. Windows requires WebView2 at runtime.

- Universal macOS requires Xcode, macOS 13 SDK or later and both Rust targets. Run `rustup target add aarch64-apple-darwin x86_64-apple-darwin` then `bash scripts/build-macos.sh`.
- Windows x64 requires Visual Studio C++ tools, Windows SDK and Inno Setup 6. Run `./scripts/build-windows.ps1` in PowerShell.
- After changing the [logo](../icons/logo.svg), run `bash scripts/build-icons.sh` on macOS to update tray and installer icons.

## Bundled Cua Driver

[Version and SHA-256 pins](../scripts/cua.json) track [official Cua releases](https://github.com/trycua/cua/releases). The [staging script](../scripts/cua.py) verifies and extracts only required executables into `target/cua`. Sign the universal macOS driver before the app. Install the UIA helper on Windows x64. Include the [MIT license](../scripts/CUA-LICENSE.txt) on both platforms. Upgrade and roll back the driver with the app without invoking a system installer at runtime.

Run `python3 scripts/cua.py --pin X.Y.Z` to upgrade. Check both upstream digests, licensing and API changes. Stage with `python3 scripts/cua.py --stage macos` or `python scripts/cua.py --stage windows`. Run `cargo test --locked embedded_contract -- --ignored` to check actual version, tool list and window queries. Rebuild after changing pins.

## Browser runtime

The [staging script](../scripts/browser.py) verifies official Node.js archives against [pinned versions and digests](../scripts/browser.json). Run `python3 scripts/browser.py macos` or `python scripts/browser.py windows` on Windows x64. Stage Node, licenses, driver sources and [locked dependencies](../browser-driver/package-lock.json) in `target/browser`. Users install Chrome or Edge separately.

For upgrades verify SHA-256 and licenses for all three archives. Update the lockfile with Playwright Core. Check both Node architectures, signing and `Resources/driver` on macOS and `node.exe` and `driver` in the Windows app directory. Test installation, upgrade and rollback without global Node.

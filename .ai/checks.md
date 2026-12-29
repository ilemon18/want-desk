# Maintenance checks

| Change | Checks |
|---|---|
| Routes, links and project skills | Run `python3 scripts/docs.py sync` after route changes, then `python3 scripts/docs.py check` |
| Release versions and update manifests | `python3 scripts/release.py check` and `python3 scripts/test_release.py` |
| Desktop frontend, before building Rust | `npm ci --prefix frontend`, `npm test --prefix frontend`, `npm run build --prefix frontend` |
| Desktop, MCP and updater | `cargo fmt --check` and `cargo test --locked` |
| Browser driver | `npm ci --prefix browser-driver --ignore-scripts` and `npm test --prefix browser-driver` |
| Both desktop packages | [CI](../.github/workflows/ci.yml) and [acceptance matrix](../docs/verification.md) |
| Release | [Release prerequisites](../docs/release.md) |

Use real machines for cross-device interaction, OS permissions and installation. Report cross-checks, native runs and live releases separately.

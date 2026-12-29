# WantDesk maintenance

Read [context](.ai/context.md) first. Run `python3 scripts/docs.py route src/update.rs` with the affected paths or task keywords. Load only the relevant contracts. Use the [check matrix](.ai/checks.md).

- Write all documentation in English except `README.md`. For each user-visible change, add one short entry to the local file `changes/unreleased.md` (create it if missing) describing the capability and any required action.
- Update the owning document and tests when behavior, permissions or recovery change. Maintain each rule once. Update routes in `scripts/docs.py` when paths or responsibilities change. Generate the index and prepare version bumps with their scripts. Keep unreleased notes internal.
- Keep packages in `release/`. Exclude build outputs, update manifests, credentials and local state from commits.
- Push tags only on explicit release requests. Follow the [release procedure](docs/release.md) and preserve existing releases and tags.

## Project skills

Adapted from Tide under the [MIT license](TIDE-LICENSE.txt). Keep instructions in `.ai/skills/<name>/SKILL.md`. Mirror the name and description in the Codex and Claude entry points. Link each `.agents/skills` entry to its Claude counterpart.

- Use [compact-ai-docs](.ai/skills/compact-ai-docs/SKILL.md) and [compact-ai-test](.ai/skills/compact-ai-test/SKILL.md) only on explicit cleanup requests.
- Follow [git-commit-message](.ai/skills/git-commit-message/SKILL.md) for commit requests. Keep message previews read-only.

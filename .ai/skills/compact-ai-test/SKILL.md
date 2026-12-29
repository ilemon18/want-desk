---
name: compact-ai-test
description: Prune redundant tests only on explicit request. Preserve safety, data integrity, concurrency, recovery, migrations and critical workflows.
---
# Compact AI tests

Act only on an explicit test cleanup request. Reduce maintenance costs without a deletion quota or coverage target. Limit edits to tests and directly affected docs unless the request also covers production code, frameworks, scripts, CI or dependencies.

## Survey

1. Read `AGENTS.md` and `.ai/context.md`. Run `python3 scripts/docs.py route test` and route identified paths. Load only the owning contracts.
2. Inspect `git status --short`. Separate staged, unstaged and untracked work. Preserve concurrent changes. Exclude already edited tests unless explicitly included. Never stash, reset, check out or overwrite user work.
3. Count files, declarations, lines and largest suites by owner. Include `frontend/tests`, `browser-driver/tests`, `scripts/test*`, `tests` and inline Rust tests in `src`. Exclude generated outputs.
4. Classify each candidate for file removal, case removal, assertion trimming, consolidation or retention. Identify the behavior and remaining coverage first.

## Preserve

- Path containment, symlinks, reparse points, destructive actions, no-overwrite guarantees, integrity checks, temporary files and cleanup.
- Pairing, identity, grants, approval, revocation, emergency stop, input release, protocol compatibility and sensitive data filtering.
- Update origins, sizes, digests, installation, rollback, corrupt settings, unknown fields, schema migrations and import boundaries.
- Stale responses, close and reopen races, cancellation, cleanup of timers and listeners, deduplication, queue order and idempotence.
- Agent protocol parsing, streaming order, question and approval gates, context budgets, failure recovery and retries.
- IME, keyboard and focus recovery, disabled actions, confirmations, errors and critical integration paths.
- Packaging, licenses, generated assets, release and documentation safeguards. Retain Rust filesystem, update, authentication and protocol tests by default.

## Trim

- Remove incidental styling, pixel values, animation frames, DOM nesting, exact child positions, render counts, prop forwarding, static label lists and obsolete UI absence checks. Keep accessibility, contrast, unknown IDs and structural integrity.
- In mixed tests remove only cosmetic assertions. Keep actions and outcomes. Replace copies of old algorithms with independent public behavior checks. Retain legacy data migration.
- Drop incidental call order while keeping atomicity and race checks. Deduplicate field round trips at the owning boundary and keep one critical integration path where lower layers cover the logic.
- Remove a whole file only when it protects no distinct contract or cleanup path. Never hide cases with skips, todo markers, exclusive tests, filters or permanent allowlists.

## Edit and report

1. Remove redundant files first, then visual and DOM assertions. Consolidate helpers and cases by owner before tackling inline Rust tests. Verify merged content before removing the source.
2. Clean unused imports, mocks and helpers after each batch. Preserve shared fixtures, environment directives, top-level await order and factory return values. Check adjacent suite boundaries, braces and final newlines.
3. Update explicit references to removed files. Leave matching wildcards alone. Follow AGENTS.md for generated routes. Update the check matrix only when guards or commands change.
4. Review `git diff --check`, changed paths and scoped diffs. Search for stale references, unused helpers and hidden tests. Use static inspection unless separately asked to run tests or builds. For requested verification follow [.ai/checks.md](../../checks.md).
5. Report removals and merges, preserved risks, file, declaration and line deltas, documentation edits and checks run or omitted.

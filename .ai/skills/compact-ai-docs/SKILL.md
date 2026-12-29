---
name: compact-ai-docs
description: Trim AI documentation only on explicit request. Preserve routes, skills, safety, persistence, recovery and compatibility.
---

# Compact AI docs

Use only when explicitly invoked. Limit cleanup to agent docs and routed engineering contracts. Leave code, skills and user guides intact.

## Keep

- Keep any frontmatter `summary`, `scope` and `keywords` unless inaccurate.
- Keep routes/links, code owners, authorization/path containment, permissions, atomic writes, IPC/DTOs, cleanup, concurrency, migrations, errors, recovery and active staged work.
- Preserve `.ai/skills/**`, wrapper ownership and `AGENTS.md`.

## Remove

- Remove test inventories, duplicate ownership, generic change-map/gate footers, implementation narration and visual pixels, durations, shadows or animation detail.
- Merge each contract into its owner and link once. Cite code/config for limits; keep unique safety rules even over a size target.

## Workflow

1. Inspect `git status --short`; preserve unrelated/staged work. Route unclear ownership with `python3 scripts/docs.py route AGENTS.md`.
2. Never hand-edit `.ai/context.md` generated routes; run `python3 scripts/docs.py sync` after route changes.
3. Measure `.ai` Markdown, resident context and edited docs; targets: `.ai` ≤80KB, doc ≤6KB, bundle ≤30KB, context ≤2.5KB, resident ≤4.5KB. Report excess; keep unique rules.
4. Do not run gates, tests or builds unless separately requested. Report files, sizes and preserved contracts.

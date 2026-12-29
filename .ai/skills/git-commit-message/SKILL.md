---
name: git-commit-message
description: Draft an English commit message from local changes. Commit only the subject when asked to commit. Show the body for reference and never push.
---

# Subject-only commit

Use the scripts below. For a draft alone, collect and compose without staging or committing. For an explicit commit request, make one commit and show the body only in the reply.

Never push, tag, amend, force, rebase, reset, stash, check out, commit empty or bypass hooks. Stop on failure and report the actual output. Never rewrite the message to evade a guard.

## Collect

Run `bash .ai/skills/git-commit-message/scripts/collect.sh`. This read-only snapshot includes root, branch, operations, status, stats, history, capped diffs and untracked paths. Inspect truncated changes and relevant untracked files before composing.

- Stop on `NOT_A_GIT_REPO`, a clean tree or an operation other than `(none)` under `IN PROGRESS`.
- For an explicit commit restricted to named paths, check for unrelated staged changes before staging. Preserve unrelated work. The script commits the entire index, so stop and report a scope conflict if necessary. Otherwise run `git add -A -- <paths>` and collect again. Stop if the requested paths have no staged changes.
- With `STAGED: yes`, describe only the index. With `STAGED: none`, describe the entire change set including untracked files. The commit script stages everything in that case. Check repository exclusions before proceeding.

## Compose

1. Write in English regardless of previous language. Follow the prevailing subject format, including bare subjects or ticket prefixes.
2. Use the imperative, at most 72 characters and no trailing period. For Conventional Commits choose `feat|fix|refactor|perf|test|docs|chore|build|ci|style|revert` and scope to the main directory or package when clear.
3. Leave a blank line then add `- ` bullets explaining what changed and why. Avoid file inventories and invented motives. Add `Refs:` or `BREAKING CHANGE:` only when appropriate. Put anything history must retain in the subject.
4. Summarize unrelated modules together and mention when splitting would be cleaner. Never split automatically.

## Commit and reply

For a draft, return the full message in one text block and stop. For a commit, pass the quoted subject as one argument to `bash .ai/skills/git-commit-message/scripts/commit.sh "<subject>"`. The script rejects multiline subjects, in-progress operations and empty commits. It commits with one `-m` and prints the hash, subject and remaining status.

Return the full draft in one text block followed by the hash and subject. Say that only the subject was committed. Report `NOTHING_TO_COMMIT` directly. On `COMMIT_FAILED`, keep the index staged, show the hook or Git output and report the staged state.

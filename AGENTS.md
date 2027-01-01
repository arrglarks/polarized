# AGENTS.md

## Agent skills

### Issue tracker

Issues are tracked in GitHub Issues via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Uses the five default triage labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: one root `GLOSSARY.md` plus `docs/adr/`. See `docs/agents/domain.md`.

## Tests

Run builds, lints and tests only when the change touches something other than docs (`*.md`, `docs/`). CI skips them for docs-only changes too.

Read `docs/agents/testing.md` before writing or changing a test that waits (async Rust, end-to-end), and when CI fails on a test your change doesn't touch.

## Worktrees

Each agent works in its own git worktree on its own branch; the main checkout stays on `main`. Start one with `claude -w <name>`, the EnterWorktree tool, or the Agent tool's `isolation: "worktree"`. They live in `.claude/worktrees/`.

A new worktree gets the local settings (sccache) through `.worktreeinclude` and symlinks to the main checkout's `node_modules` through `.claude/settings.json`. Gotchas:

- Run `npm --prefix crates/app/ui run build` before building `polarized-app`: Tauri compiles `ui/dist` in, and a fresh worktree has none.
- Build into the worktree's own `target/`. If `CARGO_TARGET_DIR` is set, prefix cargo with `CARGO_TARGET_DIR=$PWD/target`. Parallel builds into one target dir overwrite each other.
- On a Mac, run the e2e tests with `scripts/e2e-linux.sh` (OrbStack). It works from any worktree and keeps one Linux build volume per checkout, never touching the worktree's `target/` or the symlinked `node_modules`. `scripts/e2e-linux.sh --clean` deletes the checkout's volume and those of removed worktrees.
- A branch that changes UI or e2e dependencies replaces that `node_modules` symlink with its own `npm ci`, so the main checkout's stays as it is.

### Overlapping branches

Before repeating tests 20 times or opening a PR, compare the files your branch changes with those of the other worktrees (`git worktree list`), uncommitted changes included. Two branches overlap when both change the same component, module or test file. Shared helpers and docs alone, such as `e2e/lib/ui.js` or an ADR, don't count.

Combine overlapping branches: merge them into one `integration/<name>` branch, run the 20 repeats and the full end-to-end suite there once, and open one PR. Ask the user first if another session is working on the other branch. Branches that don't overlap each get their own PR.

### Merging

Merging a PR includes its cleanup: the merge is done when the PR's worktree, local branch and remote branch are all gone.

1. As soon as the PR is open, run `gh pr merge <n> --auto --merge`: GitHub merges it once the required checks pass, or right away if they already have. Leave out `--delete-branch`: it can't delete a branch that a worktree has checked out. GitHub deletes the remote branch itself.
2. Once `gh pr view <n> --json state` says `MERGED`, leave the worktree with ExitWorktree's `keep`. Its `remove` refuses while the local `main` lacks the merge.
3. From the main checkout: `git pull --ff-only --prune`, `git worktree remove .claude/worktrees/<name>`, `git branch -d <branch>`.

If git refuses to remove the worktree or the branch, it holds work that isn't in `main`: keep it and ask the user.

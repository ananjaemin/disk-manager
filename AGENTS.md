# disk-manager

macOS only. TypeScript run directly by Node, with no runtime dependencies and no build step.

- Run `pnpm check` before you finish. Tests use real git worktrees and processes in a temp folder.
- A check that cannot run must never look like a check that passed. Use `must` for commands whose
  answer decides a delete, and `run` only when failure adds a doubt.
- Every delete goes through `clean` in `src/clean.ts`, which looks at the item again first.
- Blockers stop a delete. Doubts are shown to a person. Add a new rule to a collector as one of them.
- This repository is meant to be public. Keep names of people, companies, hosts and private projects
  out of code, tests and docs. They belong in the user's config.

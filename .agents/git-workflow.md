# Git Workflow

- `main` is always green and deployable.
- After initial repo bootstrap, never push directly to `main`. Create a feature or fix branch (`feat/...`, `fix/...`, `docs/...`) and open a PR.
- Use conventional commit messages (`feat(api): add Quick Connect polling`, `fix(ui): clamp mobile safe area insets`).
- Run `cargo run -p xtask -- check` before committing or opening a PR.

# Commits

## Commit Message Format

Follow conventional commits style (all lowercase).
- `feat(scope): description` - New feature
- `fix(scope): description` - Bug fix
- `refactor(scope): description` - Code refactoring
- `docs(scope): description` - Documentation changes
- Other types: `perf`, `style`, `test`, `build`, `ci`, `chore`, `revert`
- Add `!` after the type or scope for a breaking change, for example `feat(project)!: description`
- Keep the subject line to 120 characters or fewer
- Example: `feat(ui): customizable sidebar` or `fix(capture): reduce image capture time`

## Commit Content

Commit messages should describe at a high level what the change accomplishes. Never reference what files are changed. This is tracked by git and is useless information. Avoid using words like add, changed, or other obviously useless filler words. If the commit is particularly complicated it's fine to add detail to the commit message rather than just filling a title but this should be rare.

Never put a coauthor by an AI assistant like claude or codex. All AI activity is the responsibility of the human and I expect you to take complete ownership of all AI driven development.

## Checking

Run `cargo xtask hooks` once in a clone to turn on the `commit-msg` hook, which rejects a commit message that does not follow these rules or credits an AI assistant as a co-author (B11). Code in backticks may use upper case.

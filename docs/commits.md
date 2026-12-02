# Commits

## Commit Message Format

Follow conventional commits style (all lowercase).
- `feat(scope): description` - New feature
- `fix(scope): description` - Bug fix
- `refactor(scope): description` - Code refactoring
- `docs(scope): description` - Documentation changes
- Other types: `perf`, `style`, `test`, `build`, `ci`, `chore`, `revert`
- Add `!` after the type or scope for a breaking change, for example `feat(project)!: description`
- Keep the subject line to 72 characters or fewer
- The subject reads as a short line in a changelog: one change, with at most one comma. Leave the details for the body
- Example: `feat(ui): customizable sidebar` or `fix(capture): reduce image capture time`

## Commit Content

Commit messages should describe at a high level what the change accomplishes. Never reference what files are changed. This is tracked by git and is useless information. Avoid using words like add, changed, or other obviously useless filler words. If the commit is particularly complicated it's fine to add detail to the commit message rather than just filling a title but this should be rare.

Never put a coauthor by an AI assistant like claude or codex. All AI activity is the responsibility of the human and I expect you to take complete ownership of all AI driven development.

## Breaking Changes

A change is breaking when something made with an earlier version no longer works the same way after it. Examples are a project, a config file, or application settings that are read differently or no longer read, an export whose files are named or laid out differently, or a shortcut or command line option that is removed or changed. Brick keeps no compatibility code for these (see `AGENTS.md`), so the commit must say so.

Mark a breaking change with `!` after the type or scope, for example `feat(project)!: description`. The body says what breaks and what the user has to do about it, if anything, for example that projects lose their aspect ratio guide and need it picked again. A `BREAKING CHANGE: description` footer at the end of the body marks a commit as breaking too, but prefer the `!` so it shows in the subject. Breaking changes are listed first in the release notes (B10).

## Checking

Run `cargo xtask hooks` once in a clone to turn on the `commit-msg` hook, which rejects a commit message that does not follow these rules or credits an AI assistant as a co-author (B11). It also turns on the `pre-commit` hook, which rejects a commit that spells a word the British way (B13). Brick does not build from a clone until both hooks are on. Code in backticks may use upper case.

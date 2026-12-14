# Contributing

Brick is under active development and is not accepting community contributions right now. Pull requests will be closed without review.

Bug reports and feature requests are welcome. Open one with the [bug report](https://github.com/AquaMorph/Brick/issues/new?template=bug_report.yml) or [feature request](https://github.com/AquaMorph/Brick/issues/new?template=feature_request.yml) form on GitHub, or with Help > Report a Bug or Help > Request a Feature in the program. A feature request works best when it says what you are trying to do, not only the change you want.

This policy will be revisited once the program is more stable.

## Rules for a Pull Request

These rules apply to every pull request, drafts included. The limits below apply to everyone outside the project: the logins in [.github/TRIAGE_EXEMPTIONS.td](.github/TRIAGE_EXEMPTIONS.td) and anyone with write access are exempt.

<a id="one-problem"></a>

### One Problem per Pull Request

Fix one problem. Include every change that fix needs across the crates, platforms, tests, and documentation. Cleanups, refactors, and a second fix go in their own pull requests.

<a id="description"></a>

### Say What It Fixes

Title the pull request the way a commit subject is written (B11), in plain words that say what changes for the user. Fill in the template: the problem, the change, its scope, and how it was checked. Credit no AI assistant in the title or the description (B34).

<a id="verification"></a>

### Show That It Works

Say how you found the problem, how you checked the fix, and what you saw. "Tests pass" is not evidence.

UI changes need before and after screenshots. Add a short video when the change is about motion or timing. Upload them to the pull request. Do not commit them.

<a id="open-pr-limit"></a>

### 3 Open Pull Requests per Person

You can have 3 open pull requests. A fourth is closed when you open it. Get one merged or closed, then open it again.

<a id="conflict-window"></a>

### Keep Your Pull Request Mergeable

A pull request that conflicts with its base branch gets a `needs-rebase` label. If it still conflicts after 7 days with no activity, it is closed.

<a id="closure-and-reconsideration"></a>

## When Your Pull Request Is Closed

A pull request that breaks a rule gets a notice that names the rule and says how to fix it, and the `triage:closing` label. It closes 72 hours later. A reply or a push in that time sends it back for another look. A maintainer can add `triage:keep-open` to keep a pull request out of these rules.

After it is closed, fix the problem and comment on the pull request, or open a focused replacement pull request that links the old one.

<!--
PR title MUST be a Conventional Commit (it becomes the squash message):
  feat(editor): add smart list continuation
  fix(search): stop leaking cancellation tokens
Types: feat fix perf refactor docs test build ci chore revert   (append ! for breaking)
Target the `develop` branch (gitflow-lite). See ROADMAP.md and docs/14_Git_Workflow.md.
-->

## What & why

<!-- What does this change and why? Link the issue. -->
Closes #

## Stage

<!-- Which ROADMAP stage does this belong to? Work outside the active stage is usually deferred. -->
Stage:

## Checklist

- [ ] CI is green (`fmt`, `clippy`, tests and the packages on all three systems)
- [ ] New/changed behavior is covered by tests; bug fixes include a regression test
- [ ] Runs on every frame or key? → measured with a large file (docs/22)
- [ ] Accessibility: keyboard path + labels for any new interactive element
- [ ] Docs updated (relevant `docs/` page, settings/keymap reference, `CHANGELOG.md`)
- [ ] No new dependency without justification (docs/13 §7)
- [ ] Commits signed off (`git commit -s`, DCO)

## Screenshots / recordings

<!-- Required for any UI change. Before/after where relevant. -->

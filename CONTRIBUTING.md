# Contributing to Notepad Super Plus

Thanks for your interest! This file is the short version; the full guide with rationale
is [docs/15_Contribution_Guide.md](docs/15_Contribution_Guide.md).

> Version 2 is written entirely in Rust and runs on Windows, macOS and Linux. Start with
> [docs/22_Rust_Rewrite.md](docs/22_Rust_Rewrite.md), which explains how it is put together.

## Quick start

```bash
git clone https://github.com/sosakib/NotepadSuperPlus
cd NotepadSuperPlus
cargo run -- README.md
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

What each system needs is in [docs/BUILD.md](docs/BUILD.md). Before changing how something looks,
read [DESIGN.md](DESIGN.md).

If you work with Claude Code, the project asks for one skill, [unslop](https://github.com/heydamir/unslop),
which spots designs that look generic. Add it once:

```bash
claude plugin marketplace add heydamir/unslop
claude plugin install unslop@heydamir --scope project
```

## Ground rules

1. **Issue first** for non-trivial work. Check [docs/00_Project_Vision.md](docs/00_Project_Vision.md) §6
   (non-goals) before proposing features — the project is deliberately small.
2. **Follow the standards** in [docs/13_Coding_Standards.md](docs/13_Coding_Standards.md). CI enforces most of them.
3. **Tests accompany behavior changes**; bug fixes include a regression test.
4. **Small, single-purpose PRs** (< ~400 changed lines guideline).
5. **Docs are code** — update the relevant `docs/` page, `CHANGELOG.md`, and settings/keymap
   references in the same PR.
6. **Conventional Commits** ([docs/14_Git_Workflow.md](docs/14_Git_Workflow.md) §3). PR titles become the squash message.
7. **DCO sign-off** required: commit with `git commit -s`. No CLA.

## Branch model (gitflow-lite)

Work off `develop` via `feature/<slug>`; open the PR against `develop`. `main` is
release-only and protected. See [docs/ROADMAP.md](docs/ROADMAP.md) → *Branch & workflow model*.

## Review

Reviewers use the checklist in [docs/13_Coding_Standards.md](docs/13_Coding_Standards.md) §8.
Be kind — critique code, not people. By contributing you agree to the
[Code of Conduct](CODE_OF_CONDUCT.md).

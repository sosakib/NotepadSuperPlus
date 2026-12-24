# Support

## Before opening an issue

Most questions are answered in the docs:

| Question | Where |
|---|---|
| How do I install it? Why does SmartScreen warn me? | [docs/INSTALL.md](docs/INSTALL.md) |
| What's in this release? What isn't? | [docs/RELEASE_NOTES.md](docs/RELEASE_NOTES.md) |
| How do I build from source? | [docs/BUILD.md](docs/BUILD.md) |
| How does version 2 work inside? | [docs/22_Rust_Rewrite.md](docs/22_Rust_Rewrite.md) |
| What's still missing? | [docs/ROADMAP.md](docs/ROADMAP.md#after-20) |

## Known limitations

These are already known — no need to report them:

- **The packages are unsigned**, so Windows and macOS warn at the first start.
- Math, Mermaid diagrams and PDF export are **not implemented**.
- Right to left text is shown letter by letter in the editor. The preview shows it correctly.

The full list is in the [release notes](docs/RELEASE_NOTES.md#known-limitations).

## Reporting a bug

Open a [bug report](https://github.com/sosakib/NotepadSuperPlus/issues/new?template=bug_report.yml).

The single most useful thing you can include is **a document that reproduces it**. Markdown bugs
are almost always about specific input, and a three-line file that misrenders is worth more than
a paragraph of description.

Also helpful: your system and its version, the app version (Settings → About), and whether the file was
UTF-8 or UTF-16, LF or CRLF (shown in the status bar).

## Requesting a feature

Open a [feature request](https://github.com/sosakib/NotepadSuperPlus/issues/new?template=feature_request.yml).

This project is deliberately narrow: it edits text and previews Markdown. Requests that make it a
note-taking system, a wiki, or a knowledge graph will likely be declined — not because they are
bad ideas, but because they are a different product. [docs/00_Project_Vision.md](docs/00_Project_Vision.md)
explains the boundary.

## Security

**Do not open a public issue for a security problem.** See [SECURITY.md](SECURITY.md) for the
private reporting route.

## Questions and ideas

[GitHub Discussions](https://github.com/sosakib/NotepadSuperPlus/discussions) for anything that
isn't a bug or a concrete feature request.

## Response times

This is a volunteer-maintained project with no company behind it and no support contract. Issues
are read, but there is no guaranteed response time. Pull requests generally move faster than
requests — see [CONTRIBUTING.md](CONTRIBUTING.md).

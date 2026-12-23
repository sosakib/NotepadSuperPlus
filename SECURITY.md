# Security Policy

How version 2 protects your files is described in
[docs/22_Rust_Rewrite.md](docs/22_Rust_Rewrite.md#safety).

## Supported versions

The latest minor release receives security fixes, shipped as a patch release.

| Version | Supported |
| ------- | --------- |
| 2.0.x   | Yes |
| 1.x     | No. It is a different program underneath. Please update, settings are kept |

## Reporting a vulnerability

**Please do not open a public issue for security vulnerabilities.**

Report privately via GitHub's **Security Advisories** ("Report a vulnerability" on the
repository's Security tab). Include: affected version/commit, reproduction steps, impact,
and any suggested mitigation.

- We aim to acknowledge within **72 hours**.
- Coordinated disclosure window: **90 days** (negotiable for complex fixes).
- Confirmed vulnerabilities receive a CVE request and a credit in the advisory (opt-out available).

## Scope

In scope: the desktop application and its build/release pipeline — remote code execution,
a document that makes the app read or write files it shouldn't, unsafe HTML in an exported page,
lost or damaged files, supply-chain issues, and any network connection (the app makes **none**).

Out of scope: a compromised system or account, and physical access. There are no plugins.

## Privacy guarantee

No telemetry, no analytics, no tracking. The program contains no HTTP client. The only socket it
opens is a local one, through which a second start hands its files to the window that is already
open. Anything else is treated as a security defect.

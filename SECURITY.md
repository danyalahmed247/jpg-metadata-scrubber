# Security Policy

## Supported Versions

| Version | Supported |
| ------- | --------- |
| `1.1.x` (including beta pre-releases) | Yes |
| `1.0.x` | Security fixes via upgrade to `1.1.x` |

## Reporting a Vulnerability

If you discover a security issue—such as a crash/panic/DoS on malformed JPEG input, unintended metadata leakage that should have been stripped, an unexpected Android permission, or a path/overwrite bug—please **do not open a public GitHub issue**.

Instead, report it privately using **GitHub Security Advisories** on this repository (`Security` → `Report a vulnerability`):
https://github.com/danyalahmed247/jpg-metadata-scrubber/security/advisories/new

Please include:
- Affected platform (`Windows GUI`, `CLI`, or `Android`) and version (on Android, use **Settings → Copy Build Info**).
- Steps to reproduce or a minimal sample (avoid sharing sensitive personal photos).
- Expected vs. actual behavior.

## Security Guarantees by Design

- **Offline-only:** The Android app declares zero `INTERNET` and zero broad storage permissions.
- **Non-destructive:** Input files and URIs are opened strictly read-only; originals are never overwritten.
- **Memory-safe core:** `scrubber-core` forbids `unsafe` code (`#![forbid(unsafe_code)]`).

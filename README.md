# Satuk Desktop Core

[![Checks](https://github.com/tefirstudio/satuk-desktop-core/actions/workflows/check.yml/badge.svg)](https://github.com/tefirstudio/satuk-desktop-core/actions/workflows/check.yml)

Shared layout policy, workspace state, keybindings, configuration and IPC contracts for Satuk Desktop.

**Stage** · Design and acceptance criteria. This repository has no runnable desktop component or published release yet.

Define one deterministic desktop policy and a versioned contract between both window managers and the shell. Keep this library independent of rendering, protocol objects and the display server. Keep a single source of truth for focused output, workspace, window roles, geometry, stacking, key actions and layout history.

## Start here

Read the [implementation scope and acceptance cases](ACCEPTANCE.md) and [desktop architecture](https://github.com/tefirstudio/satuk-desktop). Run `bash scripts/check.sh` at the repository root. It checks project structure today. It enforces formatting, lint, tests and release builds once a Rust manifest exists.

Changes belong in this repository. The [integrated source tree](https://github.com/tefirstudio/satuk-desktop/tree/main/components/core) tracks the verified main revision.

## Community

[Contributing](CONTRIBUTING.md) · [Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Issues](https://github.com/tefirstudio/satuk-desktop-core/issues)

License pending. No open source license has been granted.

# Satuk Desktop Core

[![Checks](https://github.com/tefirstudio/satuk-desktop-core/actions/workflows/check.yml/badge.svg)](https://github.com/tefirstudio/satuk-desktop-core/actions/workflows/check.yml)

Shared layout policy, workspace state, keybindings, configuration and IPC contracts for Satuk Desktop.

**Stage** · The policy library is ready to embed: typed geometry, floating, master-stack, alternating split and hybrid layouts, a pure `Desktop` reducer with bounded effects, the key chord and action allowlist, a typed TOML configuration schema with localized diagnostics, a per-session Unix socket IPC transport, a command line, and Turkish and English catalogs. The recorded replay fixture and seeded randomized invariant tests run in CI without a display. No window manager consumes this library yet.

Define one deterministic desktop policy and a versioned contract between both window managers and the shell. Keep this library independent of rendering, protocol objects and the display server. Keep a single source of truth for focused output, workspace, window roles, geometry, stacking, key actions and layout history.

## Start here

Read the [implementation scope and acceptance cases](ACCEPTANCE.md) and [desktop architecture](https://github.com/tefirstudio/satuk-desktop). Run `bash scripts/check.sh` at the repository root; it enforces formatting, lint, tests and a locked release build.

Changes belong in this repository. The [integrated source tree](https://github.com/tefirstudio/satuk-desktop/tree/main/components/core) tracks the verified main revision.

## Configuration

The schema version is `satuk::SCHEMA_VERSION` (1). Every section is optional; an empty file is valid and the application runs from built-in defaults. The default user file is `$XDG_CONFIG_HOME/satuk-desktop/desktop.toml`, falling back to `$HOME/.config/satuk-desktop/desktop.toml`; `Config::user_path` resolves it from the environment. `satuk::config::Config::parse(&str)` collects every problem in the file and returns all diagnostics; `Config::to_toml` serializes a configuration back into a document that `parse` accepts.

Validate a file from the command line:

```
satuk-core validate [--file <path>]
```

Exit codes are 0 for a valid file, 1 for an invalid file and 2 for an unreadable one. Rendered diagnostics name the dotted field (for panels `panels[<index>].height`), the line, the message from the active catalog and a stable code. Unknown sections and unknown keys are errors. Nothing in the file is ever executed; identifiers are matched, not run.

| Setting | Accepted range |
| --- | --- |
| `desktop.gaps` | 0 to 256 |
| `desktop.outer-gaps` | 0 to 128 |
| `desktop.radius` | 0 to 64 |
| `desktop.master` | 0.1 to 0.9 |
| `workspaces.initial` | 1 to 36 |
| `workspaces.names` | at most `initial` non-empty entries |
| `panels[].height` | 8 to 512 |
| `effects.duration-ms` | 0 to 2000 |
| `rules[].workspace` | 1 to 36 |

Enum values: `layout` floating, master, split, hybrid; `profile` minimal, balanced, expressive; `motion` none, system, full; `renderer` auto, gpu, software; `battery-policy` adaptive, performance, power-save; panel `edge` top, bottom, left, right; rule `kind` normal, dialog, utility, toolbar, splash; panel modules launcher, workspaces, window-title, taskbar, tray, network, volume, brightness, battery, bluetooth, clock, calendar, media, notifications, show-desktop, spacer. `theme` is 1 to 64 characters from a to z, 0 to 9 and the dash. `[apps]` identifiers match `name` or `name.suffix` segments of letters, digits and dashes. Panel ids must be unique and `output` is `primary`, `*` or an output name.

### Bindings

`[bindings]` maps chords written as `Modifier+Key` (for example `"Super+Space"`) to action identifiers parsed by `satuk::bindings::Action::parse`. A user binding replaces the default binding for the same chord; every other default binding from `Bindings::defaults()` stays in place. Two entries that normalize to the same chord are a conflict error naming both lines. The chord `Super+Shift+Escape` is reserved for the emergency reset and cannot be bound; chords without a key (modifiers only) or with an unknown token are rejected with a hint.

### Reload, rollback and reset

A candidate file is parsed and validated as a whole before anything is applied. A failed reload preserves windows, keybindings and focus and yields one `Effect::Config(ConfigOutcome::Rejected)` with the diagnostics. The previous configuration is kept as a known-good snapshot: `config rollback` returns to it, `config reset` returns to the trusted defaults, and the reserved chord `Super+Shift+Escape` always triggers the reset.

### Size and output policy

Tiled windows keep their tile: minimum size hints never resize other windows or grow a slot. Floating windows are clamped to the work area: the requested size is raised to the minimum hint, capped by the work area, and the rectangle is pulled back inside. When an output disappears, its workspaces and windows are rehomed on the next remaining output (per-output mode recreates the matching workspace numbers there), focus falls back to a visible window of the replacement, and an active drag on the lost output ends.

## IPC

Both window managers embed `satuk::ipc::Server` in their event loop. The socket lives under `$XDG_RUNTIME_DIR/satuk-desktop/<namespace>.sock`; the namespace comes from `SATUK_NAMESPACE`, else `wayland-<WAYLAND_DISPLAY>`, else `x11-<DISPLAY>`, with every character outside `a-z0-9-` replaced by a dash. The directory is created with mode 0700 and the socket with mode 0600, and only paths owned by the current user are touched. A stale socket owned by the current user is reclaimed after a failed probe connect; a live session makes a second bind fail with `IpcError::Busy`.

Peers are accepted only when `SO_PEERCRED`, read through the safe `rustix::net::sockopt::socket_peercred` API, reports the same uid; the standard library credential call is still unstable, so the dependency is used instead. The 0700 directory remains the outer boundary.

Framing is one JSON value per line, UTF-8, holding a `satuk::protocol::Frame`. A line longer than `protocol::MAX_MESSAGE` (64 KiB) is answered with `Reply::Error` code `protocol.too-large` and the connection closes. Malformed JSON, frames that are not requests and non-numeric request ids are answered with `protocol.malformed` while the connection stays open; the error reply carries id 0 when the request id could not be read. `poll` never blocks: it accepts pending connections, reads and answers buffered lines, and returns immediately when nothing is pending. The server implements `AsFd` and `AsRawFd` for poll integration. Writes are buffered per client and never block; a subscriber whose backlog exceeds `MAX_MESSAGE * 4` is dropped after a final `Notice::Closed`, which `Server::notifications` also reports to the host.

Commands: `Ping`, `Version` (answers the core, protocol and schema versions), `Inspect`, `Windows`, `Workspaces`, `Outputs`, `Focus`, `Bindings`, `Config`, `ConfigValidate` (parses the given text and answers `Body::Diagnostics` without touching the desktop), `ConfigReload` (with inline text or `None` to read the default user file, bounded to `MAX_MESSAGE`), `ConfigReset`, `ConfigRollback`, `Execute`, `Window` and `Subscribe`. `Window` operations `close`, `focus`, `fullscreen`, `maximize`, `minimize` and `restore` map to targeted window requests; `toggle-floating` and `move <workspace>` act on the focused window and answer `window.not-focused` when the requested id does not match the focus. Every mutating command is applied to the `Desktop` in `poll`, which returns the produced effects; `broadcast` sends `Notice::Effects` to all subscribers.

## Command line

`satuk-core` (a thin wrapper around `satuk::cli::run`) serves `version`, `validate [--file <path>]`, `config print|get|check|reload|reset|rollback`, `replay <trace.json>`, the queries `windows`, `workspaces`, `outputs`, `focus`, `bindings`, `exec <action>`, `window <id> <operation>`, and `subscribe`, which prints notices as JSON lines until the session closes. The socket comes from `--socket <path>`, else `SATUK_SOCKET`, else the derived default. Exit codes: 0 ok, 1 invalid, 2 usage or unreadable file, 3 no session. No command accepts shell text; arguments are matched against fixed grammars. Every user-facing string comes from the catalogs.

## Not implemented yet

No window manager or shell consumes the library; rendering, Wayland and X11 adapters and the panel shell are future work. The `theme` value is validated as an identifier but no theme engine loads packs. Version negotiation only reports the protocol and schema versions in `Version` replies; there is no handshake beyond that. The backpressure cutoff for slow subscribers is implemented but not covered by a test. The IPC surface has no capability model: every local peer with the same uid may run every command.

## Community

[Contributing](CONTRIBUTING.md) · [Conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Issues](https://github.com/tefirstudio/satuk-desktop-core/issues)

License pending. No open source license has been granted.

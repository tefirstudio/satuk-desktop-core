## Purpose

Define one deterministic desktop policy and a versioned contract between both window managers and the shell. Keep this library independent of rendering, protocol objects and the display server. Keep a single source of truth for focused output, workspace, window roles, geometry, stacking, key actions and layout history.

## Implementation

1. Start with typed output, workspace and window IDs. Model logical rectangles, scale and reserved zones. A pure reducer accepts events and yields bounded effects for platform adapters. Do not expose raw Wayland or X11 handles across that boundary.
2. Implement floating, master-stack, alternating split and hybrid layouts. Hybrid tiles ordinary windows, floats transient dialogs and honors explicit user rules. Implement focus history, swap, resize, move, sticky, fullscreen, maximize, minimize, restore and scratchpad. Support named and dynamic workspaces, per-output assignment and a reversible layout toggle.
3. Apply minimum sizes, gaps and scale without overlaps or lost pixels. Handle negative output origins, fractional scales and unplugging an active monitor. Rehome unreachable windows and preserve focus and preferred output when possible.
4. Define a typed TOML schema with a schema version, defaults and diagnostics that identify the field and line. Support an explicit allowlist of actions, key chords, app IDs and window rules. Reject conflicting bindings and unsupported fields with actionable feedback. Parse and validate a whole candidate before atomic replacement. Keep a known-good snapshot. A failed reload must preserve windows, keybindings and focus.
5. Provide a small CLI for version, config validation, reload, workspace operations, inspection and event subscriptions. Use a per-session user-only Unix socket under XDG_RUNTIME_DIR, version negotiation, peer checks, bounded messages and backpressure. Never accept arbitrary shell text over IPC. Treat imported theme packs as data.

## Acceptance

- Replay identical event traces in both adapters and compare normalized actions, focus, geometry and visibility. Property-test seeded randomized create, move, toggle, destroy and hotplug sequences.
- Test empty state, one tiny output, two mixed scales, twenty windows, oversized minimum hints, focused-client exit and unplug during drag.
- Verify a broken theme, partial write, unsupported schema, conflicting key and malformed request cannot destroy working state. Check keyboard-only recovery.
- Publish the minimal command and event contract and a lockfile. Capture a replay fixture that CI can run without a display.

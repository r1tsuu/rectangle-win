# Plan

`rectangle-win` (`rect`) brings macOS Rectangle's keyboard window management to Windows without a GUI, while suppressing Windows' built-in Snap hotkeys.

## Decisions

| Topic | Decision | Why |
| --- | --- | --- |
| Scope | Personal CLI tool, no UI, no config file yet | Keeps the codebase small and focused on Win32 reliability |
| Keyboard layout | US layout, strict `Ctrl+Alt` (`⌃⌥`) and `Ctrl+Alt+Win` (`⌃⌥⌘`) | Matches Rectangle's default muscle memory one-for-one |
| Shortcut suppression | `WH_KEYBOARD_LL` hook with `0xFF` mask key | Registry `NoWinKeys` does not block `Win+Arrows` and breaks `Win+R` |
| Language | Rust 1.100 (edition 2024) + Microsoft's `windows` crate | Single small static `.exe`, zero GC pauses inside the keyboard hook |
| Code style | `rustfmt.toml`, pedantic Clippy, no `unwrap`/`expect` outside tests, sibling `tests.rs` | Same discipline as `oxide-horizons`; `unsafe` is isolated to `src/win32/` |

## Architecture

```text
[Win32 message-loop thread]                 [Worker thread]
  WH_KEYBOARD_LL hook                         Receives Option<WindowAction>
   ├─ Tracks 8 L/R modifier bits               ├─ Bypasses D3D & borderless fullscreen
   ├─ Swallows Win+Snap + injects 0xFF         ├─ Compensates DWM invisible borders
   ├─ Sends Rectangle actions non-blockingly   ├─ Un-maximizes before SetWindowPos
   └─ Passes everything else through           └─ Tracks restore & cycling state per HWND

[Hidden WS_EX_TOOLWINDOW IPC window]
  Handles CLI stop/exec, WTS lock/unlock modifier reset, WM_DISPLAYCHANGE, Ctrl+C
```

### Files

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | CLI parsing (`clap`) and tracing setup |
| `src/actions.rs` | `WindowAction` enum and IPC numeric IDs |
| `src/geometry.rs` | Pure rect math, DWM inset expansion, cycling and fullscreen checks (`geometry/tests.rs`) |
| `src/keybindings.rs` | US Rectangle map, Windows Snap blocklist and 8-bit modifier state machine (`keybindings/tests.rs`) |
| `src/daemon.rs` | Detached spawn, hidden IPC window, WTS session notifications, `Ctrl+C` handler, `doctor` |
| `src/win32/hook.rs` | `WH_KEYBOARD_LL` install/teardown, modifier reconciliation and `0xFF` mask injection |
| `src/win32/window.rs` | Foreground filtering, DWM bounds, multi-monitor sorting, mixed-DPI double pass, restore stack |
| `src/win32/dpi.rs` | `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` init |
| `src/win32/system.rs` | Token elevation check, `SPI_GETWINARRANGING` query, D3D fullscreen state |

### Win32 invariants

1. **Hook never blocks:** `WH_KEYBOARD_LL` only updates an `AtomicU8`, sends over a bounded channel with `try_send`, and returns—avoiding `LowLevelHooksTimeout` unhooking and typing lag.
2. **No accidental Start menu or menu bar focus:** Swallowed `Win` or `Alt` chords inject synthetic `0xFF` (`LLKHF_INJECTED`) so releasing the modifier does not trigger Explorer or app menus.
3. **No 7px DWM gaps:** Target coordinates are expanded by `GetWindowRect` minus `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)`.
4. **Mixed-DPI monitors:** Per-Monitor V2 DPI is enabled at startup; cross-monitor moves and un-maximized transitions re-measure insets and run a corrective second `SetWindowPos`.
5. **No stuck modifiers after lock/UAC:** The hook tracks keydowns/keyups, reconciles against `GetAsyncKeyState`, and clears state on `WTS_SESSION_LOCK` / `WTS_SESSION_UNLOCK`.

## Milestones

| Phase | Scope | Status |
| --- | --- | --- |
| Phase 0 | Rust scaffold, CLI surface, pure geometry/keybinding tables, initial `WH_KEYBOARD_LL` + `SetWindowPos` loop | Done |
| Phase 1 | Stateful cycling for char-cell apps, fullscreen bypass, fixed-size window centering/display move, `WTSRegisterSessionNotification` lock/unlock reset, hidden top-level IPC + `Ctrl+C` shutdown, elevation/Snap checks in `doctor`, `oxide-horizons` lints and live Windows verification | Done |
| Phase 2 | `rect autostart install [--elevated]` / `uninstall` via Task Scheduler, rotating log file in `%LOCALAPPDATA%\rect\logs`, sleep/resume soak testing | Next |

## Risks

| Risk | Mitigation |
| --- | --- |
| Elevated windows ignore `SetWindowPos` under UIPI | Detected and logged clearly (`ERROR_ACCESS_DENIED`); `rect doctor` reports privilege level |
| Character-cell apps (Windows Terminal) snap to rounded heights/widths | `WindowManager` records post-move actual rects and cycles on `last_snap` with ±24px tolerance |
| Defender false positives on unsigned local hook binaries | Keep release binary local; exclude build/install folder if needed |

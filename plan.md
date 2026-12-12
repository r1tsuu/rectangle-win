# Rectangle for Windows (`rect`) — Scope, Plan & Evaluation

## 1. Confirmed Scope & Decisions

- **Target:** Personal CLI-only tool (no GUI, no system tray, no TOML config system needed right now).
- **Keyboard layout:** US layout, sticking strictly to **`Ctrl + Alt`** (`⌃⌥` on macOS) and **`Ctrl + Alt + Win`** (`⌃⌥⌘` on macOS) for Rectangle's default keybindings.
- **Windows shortcut removal:** Selectively suppress built-in Windows Snap shortcuts via `WH_KEYBOARD_LL` (with Start Menu masking) while leaving unrelated `Win` shortcuts (`Win+R`, `Win+E`, `Win+L`, Start tap) untouched.

### Rectangle Keybinding Parity

| Action | macOS Rectangle | Windows (`rect`) | Notes |
| :--- | :--- | :--- | :--- |
| Left / Right / Top / Bottom Half | `⌃⌥ ←/→/↑/↓` | `Ctrl+Alt+←/→/↑/↓` | Repeated Left/Right cycles `1/2 → 2/3 → 1/3` |
| Top-Left / Top-Right Quarter | `⌃⌥ U / I` | `Ctrl+Alt+U / I` | |
| Bottom-Left / Bottom-Right Quarter | `⌃⌥ J / K` | `Ctrl+Alt+J / K` | |
| First / Center / Last Third | `⌃⌥ D / F / G` | `Ctrl+Alt+D / F / G` | |
| First Two-Thirds / Last Two-Thirds | `⌃⌥ E / T` | `Ctrl+Alt+E / T` | |
| Maximize (Work Area) | `⌃⌥ ↩` | `Ctrl+Alt+Enter` | Fits monitor work area (respects taskbar) |
| Center | `⌃⌥ C` | `Ctrl+Alt+C` | Keeps current window size |
| Restore (Undo) | `⌃⌥ ⌫` | `Ctrl+Alt+Backspace` | Per-window pre-snap geometry stack |
| Larger / Smaller | `⌃⌥ = / -` | `Ctrl+Alt+= / -` | ±5% step resize, clamped to work area |
| Next / Previous Display | `⌃⌥⌘ →/←` | `Ctrl+Alt+Win+→/←` | Preserves proportional rect across monitors/DPIs |

### Suppressed Windows Shortcuts

- `Win + ← / → / ↑ / ↓` (Snap left/right, maximize, restore/minimize)
- `Win + Shift + ← / → / ↑ / ↓` (Move across monitors, vertical stretch/restore)
- `Win + Alt + ↑ / ↓` (Windows 11 top/bottom half snap)
- `Win + Z` (Windows 11 Snap Layouts flyout)

### Out of Scope (v1)

- GUI settings window, tray icon, or visual snap preview overlays.
- Config file / custom keybinding editor (hardcoded US Rectangle defaults).
- Dynamic tiling window manager trees (e.g., BSP layouts).
- Mouse drag-to-edge snap replacement.

---

## 2. Tech Stack

- **Language:** Rust (edition 2024, `x86_64-pc-windows-msvc`) — single static binary (~2–4 MB), ~2–5 MB RAM, deterministic sub-millisecond hook execution with zero GC pauses.
- **Win32 API:** `windows` (official Microsoft crate) for `WH_KEYBOARD_LL`, `SendInput`, `DwmGetWindowAttribute`, `SetWindowPos`, `EnumDisplayMonitors`, `SetProcessDpiAwarenessContext`, and message-only IPC window (`HWND_MESSAGE`).
- **CLI:** `clap` (derive) for `start`, `stop`, `status`, `exec <action>`, `doctor`.
- **Concurrency:** `crossbeam-channel` for lock-free handoff from the low-level keyboard hook thread to the window-manipulation worker thread.
- **Logging:** `tracing` + `tracing-subscriber`.

---

## 3. Architecture & Windows Engineering Requirements

```text
[Win32 Message Loop Thread]               [Worker Thread]
  WH_KEYBOARD_LL callback                   Receives WindowAction via channel
   ├─ Matches suppressed Win+*?             ├─ Resolves foreground HWND & monitor
   │   └─ Inject mask key (0xFF), return 1  ├─ Compensates DWM invisible borders
   ├─ Matches Rectangle shortcut?           ├─ Restores zoomed/maximized windows
   │   └─ try_send(Action), return 1        └─ Calls SetWindowPos (DPI-safe)
   └─ Else CallNextHookEx()
                                          [Message-Only IPC Window (HWND_MESSAGE)]
                                            Receives stop / exec messages from CLI
```

Key Windows invariants handled by design:
1. **Non-blocking hook:** Never do window calls or blocking I/O inside `WH_KEYBOARD_LL` (avoids `LowLevelHooksTimeout` unhooking and typing lag).
2. **Start Menu masking:** Inject synthetic `0xFF` (`SendInput`, `LLKHF_INJECTED`) whenever swallowing a `Win+*` combo so releasing `Win` doesn't open the Start Menu.
3. **Invisible DWM borders:** Compute frame insets via `GetWindowRect` vs `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)` so snapped windows have zero ~7px visual gaps.
4. **Mixed-DPI monitors:** Declare `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` at startup and re-apply `SetWindowPos` when moving windows across monitors with different scale factors.
5. **Special windows:** Skip desktop/taskbar/cloaked windows; call `ShowWindow(SW_RESTORE)` before moving maximized (`IsZoomed`) windows.
6. **UIPI / Elevated windows:** Non-elevated processes cannot control Admin windows; expose elevation status in `rect doctor` and allow running elevated via shell or Task Scheduler logon task.

---

## 4. Phased Implementation Plan

### Phase 0 — Scaffold & Win32 Spike (Done in initial scaffold)
- Rust project (`rect` binary), CLI commands (`start`, `stop`, `status`, `exec`, `doctor`).
- Pure geometry module + unit tests; hardcoded keybindings & suppression matcher + unit tests.
- Working `WH_KEYBOARD_LL` hook + `0xFF` Start Menu mask + DWM-compensated `SetWindowPos` engine + `HWND_MESSAGE` IPC.

### Phase 1 — Real-World Verification & Edge Cases (1–2 days)
- Validate every shortcut across Chrome, VS Code, Windows Terminal, Explorer, UWP Settings, and multi-monitor mixed-DPI layouts.
- Tune cycle tolerance for character-cell apps (e.g., Windows Terminal) and verify fullscreen game/video bypass behavior.
- Add `WTSRegisterSessionNotification` handling to reset modifier tracking on `Win+L` lock/unlock.

### Phase 2 — Autostart & Operational Polish (1 day)
- Add `rect autostart install [--elevated]` / `uninstall` via Windows Task Scheduler.
- Add optional rotating file logger in `%LOCALAPPDATA%\rect\logs` for background daemon debugging.
- Verify sleep/resume and display hot-plug (`WM_DISPLAYCHANGE`) stability.

---

## 5. Work Evaluation & Risk Assessment

| Milestone | Effort (solo) |
| :--- | :--- |
| Initial scaffold + working core daemon (Phase 0) | ~0.5–1 day |
| Real-world app/DPI/lock-screen hardening (Phase 1) | ~1–2 days |
| Autostart + file logging + daily-driver polish (Phase 2) | ~1 day |
| **Total for personal daily-driver tool** | **~3–4 days** |

### Risks & Mitigations
- **Stuck modifier keys after `Win+L` / UAC:** Verify live state via `GetAsyncKeyState` inside the hook rather than trusting cached booleans alone.
- **Elevated windows ignored under UIPI:** Document and surface in `rect doctor`; run elevated at logon via Task Scheduler when desired.
- **Defender false positives on local unsigned hook binary:** Keep release binary local / add repo target or install folder to Defender exclusions if needed.
- **App minimum-size / char-grid rounding:** Use ±16px tolerance when detecting current snap state for repeated-press cycling.

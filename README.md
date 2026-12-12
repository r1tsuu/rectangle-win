# rectangle-win (`rect`)

`rect` is a headless Windows port of [Rectangle](https://rectangleapp.com/) for a US keyboard. It maps macOS Rectangle shortcuts (`⌃⌥` to `Ctrl+Alt`) onto Windows window placement and swallows Windows' built-in Snap shortcuts (`Win+Arrows`, `Win+Z`) so they stop getting in the way.

There is no GUI, tray icon or config file. All bindings are fixed to Rectangle's US defaults.

## Shortcuts

| Action | Shortcut | Behaviour |
| --- | --- | --- |
| Left / right half | `Ctrl+Alt+←` / `Ctrl+Alt+→` | Repeated presses cycle `1/2 → 2/3 → 1/3` |
| Top / bottom half | `Ctrl+Alt+↑` / `Ctrl+Alt+↓` | Splits active monitor work area vertically |
| Quarters | `Ctrl+Alt+U` / `I` / `J` / `K` | Top-left, top-right, bottom-left, bottom-right |
| Thirds | `Ctrl+Alt+D` / `F` / `G` | First, center, last third |
| Two-thirds | `Ctrl+Alt+E` / `T` | First two-thirds, last two-thirds |
| Maximize | `Ctrl+Alt+Enter` | Fills monitor work area without covering the taskbar |
| Center | `Ctrl+Alt+C` | Keeps current size; works on fixed-size dialogs too |
| Restore | `Ctrl+Alt+Backspace` | Restores pre-snap size, position or maximized state |
| Larger / smaller | `Ctrl+Alt+=` / `Ctrl+Alt+-` | Resizes in 5% steps, clamped to the work area |
| Next / previous display | `Ctrl+Alt+Win+→` / `←` | Moves proportionally across monitors and mixed DPIs |

## Suppressed Windows shortcuts

While the daemon runs, `WH_KEYBOARD_LL` eats these chords and injects an unassigned `0xFF` mask key so releasing `Win` does not open the Start menu. Other `Win` shortcuts (`Win+R`, `Win+E`, `Win+L`, bare `Win` tap) pass through untouched.

| Suppressed chord | Native Windows action |
| --- | --- |
| `Win+←/→/↑/↓` | Snap left/right, maximize, restore/minimize |
| `Win+Shift+←/→/↑/↓` | Move across monitors, vertical stretch/restore |
| `Win+Alt+↑/↓` | Windows 11 top/bottom half snap |
| `Win+Z` | Windows 11 Snap Layouts flyout |

## Install

One-command install from the newest GitHub Release (downloads `rect.exe`, verifies SHA-256, adds `%LOCALAPPDATA%\rect\bin` to `PATH`, registers logon autostart and starts the daemon):

```powershell
irm https://raw.githubusercontent.com/r1tsuu/rectangle-win/main/install.ps1 | iex
```

> **Unsigned alpha note:** Prebuilt alpha binaries are not code-signed yet, so Windows Defender may flag downloaded binaries that install `WH_KEYBOARD_LL`. If you have Rust installed, building locally avoids downloaded-binary reputation warnings:
>
> ```powershell
> cargo install --git https://github.com/r1tsuu/rectangle-win
> rect autostart install
> rect start
> ```

## Getting started

The toolchain is pinned in [rust-toolchain.toml](rust-toolchain.toml) (Rust 1.100.1, edition 2024).

To build from source instead, install `rect` via Cargo or run from the repo root with the `cargo rect` alias in [.cargo/config.toml](.cargo/config.toml):

```powershell
cargo install --path .
```

| Command | What it does |
| --- | --- |
| `rect start` | Starts the daemon detached in the background (logs to `%LOCALAPPDATA%\rect\data\logs`) |
| `rect start --foreground` | Runs in the current terminal with stdout and file logs (`Ctrl+C` stops cleanly) |
| `rect stop` | Signals the running daemon to unhook and exit |
| `rect restart` | Stops the running daemon, waits for exit, and starts a fresh background instance |
| `rect status` | Prints `running` or `stopped` |
| `rect exec <action>` | Runs one action (for example `rect exec left-half`) via the daemon or directly |
| `rect autostart install [--elevated]` | Registers a Windows Task Scheduler logon task (works on battery, no timeout) |
| `rect autostart uninstall` | Removes the Windows Task Scheduler logon task |
| `rect autostart status` | Prints whether the logon task is installed and its privilege level |
| `rect logs [-n 40] [--path]` | Prints the tail of the newest daily log file, or the log directory path |
| `rect completions <shell>` | Emits shell completions (`rect completions powershell`) |
| `rect doctor` | Reports daemon state, privileges, autostart, log directory, Snap, DPI and monitors |

## Checks

```powershell
cargo fmt --check
cargo clippy --all-targets
cargo test
```

## Notes

- **Elevated windows:** Windows UIPI blocks a standard-privilege process from moving elevated windows (Task Manager, Admin Terminal). `rect doctor` reports your privilege level; run `rect autostart install --elevated` from an Administrator PowerShell (or start `rect` elevated) when you want Admin windows managed.
- **Fullscreen bypass:** Borderless fullscreen windows and exclusive Direct3D apps are left alone.
- **Sleep and lock resilience:** Modifier state resets on `Win+L` lock/unlock (`WM_WTSSESSION_CHANGE`), and `WH_KEYBOARD_LL` reinstalls automatically after sleep/hibernate (`WM_POWERBROADCAST`).

## Docs

| File | What it covers |
| --- | --- |
| [PLAN.md](PLAN.md) | Scope, design decisions, Win32 invariants, milestones and risks |
| [LICENSE](LICENSE) | MIT license |

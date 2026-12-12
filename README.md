# rectangle-win (`rect`)

Headless, CLI-only **Rectangle** window manager for Windows (US keyboard layout, strict `Ctrl + Alt` defaults).

- Maps macOS Rectangle shortcuts (`⌃⌥` → `Ctrl + Alt`) directly to Windows window management.
- Suppresses built-in Windows Snap shortcuts (`Win + Arrows`, `Win + Shift + Arrows`, `Win + Alt + Up/Down`, `Win + Z`) via a low-level keyboard hook (`WH_KEYBOARD_LL`) without triggering the Start Menu or breaking other `Win` shortcuts (`Win+R`, `Win+L`, etc.).
- Compensates for invisible Windows 10/11 DWM drop-shadow borders (`DWMWA_EXTENDED_FRAME_BOUNDS`) and mixed-DPI multi-monitor setups.

## Keybindings (Rectangle Default, US Layout)

| Action | Shortcut | Notes |
| :--- | :--- | :--- |
| Left / Right / Top / Bottom Half | `Ctrl+Alt+←/→/↑/↓` | Repeated press cycles `1/2 → 2/3 → 1/3` |
| Top-Left / Top-Right Quarter | `Ctrl+Alt+U` / `Ctrl+Alt+I` | |
| Bottom-Left / Bottom-Right Quarter | `Ctrl+Alt+J` / `Ctrl+Alt+K` | |
| First / Center / Last Third | `Ctrl+Alt+D` / `Ctrl+Alt+F` / `Ctrl+Alt+G` | |
| First Two-Thirds / Last Two-Thirds | `Ctrl+Alt+E` / `Ctrl+Alt+T` | |
| Maximize (Work Area) | `Ctrl+Alt+Enter` | Fits monitor work area (respects taskbar) |
| Center | `Ctrl+Alt+C` | Keeps current size |
| Restore (Undo) | `Ctrl+Alt+Backspace` | Restores pre-snap window rect |
| Larger / Smaller | `Ctrl+Alt+=` / `Ctrl+Alt+-` | ±5% step resize |
| Next / Previous Display | `Ctrl+Alt+Win+→` / `Ctrl+Alt+Win+←` | Preserves proportional position/size |

## Suppressed Windows Shortcuts

- `Win + ← / → / ↑ / ↓`
- `Win + Shift + ← / → / ↑ / ↓`
- `Win + Alt + ↑ / ↓`
- `Win + Z`

## CLI Usage

```powershell
# Build release binary
cargo build --release

# Run in the foreground (with logs)
rect start --foreground

# Start detached in the background
rect start

# Check whether daemon is running
rect status

# Trigger an action directly (even without daemon running)
rect exec left-half

# Stop background daemon
rect stop

# Check environment (DPI awareness, elevation/UIPI, native Snap status)
rect doctor
```

## Notes

- **Elevated (Admin) windows:** Windows UIPI prevents a non-elevated process from intercepting keys or moving elevated windows (e.g., Task Manager, Admin Terminal). Run `rect start` from an elevated shell or register an elevated logon task if you want Admin windows managed too.
- **No GUI / No custom config:** Built intentionally as a minimal personal CLI tool with hardcoded Rectangle defaults.

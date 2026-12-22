# RubyRice

A personal CachyOS + Hyprland desktop built from native Rust applications.

> **Status: experimental.** This repository is not yet a complete clean-install profile. Keep the existing login path and Quickshell available until the target machine has passed the manual validation checklist. Do not enable greetd from this branch yet.

## Design

- Rust applications with GTK4 and GTK4 Layer Shell.
- Existing wallpaper as the background; neutral, moderately frosted glass; no extra accent colors.
- One continuous system-only top bar on every connected monitor.
- Time/date in the center (\`3:15 Mon 21\` or 24-hour equivalent), plus a cloud control.
- Three monitor-local workspaces, with a full-workspace horizontal transition provided by Hyprland's \`slidefade\`.
- A single shared quick popup for Control Center, weather, calendar, and media. Switching page keeps the same popup; GTK popover autohide handles outside clicks.
- Media mini-player next to volume, using MPRIS.
- No WebView, Electron, embedded JavaScript runtime, or separate media daemon.

See [docs/design-spec.md](docs/design-spec.md) for the agreed interaction contract.

## Current implementation

| Area | Implemented in this branch | Still requires verification or implementation |
|---|---|---|
| RubyShell bar | GTK4 Layer Shell window per GDK monitor; hotplug model listener; CPU/RAM, AMD sysfs or optional Intel `intel_gpu_top` utilization, battery sampling; compact clock; local workspace indicators | Visual validation on the user's two-monitor layout; GPU counters depend on kernel permissions; settings for clock and monitor mapping |
| Hyprland IPC | Reads monitor/workspace JSON; listens to workspace and monitor events; command socket supports popup toggles and monitor-local previous/next | Merge the supplied keybind fragment only after checking the user's complete existing keybinds |
| Popups | One cloud-anchored GTK popover with pages for Control Center, weather, calendar, network, Bluetooth, sound, brightness, notifications and media; autohide enabled | Test outside-click behavior on the actual Wayland session; improve live refresh and device selection |
| Launcher | GIO application list, case-insensitive search, focuses on Super+Space, Enter launches first visible result, same shared popover | Arrow-key result navigation and visual testing |
| Media | MPRIS active-player discovery, play/pause, previous/next, seek, progress, album label and local-file artwork | Remote artwork is intentionally not downloaded; test with the user's browser/video players |
| Weather/calendar | Open-Meteo geocoding and current/five-day summary on demand; saved city; wheel toggles weather/calendar | Visual refinement and real network testing |
| RubyGreeter | Centered GTK glass form; icon-only UEFI/restart/power actions; greetd IPC PAM conversation and fixed Hyprland session command are present in code | Full security review; real greetd test on a separate VT; failure/cancel/retry tests; do not enable greetd yet |
| CachyOS bootstrap | Installs build dependencies and runtime adapters | Does not install or configure a complete desktop/session |
| Local build | Builds release binaries and copies them to \`~/.local/bin\` | No systemd services, desktop session, greetd config, automatic keybind migration or rollback installer |

### Important limitations

- The Lua compositor fragment uses the \`hl\` helper API from the 43PR Lua-style configuration. It is not a stock Hyprland Lua API and is not automatically sourced.
- \`slidefade\` moves the real workspace and its windows. The extra transient blur during the transition is **not implemented**; do not claim it is.
- Network, Bluetooth, sound and brightness controls currently use command-line adapters (\`nmcli\`, \`bluetoothctl\`, \`wpctl\`, \`brightnessctl\`). Device lists and reliable live-state subscriptions are not complete.
- The notification page currently exposes Do Not Disturb through \`makoctl\`; it is not a notification-history center.
- A successful \`cargo check\` does not prove the graphical layout, Layer Shell focus behavior, outside-click dismissal, MPRIS browser integration or greetd login work on the target machine.

## Build on CachyOS

    git clone https://github.com/b-1-o/Rubyrice.git
    cd Rubyrice
    bash installer/bootstrap-cachyos.sh
    cargo fmt --all -- --check
    cargo check --workspace
    cargo test --workspace
    cargo run -p ruby-shell

Run the greeter preview in a second terminal:

    cargo run -p ruby-greeter

The preview deliberately disables authentication and power actions. Set \`RUBYRICE_WALLPAPER=/path/to/wallpaper\` to preview another local image.

The shell command endpoint lives at \`$XDG_RUNTIME_DIR/rubyrice/shell.sock\` and accepts:

- \`ruby-shell toggle-control-center\`
- \`ruby-shell toggle-launcher\`
- \`ruby-shell workspace-prev\`
- \`ruby-shell workspace-next\`

The sample 43PR keybind fragment is [compositor/keybinds.lua.example](compositor/keybinds.lua.example). It is not installed automatically. Preserve and inspect the user's existing keybinds before merging it.

## Installation and recovery policy

The current scripts are developer/bootstrap tools, not a one-command installer. A production installation flow still needs to:

1. Support a clean CachyOS installation and install the selected Hyprland session.
2. Install RubyShell and RubyGreeter with correct permissions and runtime dependencies.
3. Provide a stock-Hyprland config or explicitly validate the 43PR Lua integration variant.
4. Safely merge keybindings without overwriting user shortcuts.
5. Configure a dedicated greeter session and test greetd IPC login on a separate VT.
6. Keep a TTY login available and never disable the old login path automatically.
7. Back up every modified file and provide an uninstall/rollback command.
8. Let the user choose a wallpaper; never put a private wallpaper in this public repository.

Until those checks pass, keep the current display/login manager and Quickshell intact.

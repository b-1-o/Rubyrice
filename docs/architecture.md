# Architecture

RubyRice is a native Wayland desktop layer for Hyprland, not a replacement compositor or a complete desktop environment.

## Runtime principles

- One long-lived RubyShell process owns all per-monitor top bars and transient surfaces.
- Optional popup pages are created once and shown on demand.
- GTK4 is the widget toolkit; GTK4 Layer Shell anchors each bar to its output.
- Hyprland IPC is used for monitor/workspace state. The event socket wakes the UI; state is queried only after relevant events.
- Native services are preferred. Current adapters are intentionally small command-line calls where a D-Bus integration is not implemented yet.
- Keep the current wallpaper visible. Use transparent GTK surfaces and targeted Hyprland blur rules; do not apply global blur.
- Avoid WebView, Electron, QML, redundant daemons, and continuous process spawning.

## RubyShell

### Top bar

- A GDK monitor model creates one \`ruby-shell-bar\` layer surface per connected output.
- The GDK monitor model's \`items-changed\` signal adds/removes bars after output hotplug.
- The bar is a single \`GtkCenterBox\`: metrics/workspaces on the left, time/weather in the center, and system controls on the right.
- CPU and RAM are read from \`/proc\`; GPU usage is displayed only when a supported sysfs \`gpu_busy_percent\` node is available; battery is read from \`/sys/class/power_supply\`.
- A one-second shared sampler feeds all bars. It is not one sampler per monitor.
- Clock uses local system time. \`RUBYRICE_CLOCK_FORMAT=12h\` enables 12-hour time; otherwise it uses 24-hour time.

### Workspace mapping and IPC

- \`hyprland.rs\` reads \`j/monitors\` and \`j/workspaces\` from the active Hyprland instance socket.
- A worker listens to \`.socket2.sock\`; workspace and monitor events trigger a state refresh.
- The current mapping assigns workspaces 4–6 to internal eDP/LVDS outputs and 1–3 to other outputs. This is suitable for the current two-output laptop/external-monitor setup, not an arbitrary number of external monitors.
- Buttons and previous/next commands dispatch real Hyprland workspace changes; the indicator is not a fake local animation.
- \`compositor/rubyrice-hyprland.lua\` configures persistent workspaces and native \`slidefade\` through the 43PR \`hl\` helper. It is not part of stock Hyprland and must not be loaded without that helper API.
- Native \`slidefade\` transitions the workspace and its windows. A custom transient blur synchronized with the transition has not been implemented or measured.

### Command socket and keybindings

- RubyShell creates \`$XDG_RUNTIME_DIR/rubyrice/shell.sock\`.
- The parent directory is mode \`0700\`; the socket is mode \`0600\`.
- Accepted commands are a fixed allow-list: Control Center toggle, launcher toggle, previous workspace and next workspace.
- The sample keybind file targets the 43PR Lua helper API. It is intentionally not installed automatically so existing bindings are not overwritten.

### Shared popup

- A single GTK \`Popover\` is attached to the cloud control and contains a \`Stack\` of pages.
- Bar buttons and hotkeys change the page in that same popover, keeping its anchor stable.
- \`set_autohide(true)\` requests outside-click dismissal; this must be verified under the actual Hyprland/Wayland session.
- Pages currently include quick settings, weather, calendar, network, Bluetooth, sound, brightness, notifications and media.
- Network and Bluetooth are controlled with \`nmcli\` and \`bluetoothctl\`; sound with \`wpctl\`; brightness with \`brightnessctl\`; DND with \`makoctl\`. These are action adapters, not yet live D-Bus state models or full device selectors.
- Weather uses Open-Meteo geocoding/forecast endpoints through \`curl\`, and makes a request only after the user refreshes. The chosen city is saved under XDG config.
- Weather cloud click selects weather; mouse-wheel over the cloud toggles weather/calendar.
- The launcher uses GIO AppInfo, filters names and launches desktop applications.

### MPRIS

- One worker owns MPRIS D-Bus player handles and the progress tracker.
- The bar's contextual media button is hidden when no active media item is available.
- The mini-player exposes only actions supported by the active player: play/pause, previous/next and seek.
- Current progress updates use the MPRIS progress tracker at a one-second interval. The UI bridge forwards snapshots to GTK.
- Local `file://` album artwork is rendered when present; remote artwork URLs remain intentionally unfetched to avoid unexpected network requests.

## RubyGreeter

- The GTK UI is centered on the first GDK monitor and uses the selected wallpaper.
- In non-greetd preview mode, authentication and power controls are disabled.
- When \`GREETD_SOCK\` exists, the application runs the greetd IPC PAM conversation in a worker thread. Visible and secret prompts are handled separately; secret responses are zeroized after IPC write.
- After \`Response::Success\`, the greeter requests the fixed allow-listed command \`/usr/bin/start-hyprland\`.
- The current implementation has not been validated against a real greetd service/VT and is not approved for automatic login startup.
- Before production use, review socket lifecycle/cancellation, multi-prompt PAM behavior, environment passing, session failure handling, monitor selection and TTY recovery.

## Shared UI crate

\`ruby-ui\` installs shared neutral CSS. CSS provides translucent fills, borders and geometry; compositor blur is a separate Hyprland rule. The crate should remain a small collection of shared primitives, not a second UI framework.

## Installation stages

1. Bootstrap build/runtime dependencies.
2. Build binaries and run them manually in the existing session.
3. Validate bars, monitor mapping, popup autohide, IPC, media, weather and system controls.
4. Add a reversible compositor/keybind installer with backup and conflict checks.
5. Test RubyGreeter under greetd on a spare VT with a working TTY login available.
6. Only after all tests, offer an explicit opt-in migration from the existing shell/login setup.

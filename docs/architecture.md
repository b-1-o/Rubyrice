# Architecture

## Design constraints

RubyRice is intended to be a native Wayland desktop layer for Hyprland, not a replacement compositor or a full desktop environment.

### Runtime principles

- Prefer event-driven updates over polling timers.
- Avoid a WebView or embedded JavaScript runtime.
- Keep one long-lived shell process where practical.
- Load optional UI only when opened.
- Query Hyprland and system services through their native IPC/D-Bus interfaces.
- Keep GTK widgets simple; use compositor blur for glass instead of expensive in-app blur effects.
- Keep panel and popup namespaces distinct so Hyprland rules can target only RubyRice surfaces.
- Do not start helpers that are not required by the active feature.

## Applications

### RubyShell

The shell owns one continuous top bar per monitor, monitor-local workspace indicators, the Super+X quick-settings Control Center and lightweight popups. GTK4 Layer Shell is used for surfaces anchored to each Wayland output.

Current prototype:
- Creates one top layer surface per GDK monitor.
- Uses the namespace `ruby-shell-bar`.
- Shows placeholder values only.
- Does not yet connect to Hyprland IPC, PipeWire, NetworkManager or system metrics.

### RubyGreeter

The current binary is a visual preview only. It is not a production greeter.

Production requirements before enabling greetd:
- Complete greetd IPC authentication state machine.
- Handle every PAM auth message type without assuming it is always a password prompt.
- Never log or persist passwords, OTPs or other secret responses.
- Launch only an allow-listed desktop session command.
- Pass a controlled environment and preserve required session variables.
- Handle cancellation, failed authentication and repeated attempts.
- Test under greetd on a separate VT while keeping a working TTY fallback.

#### Workspace transition

The whole workspace and its windows must slide horizontally as a page, with fade/disappearance and a restrained transient blur. Hyprland's native `slidefade` workspace animation is the baseline. Blur during the transition is a separate experiment; do not emulate this by sliding only the indicator.

### Control Center and launcher

The quick-settings home surface is toggled with Super+X and provides network, Bluetooth, audio, brightness, notifications and media. The application launcher is toggled with Super+Space and lists visible desktop applications using GIO AppInfo. Both are pages on the same per-monitor anchored popover and close through GTK popover autohide when clicked outside.

## Ruby UI crate

Shared GTK CSS and small reusable primitives. It must not become a second widget framework.

## Visual language

- Use the current wallpaper as the background.
- No additional accent colors.
- Use neutral white/black translucent surfaces.
- Keep text and icon colors inherited from the wallpaper-aware material.
- Use subtle borders and small radii.
- Action controls at the bottom of the greeter are icon-only.
- One continuous top bar, not detached islands.
- Compact clock format such as `3:15 Mon 21` with selectable 12/24-hour time.
- Clicking the cloud icon opens weather; hovering it and scrolling toggles between weather and calendar.
- No clock capsule or oversized colored buttons.
- The compositor should provide blur behind the specific RubyRice surface. GTK CSS provides translucent fill and borders.

## Clean installation strategy

The eventual installer will be staged:

1. Install build/runtime dependencies.
2. Build and run RubyShell manually.
3. Validate monitor mapping and workspace behavior.
4. Install RubyGreeter only after authentication tests.
5. Configure greetd on a dedicated VT and preserve TTY recovery.
6. Only then optionally disable the previous shell/display-manager startup path.

Every configuration mutation must be backed up and reversible.

# RubyRice design specification

This document records the agreed product and interaction requirements. Treat it as the source of truth for future UI implementation. Do not invent accent colors, decorative elements, labels, or interactions that contradict it.

## Visual language

- The user's existing wallpaper remains the background. Do not substitute a generated gradient, colored background, or bundled wallpaper by default.
- Reuse the material character of the user's current top bar: neutral translucent glass, moderately frosted, readable, and not excessively transparent.
- No extra accent colors. Use neutral light/dark glass, white/gray text and monochrome SVG icons.
- Keep text legible against varied wallpapers. Use compositor blur behind the glass surface where the compositor supports it; do not simulate glass with a flat opaque gray rectangle.
- Avoid 3D perspective, tilt, rotation, excessive shadows, bouncy animations, and persistent effects that add unnecessary GPU cost.
- Controls should be compact. Prefer icon-only controls when the icon is recognizable; do not add labels under the three greeter power controls.
- No stickers, emoji icons, or decorative "Dynamic Island" clock capsule.

## Top bar

- One continuous horizontal glass surface across the top edge, not multiple detached islands.
- Left region: system indicators such as CPU, RAM (used GiB), GPU and other useful system status.
- Center region: clock/date and a weather cloud icon.
- Clock format must be configurable between 12-hour and 24-hour time.
- Compact date format: time + abbreviated weekday + day of month, e.g. `3:15 Mon 21` (locale-aware weekday abbreviation).
- Cloud icon opens the weather forecast.
- The cloud/calendar hover-and-scroll gesture is not fully specified yet; confirm exact behavior before implementation.
- Right region: network/Wi-Fi, Bluetooth, brightness, audio/volume, notifications and other agreed system status.
- Show the same complete system-only bar on both monitors; each monitor has its own independent workspace state.
- Do not show running application icons or task buttons in the bar. Keep it exclusively for system status and controls.
- All bar surfaces must be per-monitor and adapt to monitor hotplugging.

## Workspaces

- Exactly three persistent workspaces per monitor.
- The page transition moves the entire workspace and its windows horizontally, like a page sliding left/right. It must not be reduced to moving only the indicator.
- The desired transition combines horizontal movement, fade/disappearance and a restrained transient blur.
- The active monitor's workspace direction/state must be independent from other monitors.
- Reproduce the current keyboard shortcuts rather than silently replacing them. Inventory the existing full keybind configuration before changing it.
- Add Super+Left and Super+Right for horizontal workspace navigation on the focused monitor, after checking for existing conflicts.
- The indicator is a separate, clear three-position view for the current monitor; its active position follows the monitor's active workspace.
- Implement and measure the transition using Hyprland's workspace animation API first. Hyprland supports workspace `slidefade`; a transient blur during the transition needs a separate technical prototype and must not be claimed until verified.


## Media controls

- Add a contextual media button immediately beside the volume icon in the top bar.
- Show the button when an MPRIS-compatible application reports an active media session with a track or media item. This includes audio and video players, including supported browser sessions.
- Clicking the button opens a compact mini-player glass popup.
- The mini-player provides track/video title, artist or source when available, album/artwork when available, previous, play/pause, next, and a seek/progress control when the player supports seeking.
- Do not show unsupported controls as active. Respect the player capabilities reported by MPRIS.
- The mini-player follows the shared stable popup behavior: switching content does not move the popup, and clicking outside closes it.
- Use the existing D-Bus MPRIS interfaces; do not add a separate always-running media daemon or polling loop.
- Hide the contextual media button when there is no active media session.

## Control Center

- This means the quick-settings surface, similar in interaction model to Noctalia's Control Center.
- Open with `Super + X`.
- It should provide easy-to-understand controls for Wi-Fi/network, Bluetooth, sound/volume, brightness, notifications and related quick system settings.
- Use a moderately blurred glass surface with enough opacity for readable text. Keep the layout clear and compact rather than cramming many controls together.
- Follow the supplied visual reference's overall layout and information hierarchy; keep only useful controls and remove redundant explanatory text.
- The popup's position is stable. Selecting another section changes only its content; it must not jump to the clicked icon or a different screen corner.
- This surface is separate from the full system settings application; a settings entry may open the full settings UI.

## Weather and calendar

- Clicking the cloud icon opens the weather forecast.
- Hovering the cloud icon and scrolling the mouse wheel toggles between the weather forecast and the calendar.
- The wheel gesture is a two-state toggle: one scroll direction switches to the other view; scrolling again switches back. Do not use wheel scrolling to change calendar months.
- Keep the popup anchored near the clock/weather area and use the same neutral glass material.


## Popup dismissal and focus behavior

- Every transient RubyRice surface must close when the user clicks anywhere outside that surface, including clicks on otherwise empty desktop space or another application.
- This applies to the Control Center (`Super+X`), application launcher (`Super+Space`), weather/calendar popup, notification popup, and other transient panels.
- Clicking inside the active popup must not dismiss it.
- Switching from one section to another within a shared popup must keep the popup open, preserve its exact position and dimensions where possible, and replace only the page content.
- Clicking a different bar trigger while the shared popup is open changes its selected page in place; it must not make the window jump to the trigger's corner.
- Repeatedly pressing the same launcher/control-center shortcut should toggle the corresponding surface closed.
- Outside-click handling must use a reliable Wayland input/focus strategy and must not intercept clicks intended for underlying applications.

## RubyGreeter

- Uses the current wallpaper as the full-screen background.
- No avatar.
- Login form is precisely centered; show the account name and password input, then a compact icon submit control.
- No large greeting-clock capsule at the top.
- Bottom action row consists of exactly three compact monochrome icon-only buttons:
  1. UEFI/firmware setup
  2. Restart
  3. Power off
- No text labels below those icons and no red/destructive color treatment.
- The greeter surface should have the same neutral glass material as the top bar, with moderate blur and enough opacity to read the form.
- Do not enable greetd until greetd IPC authentication, PAM conversation handling, session launch, error handling and TTY recovery are implemented and tested.

## Keyboard shortcuts

- Preserve all existing user keybindings from the current Hyprland configuration.
- Add `Super + X` for the Control Center unless the current full keybind inventory reveals an existing conflict. Resolve conflicts explicitly; never silently drop an existing shortcut.
- Add Super+Space for the application launcher if that is not already the current binding; preserve the user's existing binding if it differs and confirm before changing it.
- Add Super+Left and Super+Right for horizontal, monitor-local workspace navigation through RubyShell's command socket, preserving each monitor's 3-workspace range.
- The installer must back up the user's keybind files before migration and provide rollback.

## Performance and architecture

- Rust is the chosen implementation language for RubyShell and RubyGreeter.
- GTK4 + GTK4 Layer Shell is the current prototype stack. Measure it before committing to the whole app architecture.
- Prefer one long-running RubyShell process with event-driven updates.
- Avoid WebView/Electron/QML engines, unneeded daemons, repeated subprocess polling, unnecessary timers, and eager loading of optional surfaces.
- Measure RSS and PSS for each feature stage; do not promise a memory target before measurement.
- Existing Quickshell remains active until RubyShell has feature parity for the current configuration and has passed side-by-side tests.

## Installation and recovery

- Target a clean CachyOS installation.
- The project must eventually install Hyprland, Rust-built Ruby applications, greetd/greeter and only the necessary runtime services.
- Keep a TTY fallback enabled.
- Do not disable the existing display/login path until the new greeter has been tested on a separate VT and a successful real login/session launch has been verified.
- All configuration changes must be backed up and reversible.
- Do not bundle the user's private wallpaper into the public repository. The installer should let them select/copy a local wallpaper.

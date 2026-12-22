# RubyRice

A lightweight, personal CachyOS + Hyprland desktop built from native Rust applications.

**Repository status: early prototype. It is not yet a complete installer and must not be used to replace the current login/session setup.**

## Goals

- Own the desktop shell instead of depending on Quickshell.
- One small native Rust application for the bar and shell surfaces.
- A separate greeter application using greetd once its authentication flow is implemented and reviewed.
- GTK4 for widgets and GTK4 Layer Shell for Wayland panels.
- Hyprland IPC for monitor/workspace state.
- Existing user wallpapers; no bundled color theme or unrelated accent colors.
- One continuous top bar, with time/date and weather centered.
- Noctalia-style quick settings on Super+X.
- Three persistent workspaces per monitor with a horizontal slide/fade transition.
- Neutral translucent glass, with compositor blur limited to RubyRice surfaces.
- Icon-only system action buttons. No visible text labels under the three greeter power icons.
- No WebView, Electron, embedded browser, or unnecessary background daemon.

## Current components

| Component | State |
|---|---|
| `ruby-ui` | Shared GTK CSS helpers |
| `ruby-shell` | Multi-monitor GTK4 Layer Shell bar with system metrics, workspace IPC, shared quick-settings popover, app launcher command socket, and event-driven MPRIS player |
| `ruby-greeter` | Centered translucent glass-card preview over the current desktop wallpaper; authentication is not connected yet |
| CachyOS bootstrap | Installs build prerequisites only |
| Login/session installer | Not implemented; greetd is deliberately not enabled |

The previews are deliberately non-destructive. The greeter preview disables login and power controls. Do not configure greetd to launch it yet.

## Build on CachyOS

From a clean CachyOS installation with a working network connection:

```bash
git clone https://github.com/b-1-o/Rubyrice.git
cd Rubyrice
bash installer/bootstrap-cachyos.sh
cargo check --workspace
cargo run -p ruby-shell
```

The local command endpoint is created automatically under `$XDG_RUNTIME_DIR/rubyrice/shell.sock`. It accepts `ruby-shell toggle-control-center` and `ruby-shell toggle-launcher` for Hyprland keybindings.

Run each app from its own terminal. The shell stays running after it creates the panel:

```bash
cargo run -p ruby-shell
```

In another terminal, open the greeter preview:

```bash
cargo run -p ruby-greeter
```

Weather uses Open-Meteo and stores the selected city locally in `$XDG_CONFIG_HOME/rubyrice/weather-city` (or `~/.config/rubyrice/weather-city`). The forecast request runs only when the weather page is refreshed. The bar uses the installed GTK4 Layer Shell library. The greeter preview is a small transparent GTK window; it shows the wallpaper already displayed by Hyprland behind the glass surface. For real compositor blur, a narrow Hyprland window rule will be added after the visual prototype is validated.

## System requirements

- CachyOS / Arch Linux
- Hyprland on Wayland
- Rust stable (workspace minimum: Rust 1.93)
- GTK4
- gtk4-layer-shell 1.3 or newer
- `pkgconf`, `base-devel`, and Git

## Important safety / recovery design

The eventual installer must:
1. Back up every file it changes.
2. Keep a TTY login available.
3. Never enable greetd until the RubyGreeter authentication and session-launch flow has passed testing.
4. Never remove the current desktop or display manager automatically.
5. Provide an uninstall/rollback path.
6. Keep wallpaper files user-owned and copy only selected assets to system-readable locations when needed.

## Roadmap

1. Build and measure the minimal native bar.
2. Add monitor-local workspace indicators and Hyprland IPC events.
3. Add system metrics and controls only when needed.
4. Finish RubyGreeter's greetd IPC authentication and safe session launch.
5. Test the greeter in a separate VT while retaining TTY recovery.
6. Add a reversible clean-install profile for CachyOS.

Read [docs/design-spec.md](docs/design-spec.md) for the agreed visual and interaction requirements. [docs/architecture.md](docs/architecture.md) describes the implementation boundaries.

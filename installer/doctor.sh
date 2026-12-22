#!/usr/bin/env bash
# Read-only preflight for RubyRice. This script never enables services or edits files.
set -uo pipefail

errors=0
warnings=0

ok()   { printf '\033[32m[OK]\033[0m %s\n' "$*"; }
warn() { printf '\033[33m[WARN]\033[0m %s\n' "$*"; warnings=$((warnings + 1)); }
fail() { printf '\033[31m[FAIL]\033[0m %s\n' "$*"; errors=$((errors + 1)); }

check_command() {
    local name="$1" required="$2"
    if command -v "$name" >/dev/null 2>&1; then
        ok "$name: $(command -v "$name")"
    elif [[ "$required" == "required" ]]; then
        fail "$name is missing"
    else
        warn "$name is missing; related controls will be unavailable"
    fi
}

check_pkg() {
    local package="$1"
    if pkg-config --exists "$package"; then
        ok "$package $(pkg-config --modversion "$package")"
    else
        fail "$package development files are missing"
    fi
}

echo "========== RubyRice preflight =========="
if [[ -r /etc/os-release ]]; then
    . /etc/os-release
    if [[ "${ID:-}" == "cachyos" || "${ID_LIKE:-}" == *arch* ]]; then
        ok "OS: ${PRETTY_NAME:-Arch-based Linux}"
    else
        warn "OS is not identified as CachyOS/Arch: ${PRETTY_NAME:-unknown}"
    fi
else
    warn "/etc/os-release is unavailable"
fi

echo
echo "========== Build toolchain =========="
check_command rustc required
check_command cargo required
check_command pkg-config required
check_command python3 optional
if command -v pkg-config >/dev/null 2>&1; then
    check_pkg gtk4
    check_pkg gtk4-layer-shell-0
fi

echo
echo "========== Runtime adapters =========="
check_command hyprctl optional
check_command start-hyprland optional
check_command nmcli optional
check_command bluetoothctl optional
check_command wpctl optional
check_command brightnessctl optional
check_command makoctl optional
check_command curl optional
check_command intel_gpu_top optional

echo
echo "========== Hyprland session =========="
if [[ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" && -n "${XDG_RUNTIME_DIR:-}" ]]; then
    socket_dir="$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE"
    [[ -S "$socket_dir/.socket.sock" ]] && ok "Hyprland command socket found" || warn "Hyprland command socket not found"
    [[ -S "$socket_dir/.socket2.sock" ]] && ok "Hyprland event socket found" || warn "Hyprland event socket not found"

    if command -v hyprctl >/dev/null 2>&1; then
        monitors="$(hyprctl -j monitors 2>/dev/null || true)"
        if [[ -n "$monitors" ]] && command -v python3 >/dev/null 2>&1; then
            count="$(python3 -c 'import json,sys; print(len(json.load(sys.stdin)))' <<<"$monitors" 2>/dev/null || echo 0)"
            if [[ "$count" -gt 0 ]]; then
                ok "Hyprland reports $count monitor(s)"
                python3 -c 'import json,sys; [print("  - " + str(m.get("name", "unknown"))) for m in json.load(sys.stdin)]' <<<"$monitors"
                [[ "$count" -ge 2 ]] || warn "Connect the second monitor to validate independent workspaces"
            else
                warn "Could not parse Hyprland monitor list"
            fi
        else
            warn "hyprctl monitor query unavailable"
        fi
    fi
else
    warn "Not running inside a Hyprland session; compositor checks were skipped"
fi

echo
echo "========== Built applications =========="
for binary in ruby-shell ruby-greeter; do
    if [[ -x "$HOME/.local/bin/$binary" ]]; then
        ok "$HOME/.local/bin/$binary"
    elif [[ -x "target/release/$binary" ]]; then
        ok "target/release/$binary"
    else
        warn "$binary has not been built/installed yet"
    fi
done

echo
echo "========== Wallpaper and login safety =========="
wallpaper="${RUBYRICE_WALLPAPER:-/usr/share/backgrounds/ruby-rice-login.jpg}"
if [[ -r "$wallpaper" ]]; then
    ok "Greeter wallpaper readable: $wallpaper"
else
    warn "Greeter wallpaper not found/readable: $wallpaper"
fi

if systemctl is-enabled greetd.service >/dev/null 2>&1; then
    warn "greetd is enabled. RubyGreeter still requires a real VT/PAM test before relying on it."
else
    ok "greetd is not enabled; the current login path has not been changed"
fi

if systemctl is-enabled getty@tty3.service >/dev/null 2>&1; then
    ok "TTY3 fallback is enabled"
else
    warn "TTY3 fallback is not enabled; keep another recovery login available before changing greetd"
fi

if [[ "${1:-}" == "--tests" ]]; then
    echo
    echo "========== Cargo checks =========="
    if cargo check --workspace; then ok "cargo check"; else fail "cargo check failed"; fi
    if cargo test --workspace; then ok "cargo test"; else fail "cargo test failed"; fi
fi

echo
printf 'Summary: %d error(s), %d warning(s)\n' "$errors" "$warnings"
(( errors == 0 ))

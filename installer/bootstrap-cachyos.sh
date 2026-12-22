#!/usr/bin/env bash
set -Eeuo pipefail

if [[ ! -r /etc/os-release ]]; then
    echo "Cannot identify the operating system." >&2
    exit 1
fi

# shellcheck disable=SC1091
source /etc/os-release

if [[ "${ID:-}" != "cachyos" && " ${ID_LIKE:-} " != *" arch "* ]]; then
    echo "RubyRice bootstrap currently targets CachyOS / Arch Linux." >&2
    exit 1
fi

if ! command -v pacman >/dev/null 2>&1; then
    echo "pacman was not found." >&2
    exit 1
fi

sudo pacman -Syu --needed \
    base-devel \
    git \
    pkgconf \
    rustup \
    gtk4 \
    gtk4-layer-shell \
    networkmanager \
    bluez \
    bluez-utils \
    intel-gpu-tools \
    pipewire \
    pipewire-audio \
    pipewire-pulse \
    wireplumber \
    brightnessctl \
    mako \
    curl \
    adwaita-icon-theme \
    papirus-icon-theme

if ! command -v rustup >/dev/null 2>&1; then
    echo "rustup installation did not complete." >&2
    exit 1
fi

rustup toolchain install stable
rustup default stable
rustup component add rustfmt clippy

# rust-analyzer is an editor tool, not required to build RubyRice.
rustup component add rust-analyzer || {
    echo "Note: rust-analyzer component is unavailable for this toolchain; builds do not require it."
}

echo
echo "RubyRice build dependencies are ready."
echo "Open a new shell or ensure ~/.cargo/bin is on PATH."
echo "Runtime adapters installed: NetworkManager, BlueZ, PipeWire, brightnessctl, Mako and intel_gpu_top (when permissions allow)."
echo "Services are NOT enabled or disabled by this script."
echo "This script does NOT change Hyprland, greetd, getty, or the display manager."

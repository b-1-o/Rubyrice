# Hyprland integration

This directory will hold the minimal RubyRice Hyprland configuration fragments.

Nothing here is installed or sourced automatically yet.

The first RubyShell prototype uses the GTK4 Layer Shell namespace:

```text
ruby-shell-bar
```

After the bar is visually and functionally validated, add a narrow Hyprland rule for this namespace to provide compositor-side blur. Do not enable a global blur rule just for RubyRice.

Monitor names and positions must be detected or configured explicitly; do not hard-code the current laptop's `HDMI-A-1` and `eDP-1` names into the reusable installer.

# Hyprland integration

This directory contains optional compositor fragments. Nothing is installed or sourced automatically.

## Stock Hyprland

\`rubyrice-hyprland.conf\` contains only a targeted Layer Shell blur rule for the \`ruby-shell-bar\` namespace. Merge it into a stock Hyprland configuration manually after checking for existing rules.

Hyprland's native workspace \`slidefade\` animation is configured in the user's existing animation settings. The transient blur synchronized to a workspace transition is not implemented.

## 43PR Lua-style configuration

\`rubyrice-hyprland.lua\` and \`keybinds.lua.example\` use the custom \`hl\` helper API from the 43PR Lua-style dotfiles. They are **not stock Hyprland Lua APIs** and must only be loaded in a configuration that provides \`hl\`, \`mainMod\`, and \`bind()\`.

The Lua fragment currently assumes the two-output arrangement used by the target laptop:
- internal eDP/LVDS output: workspaces 4–6
- external output: workspaces 1–3

It configures persistent workspaces, native \`slidefade\`, and targeted blur rules for RubyRice surfaces. The mapping does not uniquely assign multiple external monitors.

## Keybindings

The example adds:
- Super+Left / Super+Right: previous/next of the focused output's 3 workspaces
- Super+X: Control Center
- Super+Space: application launcher

Do not copy the fragment over an existing keybind file. Inventory the entire current configuration, resolve conflicts, back it up and merge only the non-conflicting bindings.

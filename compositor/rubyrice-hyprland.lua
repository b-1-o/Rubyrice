-- RubyRice Hyprland integration fragment for the 43PR Lua-style config.
-- Source this AFTER the existing look.lua and keybinds.lua helpers are loaded.
-- Keep all existing user mappings; these are additive only.

-- The whole Hyprland workspace (including its windows) moves horizontally
-- and fades. The requested transient blur during the transition is a separate
-- compositor experiment and is not simulated by moving the workspace dots.
hl.animation({
    leaf = "workspaces",
    enabled = true,
    speed = 6,
    bezier = "default",
    style = "slidefade",
})

-- Three-finger horizontal trackpad swipe uses Hyprland's native workspace
-- transition. Hyprland monitor-relative workspace mode keeps each display
-- on its own configured workspace set.
hl.gesture({
    fingers = 3,
    direction = "horizontal",
    action = "workspace",
})

-- One neutral frosted surface per monitor; the namespace is set by RubyShell.
-- The plain Hyprland config equivalent is in rubyrice-hyprland.conf.

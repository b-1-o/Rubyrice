-- RubyRice monitor/workspace, animation and layer-surface integration.
-- Load this AFTER require("monitors") so it overrides the generic 43PR
-- workspace rules with the stable RubyRice three-workspaces-per-output map.

local function configure_rubyrice_workspaces(monitor)
    if monitor == nil or monitor.name == nil then
        return
    end

    local connector = tostring(monitor.name)
    local lower = string.lower(connector)
    local first_workspace = 1

    -- Internal laptop panels own 4-6; the external display owns 1-3.
    -- This keeps the mapping stable when a dock is disconnected.
    if string.match(lower, "^edp") or string.match(lower, "^lvds") then
        first_workspace = 4
    end

    for index = 0, 2 do
        local workspace_id = first_workspace + index
        hl.workspace_rule({
            workspace = tostring(workspace_id),
            monitor = connector,
            persistent = true,
            default = (index == 0),
        })
    end
end

for _, monitor in ipairs(hl.get_monitors()) do
    configure_rubyrice_workspaces(monitor)
end

-- Reassign the workspace set when a dock/display is attached later.
hl.on("monitor.added", configure_rubyrice_workspaces)

-- Move the complete workspace and its windows horizontally with a fade.
hl.animation({
    leaf = "workspaces",
    enabled = true,
    speed = 6,
    bezier = "default",
    style = "slidefade",
})

-- Native three-finger horizontal swipe; Hyprland moves the real workspace.
hl.gesture({
    fingers = 3,
    direction = "horizontal",
    action = "workspace",
})

-- Blur only RubyRice surfaces, never enable a global blur rule.
hl.layer_rule({
    match = { namespace = "^ruby-shell-bar$" },
    blur = true,
    blur_popups = true,
    ignore_alpha = 0.18,
})

hl.layer_rule({
    match = { namespace = "^ruby-greeter-card$" },
    blur = true,
    blur_popups = true,
    ignore_alpha = 0.12,
})

hl.layer_rule({
    match = { namespace = "^ruby-greeter-actions$" },
    blur = true,
    ignore_alpha = 0.12,
})

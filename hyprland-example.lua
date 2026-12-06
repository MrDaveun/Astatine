-- Astatine — Hyprland Lua example configuration (Hyprland 0.55+)
-- Add these lines to your ~/.config/hypr/hyprland.lua

-- Autostart Astatine when Hyprland launches (replace with your actual path)
hl.on("hyprland.start", function()
    hl.exec_cmd("/path/to/astatine")
end)

-- Blur rules for the "astatine" layer-shell namespace.
-- Syntax may vary by Hyprland version — check your version!
hl.layer_rule({
    match = { namespace = "astatine" },
    blur = true,
    ignore_alpha = 0.3,
})

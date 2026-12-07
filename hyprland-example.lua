-- Astatine — Hyprland Lua example configuration (Hyprland 0.55+)
-- Add these lines to your ~/.config/hypr/hyprland.lua
-- Bar appearance and modules are configured in ~/.config/astatine/config.toml
-- (see config.example.toml in this repository).

-- 1. Autostart Astatine when Hyprland launches (replace with your actual binary path)
hl.on("hyprland.start", function()
    hl.exec_cmd("/path/to/astatine")
end)

-- 2. Backdrop blur rules for the "astatine" wlr-layer-shell namespace.
--    `ignore_alpha = 0.25` keeps transparent areas around the floating bar
--    and the expanded rectangular music card crisp and unblurred.
hl.layer_rule({
    match = { namespace = "^astatine$" },
    blur = true,
    ignore_alpha = 0.25,
    no_anim = true,
})

-- 3. Optional frosted-glass blur tuning:
-- hl.config({
--     decoration = {
--         blur = {
--             enabled = true,
--             size = 6,
--             passes = 3,
--             new_optimizations = true,
--             ignore_opacity = true,
--         },
--     },
-- })

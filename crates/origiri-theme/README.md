# origiri-theme

Origiri's theme, as pure Rust with no UI-toolkit dependency:

- `ThemeSettings` -- what the user chooses, on three independent axes: the
  look (a scheme, Material, or Native: the platform's own look), the mode
  (Light, Dark, System) and the accent (the look's own, the system's, or a
  custom color), plus shape overrides, window material, motion and UI scale.
  Plain data; an app that remembers the user's choice stores the axes itself.
- `Environment` -- where the app runs: the platform, what the system reports
  (`SystemAppearance`: color scheme, accent, desktop palette) and which
  window materials can be shown. Plain data, built by hand in tests.
- `resolve(&ThemeSettings, &Environment) -> ResolvedTheme` -- concrete
  color, shape, spacing and animation tokens, the resolved mode and the
  window material shown. Push `ResolvedTheme::presented()` onto the `Tokens`
  global from `origiri`'s `ui/tokens.slint`.
- `palette::presets::SCHEMES` -- the scheme catalogue. Each scheme declares
  its variant for each mode, its shape and its preferred window material.
- `system` (feature `system`) -- reads and watches the user's appearance
  preferences from the OS.

The design is in `tmtroot/spec/theme/settings.tmt` and
`tmtroot/spec/theme/system.tmt`.

## Color scheme credits

Every editor color scheme in `presets::SCHEMES` besides Origiri's own is
ported from a third-party project's published palette. Only the numeric
color values were used (no source code); each is cited in its
`palette/presets/*.rs` file alongside the exact source it came from.
Credited here per each project's license terms:

| Scheme | Project | License |
| --- | --- | --- |
| TokyoNight | [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim) | Apache License 2.0 |
| Catppuccin | [catppuccin/catppuccin](https://github.com/catppuccin/catppuccin) | MIT License |
| Flexoki | [kepano/flexoki](https://github.com/kepano/flexoki) ([stephango.com/flexoki](https://stephango.com/flexoki)) | MIT License |
| Blender | [Blender](https://www.blender.org) | GPL-2.0-or-later |

The platform schemes (Fluent, Cupertino) use the platforms' system colors
as they render; each file names the system color every role is taken from.

# origiri-appearance

Keeps an app's Slint windows showing its resolved theme: the one
implementation of what every origiri app needs between `origiri-theme` (pure
resolution, no UI toolkit) and its windows.

- `bind_tokens!(pub Theme = Tokens)` -- binds to the app's generated `Tokens`
  global; one binding serves every window.
- `Appearance<Theme>` -- the theme state: `new` / `manual`, `attach` each
  window, `set_settings`, `set_adjust`, `system_changed`, `resolved`. Every
  change resolves once and pushes to every attached window.
- Feature `system` -- detects the OS's appearance preferences and follows
  them exactly while the theme depends on them (mode or accent set to System,
  the Native look, or a window material shown).
- Feature `winit` -- `window_attributes` (the winit window-attributes hook)
  and the window materials drawn behind each attached window. The app picks
  the Slint renderer.
- `named_tokens` -- the resolved tokens by Slint name, for specimen runs.

The design is in `tmtroot/spec/appearance/appearance.tmt`.

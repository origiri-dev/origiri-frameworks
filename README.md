<!-- Generated from tmtroot/readme.tmt. Edit that, then `tomet-convert .`. -->

# Origiri Frameworks

Modular UI framework and component library built on Rust and Slint.

## Overview

Origiri Frameworks provides a composable, high-performance UI foundation designed for desktop applications, featuring headless window/pane management, comprehensive design token theming, and Vulkan-accelerated rendering.

## Crates

- **crates/origiri**: Reusable Slint UI widgets, layouts, panels, menus, and dialogs.
- **crates/origiri-build**: Build script helper for configuring Slint compilation and `@origiri` resource paths.
- **crates/origiri-mobile**: Touch-first Slint widgets, icons, and tokens for mobile apps -- `.slint` source only, no consumer in this repo yet.
- **crates/origiri-handles**: What is taken by its edges, corners and handles: hit tests and what a drag does, for a box on a canvas that may be turned and for the rectangle of a window.
- **crates/origiri-panes**: Headless workspace layout engine supporting nested splits, tabs, panes that fold to their bar, floating windows, and drag-and-drop docking geometry.
- **crates/origiri-workspace**: Connects an app's Slint windows to `origiri-panes`: draws the panes with `PaneHost`, applies what the user does, saves the layout, and opens windows for panes moved out of the main one, which share its state.
- **crates/origiri-theme**: Design tokens, color palettes, and theme mode resolvers.
- **crates/origiri-hyohon**: Storybook-style specimen runner for Slint: runs every observation (overflow, determinism, compiler diagnostics, accessibility, hit-target size, visible focus, presses reaching their target, sharp borders, declared vertical centering, containment and layout-neutral args, pixel and layout goldens with focus order, coverage, interpreter/compiled parity) over every specimen under every condition (theme, scale factor, edge-case args, hover/pressed/focus probes, per-specimen widths and key sequences), with a ratcheting baseline and declared exemptions for design choices. Specimens live in `crates/origiri/specimens/` and `crates/origiri-mobile/specimens/`; specimen files run in parallel.
- **crates/origiri-hyohon-lint**: Source-level companion to `origiri-hyohon`: lints `.slint` files on Slint's own syntax tree (design-token use, whole and rounded pixels, layout and text-fit rules, with `// lint-allow: <reason>` suppressions) and lists the components a library exports; the only crate that touches Slint's internal compiler.
- **crates/origiri-config**: Application settings, session state, and vault workspace persistence.
- **crates/origiri-viewport**: Hardware-accelerated offscreen Vulkan context and image rendering bridge for Slint viewports.
- **views/richtext-flow**: Pure-Rust document model (blocks of styled text runs and atomic embedded elements) and line-breaking engine for mixed text + element content.
- **views/richtext**: `FlowView` Slint component embedding real widgets per element via `ComponentFactory`; ships `.slint` source only (see its README for why).
- **views/settings**: Parts of a settings screen (sections, search, rows, look and accent pickers) and the chosen theme in a form to store.
- **views/explorer**: File picker (an OS open / save dialog replacement): a headless model (`FilePicker`: open file / open files / pick folder / save, extension filters, folder tree, history, multi-select, overwrite confirmation) and the `FilePickerView` Slint component (folder tree + breadcrumb and listing).
- **views/installer**: Package-independent desktop installer wizard: declarative `InstallerSpec` (DAG component dependencies, collapsible groups, multi-location user data, running-process guard), exhaustive typed `Catalog` translations, headless `Session` / `ViewModel`, cross-platform `PreviewBackend`, and `InstallerView` Slint pages.
- **views/installer-msi**: Windows Installer (MSI) backend for `origiri-installer`: `Plan` to MSI property translation, External UI progress parser, elevated `--msi-worker` over Named Pipes, `MsiQueryFeatureStateW` detection, Restart Manager graceful app shutdown, and `KnownFolder` resolution.

### Gallery

- **origiri-gallery**: Interactive component gallery showcasing all widgets, pane configurations, and viewport renderers.

## Building and Running

### Prerequisites

- Rust stable (2024 edition)
- Wayland / X11 graphics libraries (Vulkan loader, libxkbcommon, fontconfig)
- Or use Nix: `nix develop`

### Run Gallery

```bash
cargo run -p origiri-gallery
```

### Run Tests

```bash
cargo test --workspace
```


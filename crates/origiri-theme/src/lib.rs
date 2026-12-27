//! Origiri's theme: what the user chooses ([`ThemeSettings`]: a look and an
//! accent), the facts about where the app runs
//! ([`Environment`]), and the design tokens resolved from both
//! ([`resolve`] → [`ResolvedTheme`]).
//!
//! Pure Rust with no UI-toolkit dependency and no I/O: resolution always
//! gives the same tokens for the same inputs. The `system` feature adds
//! [`system`], which reads the user's appearance preferences from the OS
//! (a registry read on Windows, a D-Bus portal call and `kdeglobals` on
//! Linux, a shell-out on macOS) and watches them. With the feature off none
//! of that platform code is compiled and none of its dependencies are
//! pulled in.

pub mod environment;
pub mod palette;
pub mod settings;
mod tokens;

#[cfg(feature = "system")]
pub mod system;

pub use environment::{
    ColorScheme, DesktopPalette, Environment, MaterialSupport, Platform, SystemAppearance,
    WindowMaterial,
};
pub use palette::material::{MaterialLook, MaterialSpecVersion, MaterialVariant};
pub use settings::{
    Accent, AnimationSpeed, BorderWidth, Coloring, CornerRadius, Look, MaterialChoice,
    ThemeSettings,
};
pub use tokens::{
    AnimationTokens, ColorTokens, GroundTokens, HandleReach, HandleTokens, MarchingAntsTokens,
    ResolvedTheme, Rgba, ShapeTokens, SpacingTokens, resolve,
};

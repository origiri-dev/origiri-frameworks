use crate::environment::DesktopPalette;

/// This target's desktop publishes no full palette; only the color scheme
/// and accent are read.
pub(crate) fn detect() -> Option<DesktopPalette> {
    None
}

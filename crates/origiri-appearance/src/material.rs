//! Window materials (feature `winit`): transparent winit windows where the
//! OS can draw a material, and the material each attached window shows.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

use origiri_theme::{MaterialSupport, ResolvedTheme, WindowMaterial};
use origiri_windows::backdrop::{self, Backdrop};
use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;
use slint::winit_030::winit::window::WindowAttributes;

/// Set once a window was created transparent by [`window_attributes`].
static TRANSPARENT_WINDOWS: AtomicBool = AtomicBool::new(false);

/// The winit window-attributes hook (`BackendSelector::
/// with_winit_window_attributes_hook`): creates windows transparent where
/// the OS can draw a material behind them. Materials are offered to the
/// theme only for windows created this way.
pub fn window_attributes(attributes: WindowAttributes) -> WindowAttributes {
    if backdrop::is_supported() {
        TRANSPARENT_WINDOWS.store(true, Ordering::Relaxed);
        attributes.with_transparent(true)
    } else {
        attributes
    }
}

/// The materials the app's windows can show.
pub(crate) fn support() -> MaterialSupport {
    if TRANSPARENT_WINDOWS.load(Ordering::Relaxed) && backdrop::is_supported() {
        MaterialSupport::ALL
    } else {
        MaterialSupport::NONE
    }
}

/// The material state last sent to one window: `(material, dark)`.
#[derive(Default)]
pub(crate) struct Shown(Cell<Option<(Option<WindowMaterial>, bool)>>);

impl Shown {
    /// Shows `theme`'s material on the component's window, retinted for its
    /// mode, or clears the one shown before; nothing when unchanged.
    pub(crate) fn update<C: ComponentHandle + 'static>(
        &self,
        component: &slint::Weak<C>,
        theme: &ResolvedTheme,
    ) {
        let want = (theme.window_material, theme.color_scheme.is_dark());
        let last = self.0.get();
        if last == Some(want) || (last.is_none() && want.0.is_none()) {
            return;
        }
        self.0.set(Some(want));
        let component = component.clone();
        let spawned = slint::spawn_local(async move {
            let Some(component) = component.upgrade() else {
                return;
            };
            let window = match component.window().winit_window().await {
                Ok(window) => window,
                Err(err) => {
                    eprintln!("origiri-appearance: window material: no native window: {err}");
                    return;
                }
            };
            let (material, dark) = want;
            let result = match material {
                Some(material) => backdrop::apply(&*window, backdrop_of(material), dark),
                None => backdrop::clear(&*window),
            };
            if let Err(err) = result {
                eprintln!("origiri-appearance: window material: {err}");
            }
        });
        if let Err(err) = spawned {
            eprintln!("origiri-appearance: window material: {err}");
        }
    }
}

fn backdrop_of(material: WindowMaterial) -> Backdrop {
    match material {
        WindowMaterial::Mica => Backdrop::Mica,
        WindowMaterial::MicaAlt => Backdrop::MicaAlt,
        WindowMaterial::Acrylic => Backdrop::Acrylic,
    }
}

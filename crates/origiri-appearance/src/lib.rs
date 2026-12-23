//! Keeps an app's Slint windows showing its resolved theme: pushes the
//! tokens into the app's `Tokens` global, follows the system while the
//! theme depends on it, and shows the window material the theme resolved.
//!
//! The one implementation of what every origiri app needs between
//! `origiri-theme` (pure resolution, no UI toolkit) and its windows. Design:
//! `tmtroot/spec/appearance/appearance.tmt`.
//!
//! ```ignore
//! origiri_appearance::bind_tokens!(Theme = Tokens);
//!
//! let appearance = Appearance::<Theme>::new(settings);
//! appearance.attach(&main_window);
//! appearance.set_settings(new_settings);
//! ```
//!
//! Features: `system` detects and follows the OS's appearance preferences;
//! `winit` adds [`window_attributes`] and shows window materials.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;

use origiri_theme::{
    Accent, ColorTokens, Environment, Look, MaterialSupport, Mode, Platform, ResolvedTheme,
    SystemAppearance, ThemeSettings,
};
use slint::ComponentHandle;

#[cfg(feature = "system")]
mod follow;
#[cfg(feature = "winit")]
mod material;
mod named;

#[cfg(feature = "winit")]
pub use material::window_attributes;
pub use named::{NamedToken, named_tokens};

#[doc(hidden)]
pub mod __private {
    pub use origiri;
    pub use origiri_theme;
    pub use slint;
}

/// Pushes a resolved theme onto a component's `Tokens` global. Implemented
/// by [`bind_tokens!`] for every component the app's `Tokens` is a global of.
pub trait TokenBinding<C> {
    fn push(component: &C, theme: &ResolvedTheme);
}

/// Declares `$binding`, the binding of [`Appearance`] to this app's
/// generated `Tokens` global. `Tokens` exists only inside the app's own
/// Slint compile, so the binding is generated there:
///
/// ```ignore
/// origiri_appearance::bind_tokens!(pub Theme = Tokens);
/// let appearance = origiri_appearance::Appearance::<Theme>::new(settings);
/// ```
#[macro_export]
macro_rules! bind_tokens {
    ($vis:vis $binding:ident = $tokens:ident) => {
        /// Binds `origiri-appearance` to this app's `Tokens` global.
        $vis struct $binding;

        impl<C> $crate::TokenBinding<C> for $binding
        where
            C: $crate::__private::slint::ComponentHandle,
            for<'a> $tokens<'a>: $crate::__private::slint::Global<'a, C>,
        {
            fn push(component: &C, theme: &$crate::__private::origiri_theme::ResolvedTheme) {
                let tokens =
                    <C as $crate::__private::slint::ComponentHandle>::global::<$tokens<'_>>(
                        component,
                    );
                let color = |rgba: $crate::__private::origiri_theme::Rgba| {
                    $crate::__private::slint::Color::from_argb_u8(rgba.a, rgba.r, rgba.g, rgba.b)
                };
                $crate::__private::origiri::push_color_tokens!(&tokens, theme.presented(), color);
                $crate::__private::origiri::push_scalar_tokens!(&tokens, theme);
            }
        }
    };
}

/// An app's theme, kept on its attached windows. Lives on the UI thread;
/// clones share the same state.
pub struct Appearance<B> {
    inner: Rc<Inner<B>>,
}

impl<B> Clone for Appearance<B> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

/// Adjusts solid colors after resolution ([`Appearance::set_adjust`]).
type Adjust = Box<dyn Fn(&mut ColorTokens)>;

/// Pushes a theme to one attached window; false once the window is gone.
type WindowPush = Box<dyn Fn(&ResolvedTheme) -> bool>;

struct Inner<B> {
    settings: RefCell<ThemeSettings>,
    system: Cell<SystemAppearance>,
    adjust: RefCell<Option<Adjust>>,
    windows: RefCell<Vec<WindowPush>>,
    resolved: Cell<ResolvedTheme>,
    #[cfg(feature = "system")]
    follow: follow::Follow,
    _binding: PhantomData<B>,
}

impl<B: 'static> Appearance<B> {
    /// Detects the system (feature `system`), resolves `settings`, and
    /// follows the system from then on exactly while the result depends on
    /// it.
    pub fn new(settings: ThemeSettings) -> Self {
        Self::build(settings, true)
    }

    /// Like [`new`](Self::new), but never watches the system: for a Slint
    /// platform without an event-loop proxy, whose app reports changes
    /// itself with [`system_changed`](Self::system_changed).
    pub fn manual(settings: ThemeSettings) -> Self {
        Self::build(settings, false)
    }

    fn build(settings: ThemeSettings, follows_system: bool) -> Self {
        #[cfg(feature = "system")]
        let system = origiri_theme::system::detect();
        #[cfg(not(feature = "system"))]
        let system = SystemAppearance::default();
        #[cfg(not(feature = "system"))]
        let _ = follows_system;

        let env = environment(system);
        let inner = Rc::new(Inner {
            resolved: Cell::new(origiri_theme::resolve(&settings, &env)),
            settings: RefCell::new(settings),
            system: Cell::new(system),
            adjust: RefCell::new(None),
            windows: RefCell::new(Vec::new()),
            #[cfg(feature = "system")]
            follow: follow::Follow::new(follows_system),
            _binding: PhantomData,
        });
        let appearance = Self { inner };
        #[cfg(feature = "system")]
        appearance.inner.follow.register(&appearance.inner);
        appearance.update();
        appearance
    }

    /// Shows the theme on `component`'s window from now on, for as long as
    /// the component lives. Every window has its own `Tokens` instance, so
    /// attach each one (main window, floating windows, separate dialogs).
    pub fn attach<C>(&self, component: &C)
    where
        C: ComponentHandle + 'static,
        B: TokenBinding<C>,
    {
        let weak = component.as_weak();
        #[cfg(feature = "winit")]
        let shown = material::Shown::default();
        let push = move |theme: &ResolvedTheme| match weak.upgrade() {
            Some(component) => {
                B::push(&component, theme);
                #[cfg(feature = "winit")]
                shown.update(&weak, theme);
                true
            }
            None => false,
        };
        push(&self.inner.resolved.get());
        self.inner.windows.borrow_mut().push(Box::new(push));
    }

    /// What the user chose.
    pub fn settings(&self) -> ThemeSettings {
        self.inner.settings.borrow().clone()
    }

    /// Replaces what the user chose and shows the result.
    pub fn set_settings(&self, settings: ThemeSettings) {
        *self.inner.settings.borrow_mut() = settings;
        self.update();
    }

    /// Adjusts the solid colors after every resolution, before they are
    /// presented over a window material (contrast adjustments, say).
    pub fn set_adjust(&self, adjust: impl Fn(&mut ColorTokens) + 'static) {
        *self.inner.adjust.borrow_mut() = Some(Box::new(adjust));
        self.update();
    }

    /// What the system reports now.
    pub fn system(&self) -> SystemAppearance {
        self.inner.system.get()
    }

    /// Reports a new system snapshot. An `Appearance` made with
    /// [`new`](Self::new) calls this itself; one made with
    /// [`manual`](Self::manual) relies on the app to.
    pub fn system_changed(&self, system: SystemAppearance) {
        self.inner.system_changed(system);
    }

    /// The theme on show.
    pub fn resolved(&self) -> ResolvedTheme {
        self.inner.resolved.get()
    }

    fn update(&self) {
        self.inner.update();
    }
}

impl<B> Inner<B> {
    fn system_changed(&self, system: SystemAppearance) {
        if self.system.get() != system {
            self.system.set(system);
            self.update();
        }
    }

    /// The one path every change runs: resolve, adjust, push to every
    /// window (with its material), then follow the system iff needed.
    fn update(&self) {
        let mut theme =
            origiri_theme::resolve(&self.settings.borrow(), &environment(self.system.get()));
        if let Some(adjust) = &*self.adjust.borrow() {
            adjust(&mut theme.colors);
        }
        self.resolved.set(theme);
        self.windows.borrow_mut().retain(|push| push(&theme));
        #[cfg(feature = "system")]
        self.follow
            .sync(depends_on_system(&self.settings.borrow(), &theme));
    }
}

#[cfg(feature = "system")]
impl<B> follow::Follower for Inner<B> {
    fn system_changed(&self, system: SystemAppearance) {
        Inner::system_changed(self, system);
    }
}

/// Where the app runs, given what the system reports.
fn environment(system: SystemAppearance) -> Environment {
    Environment {
        platform: Platform::current(),
        system,
        materials: materials(),
    }
}

fn materials() -> MaterialSupport {
    #[cfg(feature = "winit")]
    return material::support();
    #[cfg(not(feature = "winit"))]
    MaterialSupport::NONE
}

/// Whether `theme` changes when the system does: the settings read it, or a
/// window material is shown (its own tint follows the OS by itself).
#[cfg_attr(not(feature = "system"), allow(dead_code))]
fn depends_on_system(settings: &ThemeSettings, theme: &ResolvedTheme) -> bool {
    settings.mode == Mode::System
        || settings.accent == Accent::System
        || settings.look == Look::Native
        || theme.window_material.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use origiri_theme::{Environment, MaterialChoice, WindowMaterial};

    fn settings(mode: Mode, accent: Accent, look: Look) -> ThemeSettings {
        ThemeSettings {
            look,
            mode,
            accent,
            window_material: MaterialChoice::None,
            ..ThemeSettings::default()
        }
    }

    #[test]
    fn a_theme_depends_on_the_system_exactly_when_it_reads_it() {
        let origiri = Look::scheme(origiri_theme::palette::presets::ORIGIRI);
        let resolve = |s: &ThemeSettings| origiri_theme::resolve(s, &Environment::default());

        let fixed = settings(Mode::Dark, Accent::Look, origiri.clone());
        assert!(!depends_on_system(&fixed, &resolve(&fixed)));

        for s in [
            settings(Mode::System, Accent::Look, origiri.clone()),
            settings(Mode::Dark, Accent::System, origiri.clone()),
            settings(Mode::Dark, Accent::Look, Look::Native),
        ] {
            assert!(depends_on_system(&s, &resolve(&s)), "{s:?}");
        }

        let mut shown = resolve(&fixed);
        shown.window_material = Some(WindowMaterial::Mica);
        assert!(
            depends_on_system(&fixed, &shown),
            "a shown material follows the OS"
        );
    }
}

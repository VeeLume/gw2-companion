//! Motion: short, functional, never a delay.
//!
//! Only things that appear or leave move, briefly and easing out; content is usable the
//! moment it starts to appear, and data and selection never animate. Durations and the
//! easing are these tokens, never a view's own numbers. With Windows' "Animation
//! effects" off there is no motion: every duration is zero, and GPUI's `reduce_motion`
//! is set, so its own animations (the spinner, gpui-component's) stop too.
//!
//! The kit reads the setting at [`crate::init`] and again whenever a window from
//! [`crate::dev::open_window`] is activated (GPUI 0.3 passes `WM_SETTINGCHANGE` for it
//! to no one); [`refresh`] reads it on demand.

use std::time::Duration;

use crate::gpui::{App, Global};

/// Menus and popovers.
pub const MENU: Duration = Duration::from_millis(120);
/// Toasts.
pub const TOAST: Duration = Duration::from_millis(150);
/// Panes and dialogs.
pub const PANE: Duration = Duration::from_millis(180);

/// The kit's easing: a cubic ease-out, quick to start, settling gently. Usable as
/// GPUI's `Animation::with_easing(motion::ease_out)`.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// Whether the app may move things, and the durations that follow from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Motion {
    pub enabled: bool,
}

impl Global for Motion {}

impl Motion {
    /// `duration` when motion is on, zero when it is off.
    pub fn duration(self, duration: Duration) -> Duration {
        if self.enabled {
            duration
        } else {
            Duration::ZERO
        }
    }
    pub fn menu(self) -> Duration {
        self.duration(MENU)
    }
    pub fn toast(self) -> Duration {
        self.duration(TOAST)
    }
    pub fn pane(self) -> Duration {
        self.duration(PANE)
    }
}

/// The current motion setting; motion is on until [`crate::init`] has read the system's.
pub fn motion(cx: &App) -> Motion {
    cx.try_global::<Motion>()
        .copied()
        .unwrap_or(Motion { enabled: true })
}

/// Read the system setting again and apply it.
pub fn refresh(cx: &mut App) {
    set_enabled(system_animations_enabled(), cx);
}

/// Turn motion on or off for the whole app (also what [`refresh`] does with the
/// system's setting). Redraws the windows when it changes.
pub fn set_enabled(enabled: bool, cx: &mut App) {
    if cx.try_global::<Motion>().map(|m| m.enabled) != Some(enabled) {
        tracing::debug!(enabled, "motion");
        cx.set_global(Motion { enabled });
    }
    // GPUI's own switch, which its animations and gpui-component's read; it redraws
    // the windows when it changes.
    cx.set_reduce_motion(!enabled);
}

/// Windows' "Animation effects" (Settings, Accessibility, Visual effects):
/// `SPI_GETCLIENTAREAANIMATION`. On if it cannot be read.
#[cfg(windows)]
pub fn system_animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows::core::BOOL;
    let mut enabled = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer it is given.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    match read {
        Ok(()) => enabled.as_bool(),
        Err(error) => {
            tracing::warn!("could not read the animation setting: {error}");
            true
        }
    }
}

/// Elsewhere there is no setting the kit reads yet: motion is on.
#[cfg(not(windows))]
pub fn system_animations_enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpui::{self, TestAppContext};

    #[test]
    fn durations_are_short_and_ordered() {
        assert!(MENU < TOAST && TOAST < PANE);
        assert!(PANE <= Duration::from_millis(200));
        let on = Motion { enabled: true };
        assert_eq!(on.menu(), MENU);
        assert_eq!(on.pane(), PANE);
    }

    #[test]
    fn no_motion_means_no_duration() {
        let off = Motion { enabled: false };
        assert_eq!(off.menu(), Duration::ZERO);
        assert_eq!(off.toast(), Duration::ZERO);
        assert_eq!(off.pane(), Duration::ZERO);
    }

    #[test]
    fn ease_out_starts_fast_and_ends_at_one() {
        assert_eq!(ease_out(0.), 0.);
        assert_eq!(ease_out(1.), 1.);
        assert!(ease_out(0.5) > 0.5, "ease-out is past halfway at half time");
        assert_eq!(ease_out(2.), 1.);
    }

    #[test]
    fn the_system_setting_reads() {
        // Whatever this machine says; it must not panic or fail.
        let _ = system_animations_enabled();
    }

    #[gpui::test]
    fn turning_motion_off_reduces_gpui_motion(cx: &mut TestAppContext) {
        cx.update(|cx| {
            set_enabled(false, cx);
            assert!(!motion(cx).enabled);
            assert!(cx.reduce_motion());
            assert_eq!(motion(cx).pane(), Duration::ZERO);
            set_enabled(true, cx);
            assert!(motion(cx).enabled);
            assert!(!cx.reduce_motion());
        });
    }
}

//! Native macOS behaviour for the window areas the app draws as its title bar.
//!
//! The window uses a transparent, full-size title bar, so clicks in the top strip reach
//! egui instead of AppKit. A double-click there must still do what System Settings → Desktop
//! & Dock → "Double-click a window's title bar to" says: Zoom, Fill, Minimize or nothing.
//!
//! Zoom and Fill resize the window ourselves, one step per egui frame. AppKit's own animated
//! resize (`performZoom:`, `setFrame:display:animate:YES`) runs its own loop that blocks
//! egui from drawing, so it stretches a snapshot of the old layout until it finishes.

use std::cell::Cell;
use std::sync::OnceLock;

use objc2_app_kit::{NSView, NSWindow};
use objc2_foundation::{ns_string, NSRect, NSUserDefaults};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Address of the window's content view, captured once at start-up.
static CONTENT_VIEW: OnceLock<usize> = OnceLock::new();

/// Length of the resize when animations are on, on the app curve.
const RESIZE_SECONDS: f64 = super::ease::DURATION as f64;

thread_local! {
    /// The frame to return to when a filled window is double-clicked again.
    static FRAME_BEFORE_FILL: Cell<Option<NSRect>> = const { Cell::new(None) };
    /// The resize in progress, advanced once per frame by [`step_resize`].
    static RESIZE: Cell<Option<Resize>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct Resize {
    from: NSRect,
    to: NSRect,
    started_at: f64,
}

/// What a title-bar double-click does, from the `AppleActionOnDoubleClick` preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DoubleClickAction {
    Zoom,
    Fill,
    Minimize,
    Nothing,
}

impl DoubleClickAction {
    /// Maps the stored preference; `legacy_minimize` is the pre-Sonoma
    /// `AppleMiniaturizeOnDoubleClick` switch, used only when the newer key is unset.
    pub(super) fn from_preference(action: Option<&str>, legacy_minimize: bool) -> Self {
        match action {
            Some("Fill") => Self::Fill,
            Some("Minimize") => Self::Minimize,
            Some("None") => Self::Nothing,
            Some("Maximize") => Self::Zoom,
            _ if legacy_minimize => Self::Minimize,
            _ => Self::Zoom,
        }
    }
}

/// Remembers the app window's content view so later double-clicks can reach its `NSWindow`.
pub(super) fn remember_window(handle: &impl HasWindowHandle) {
    let Ok(handle) = handle.window_handle() else {
        return;
    };
    if let RawWindowHandle::AppKit(appkit) = handle.as_raw() {
        let _ = CONTENT_VIEW.set(appkit.ns_view.as_ptr() as usize);
    }
}

/// Runs `action` with the app window, while it exists.
fn with_app_window<R>(action: impl FnOnce(&NSWindow) -> R) -> Option<R> {
    let &address = CONTENT_VIEW.get()?;
    // SAFETY: `address` is the content view of the app's single window, which lives as long
    // as the event loop; eframe calls `update` (our only caller) on the main thread.
    let view: &NSView = unsafe { &*(address as *const NSView) };
    view.window().map(|window| action(&window))
}

/// Performs the user's title-bar double-click action at egui time `now`; `animate` follows
/// the app's animation setting. Returns `false` when the window is not known, so the caller
/// can fall back to egui's maximize.
pub(super) fn perform_title_bar_double_click(now: f64, animate: bool) -> bool {
    with_app_window(|window| perform_double_click(window, now, animate)).is_some()
}

fn perform_double_click(window: &NSWindow, now: f64, animate: bool) {
    // SAFETY: reading the shared user-defaults object has no preconditions.
    let (action, legacy_minimize) = unsafe {
        let defaults = NSUserDefaults::standardUserDefaults();
        (
            defaults
                .stringForKey(ns_string!("AppleActionOnDoubleClick"))
                .map(|value| value.to_string()),
            defaults.boolForKey(ns_string!("AppleMiniaturizeOnDoubleClick")),
        )
    };
    match DoubleClickAction::from_preference(action.as_deref(), legacy_minimize) {
        // Zoom's standard frame is the screen's visible area, the same target as Fill.
        DoubleClickAction::Zoom | DoubleClickAction::Fill => toggle_fill(window, now, animate),
        // SAFETY: accepts a nil sender; runs on the main thread.
        DoubleClickAction::Minimize => unsafe { window.performMiniaturize(None) },
        DoubleClickAction::Nothing => {}
    }
}

/// Fills the screen's visible area (the menu bar and Dock stay clear), or returns to the
/// frame it had before when it already fills it. A double-click mid-resize reverses it.
fn toggle_fill(window: &NSWindow, now: f64, animate: bool) {
    let current = window.frame();
    let target = if let Some(running) = RESIZE.take() {
        running.from
    } else {
        let Some(screen) = window.screen() else {
            return;
        };
        let visible = screen.visibleFrame();
        FRAME_BEFORE_FILL.with(|before| {
            if same_frame(current, visible) {
                before
                    .take()
                    .unwrap_or_else(|| centred_within(visible, 0.75))
            } else {
                before.set(Some(current));
                visible
            }
        })
    };
    if animate {
        RESIZE.set(Some(Resize {
            from: current,
            to: target,
            started_at: now,
        }));
    } else {
        set_frame(window, target);
    }
}

/// Moves a running resize one step at egui time `now`. Returns `true` while it is still
/// running, so the caller keeps requesting frames.
pub(super) fn step_resize(now: f64) -> bool {
    let Some(resize) = RESIZE.get() else {
        return false;
    };
    let progress = ((now - resize.started_at) / RESIZE_SECONDS).clamp(0.0, 1.0);
    let frame = lerp_frame(
        resize.from,
        resize.to,
        f64::from(super::ease::curve(progress as f32)),
    );
    if with_app_window(|window| set_frame(window, frame)).is_none() {
        RESIZE.set(None);
        return false;
    }
    if progress >= 1.0 {
        RESIZE.set(None);
        false
    } else {
        true
    }
}

fn set_frame(window: &NSWindow, frame: NSRect) {
    // SAFETY: main thread; no AppKit animation, so egui keeps drawing at every step.
    unsafe { window.setFrame_display_animate(frame, false, false) };
}

/// The frame `amount` of the way from `from` to `to`, on whole points.
pub(super) fn lerp_frame(from: NSRect, to: NSRect, amount: f64) -> NSRect {
    let lerp = |a: f64, b: f64| (a + (b - a) * amount).round();
    NSRect::new(
        objc2_foundation::NSPoint::new(
            lerp(from.origin.x, to.origin.x),
            lerp(from.origin.y, to.origin.y),
        ),
        objc2_foundation::NSSize::new(
            lerp(from.size.width, to.size.width),
            lerp(from.size.height, to.size.height),
        ),
    )
}

/// macOS Accessibility → Display → "Reduce motion". Read at most every two seconds; the
/// call is cheap but there is no need to make it every frame.
pub(super) fn reduce_motion() -> bool {
    thread_local! {
        static CACHE: Cell<Option<(std::time::Instant, bool)>> = const { Cell::new(None) };
    }
    CACHE.with(|cache| {
        if let Some((read_at, value)) = cache.get() {
            if read_at.elapsed() < std::time::Duration::from_secs(2) {
                return value;
            }
        }
        // SAFETY: reading the shared workspace's accessibility flag has no preconditions.
        let value = unsafe {
            objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
        };
        cache.set(Some((std::time::Instant::now(), value)));
        value
    })
}

/// Whether two frames match to within a couple of points (AppKit rounds to the backing).
pub(super) fn same_frame(first: NSRect, second: NSRect) -> bool {
    (first.origin.x - second.origin.x).abs() < 2.0
        && (first.origin.y - second.origin.y).abs() < 2.0
        && (first.size.width - second.size.width).abs() < 2.0
        && (first.size.height - second.size.height).abs() < 2.0
}

/// A frame `share` the size of `area`, centred in it: the restore size when a window was
/// already filled before the app started tracking it.
fn centred_within(area: NSRect, share: f64) -> NSRect {
    let width = area.size.width * share;
    let height = area.size.height * share;
    NSRect::new(
        objc2_foundation::NSPoint::new(
            area.origin.x + (area.size.width - width) / 2.0,
            area.origin.y + (area.size.height - height) / 2.0,
        ),
        objc2_foundation::NSSize::new(width, height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::{NSPoint, NSSize};

    #[test]
    fn double_click_follows_the_system_setting() {
        use DoubleClickAction::*;
        assert_eq!(
            DoubleClickAction::from_preference(Some("Fill"), false),
            Fill
        );
        assert_eq!(
            DoubleClickAction::from_preference(Some("Maximize"), false),
            Zoom
        );
        assert_eq!(
            DoubleClickAction::from_preference(Some("Minimize"), false),
            Minimize
        );
        assert_eq!(
            DoubleClickAction::from_preference(Some("None"), true),
            Nothing
        );
        // Older systems only stored the minimise switch.
        assert_eq!(DoubleClickAction::from_preference(None, true), Minimize);
        assert_eq!(DoubleClickAction::from_preference(None, false), Zoom);
    }

    #[test]
    fn resize_eases_out_and_lands_exactly() {
        let from = NSRect::new(NSPoint::new(100.0, 100.0), NSSize::new(1020.0, 700.0));
        let to = NSRect::new(NSPoint::new(0.0, 70.0), NSSize::new(1512.0, 875.0));
        let eased = |progress: f32| f64::from(super::super::ease::curve(progress));
        assert!(same_frame(lerp_frame(from, to, eased(0.0)), from));
        assert!(same_frame(lerp_frame(from, to, eased(1.0)), to));
        // The app curve covers most of the distance in the first half.
        assert!(eased(0.5) > 0.9);
        let halfway = lerp_frame(from, to, 0.5);
        assert_eq!(halfway.size.width, 1266.0);
    }

    #[test]
    fn fill_is_recognised_despite_backing_rounding() {
        let visible = NSRect::new(NSPoint::new(0.0, 70.0), NSSize::new(1512.0, 875.0));
        let filled = NSRect::new(NSPoint::new(0.5, 70.0), NSSize::new(1511.0, 875.5));
        assert!(same_frame(visible, filled));
        let smaller = centred_within(visible, 0.75);
        assert!(!same_frame(visible, smaller));
        assert_eq!(smaller.size.width, 1134.0);
        assert_eq!(smaller.origin.x, 189.0);
    }
}

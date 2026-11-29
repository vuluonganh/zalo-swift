//! The app's one animation curve: `cubic-bezier(0.33, 0.83, 0.36, 1)` over 0.25 s.
//!
//! A strong ease-out: most of the distance is covered early and the motion lands softly.
//!
//! Motion rules for the app (see the `animate` skill):
//! - Hover, press, selection and keyboard actions are instant; they repeat too often.
//! - Things that appear (menus, dialogs, a newly arrived message) ease in once; closing is
//!   instant, since the user has already decided.
//! - State changes on screen (a switch, the send button, the header resizing) ease.
//! - With macOS "Reduce motion" on, movement and scaling stop and only fades remain.
//!
//! Values only change how things are drawn, never layout.

use eframe::egui;

/// Control points of the curve, as in CSS `cubic-bezier(x1, y1, x2, y2)`.
const X1: f32 = 0.33;
const Y1: f32 = 0.83;
const X2: f32 = 0.36;
const Y2: f32 = 1.0;

/// Length of every animation at normal speed, in seconds.
pub(crate) const DURATION: f32 = 0.25;

/// The app's animation preferences, stored once per frame so widgets need not carry them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Motion {
    pub(crate) enabled: bool,
    /// Speed multiplier from settings: 2.0 halves every duration.
    pub(crate) speed: f32,
    /// The system asks for reduced motion: fades only, no movement or scaling.
    pub(crate) reduced: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            enabled: true,
            speed: 1.0,
            reduced: false,
        }
    }
}

impl Motion {
    fn id() -> egui::Id {
        egui::Id::new("ease_motion_preferences")
    }

    /// Records the preferences for this frame; call once at the start of `update`.
    pub(crate) fn store(self, ctx: &egui::Context) {
        ctx.data_mut(|data| data.insert_temp(Self::id(), self));
    }

    pub(crate) fn current(ctx: &egui::Context) -> Self {
        ctx.data(|data| data.get_temp(Self::id()))
            .unwrap_or_default()
    }

    /// Seconds an animation takes at these preferences; 0 when animations are off.
    pub(crate) fn duration(self) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        let speed = if self.speed.is_finite() {
            self.speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        DURATION / speed
    }
}

/// Eased progress for linear `progress` in 0..=1, solving the curve's x for its t as CSS
/// does (Newton's method, with bisection if the slope is too flat).
pub(crate) fn curve(progress: f32) -> f32 {
    let x = progress.clamp(0.0, 1.0);
    if x == 0.0 || x == 1.0 {
        return x;
    }
    let bezier = |t: f32, p1: f32, p2: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    };
    let slope = |t: f32, p1: f32, p2: f32| {
        let u = 1.0 - t;
        3.0 * u * u * p1 + 6.0 * u * t * (p2 - p1) + 3.0 * t * t * (1.0 - p2)
    };
    let mut t = x;
    for _ in 0..8 {
        let error = bezier(t, X1, X2) - x;
        if error.abs() < 1e-5 {
            return bezier(t, Y1, Y2);
        }
        let derivative = slope(t, X1, X2);
        if derivative.abs() < 1e-6 {
            break;
        }
        t = (t - error / derivative).clamp(0.0, 1.0);
    }
    let (mut low, mut high) = (0.0, 1.0);
    t = x;
    for _ in 0..24 {
        if bezier(t, X1, X2) < x {
            low = t;
        } else {
            high = t;
        }
        t = (low + high) / 2.0;
    }
    bezier(t, Y1, Y2)
}

#[derive(Debug, Clone, Copy)]
struct Tween {
    from: f32,
    to: f32,
    started_at: f64,
}

impl Tween {
    fn value_at(self, now: f64, duration: f32) -> f32 {
        if duration <= 0.0 {
            return self.to;
        }
        let progress = ((now - self.started_at) as f32 / duration).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * curve(progress)
    }
}

/// Eases the value stored under `id` toward `target` and returns where it is now. A new
/// target starts a fresh 0.25 s ease from the current position, so reversing mid-way never
/// jumps. The first call starts at `target`; with animations off it is always `target`.
pub(crate) fn animate(ctx: &egui::Context, id: egui::Id, target: f32) -> f32 {
    let now = ctx.input(|input| input.time);
    let duration = Motion::current(ctx).duration();
    let tween = match ctx.data(|data| data.get_temp::<Tween>(id)) {
        Some(tween) if tween.to == target => tween,
        Some(tween) => Tween {
            from: tween.value_at(now, duration),
            to: target,
            started_at: now,
        },
        None => Tween {
            from: target,
            to: target,
            started_at: now,
        },
    };
    ctx.data_mut(|data| data.insert_temp(id, tween));
    let value = tween.value_at(now, duration);
    if value != target {
        ctx.request_repaint();
    }
    value
}

/// How far movement and scaling should travel: 1.0 normally, 0.0 under reduced motion, so
/// an entrance keeps its fade but loses its slide.
pub(crate) fn travel(ctx: &egui::Context) -> f32 {
    if Motion::current(ctx).reduced {
        0.0
    } else {
        1.0
    }
}

#[derive(Debug, Clone, Copy)]
struct Appearance {
    started_at: f64,
    last_pass: u64,
}

/// Entrance progress (0.0 → 1.0, eased) of something drawn under `id`. Call it every frame
/// while the thing is shown: the first frame after it was hidden starts again from 0.0.
pub(crate) fn appear(ctx: &egui::Context, id: egui::Id) -> f32 {
    let now = ctx.input(|input| input.time);
    let pass = ctx.cumulative_pass_nr();
    let duration = Motion::current(ctx).duration();
    let started_at = match ctx.data(|data| data.get_temp::<Appearance>(id)) {
        Some(previous) if previous.last_pass + 1 >= pass => previous.started_at,
        _ => now,
    };
    ctx.data_mut(|data| {
        data.insert_temp(
            id,
            Appearance {
                started_at,
                last_pass: pass,
            },
        )
    });
    progress_since(ctx, started_at, now, duration)
}

/// Eased progress of an entrance that began at egui time `started_at`.
pub(crate) fn since(ctx: &egui::Context, started_at: f64) -> f32 {
    let now = ctx.input(|input| input.time);
    progress_since(ctx, started_at, now, Motion::current(ctx).duration())
}

fn progress_since(ctx: &egui::Context, started_at: f64, now: f64, duration: f32) -> f32 {
    if duration <= 0.0 {
        return 1.0;
    }
    let linear = ((now - started_at) as f32 / duration).clamp(0.0, 1.0);
    if linear < 1.0 {
        ctx.request_repaint();
    }
    curve(linear)
}

/// A transform that scales by `scale` around `origin` (for a layer: menus grow from their
/// button, dialogs from their centre).
pub(crate) fn scale_about(origin: egui::Pos2, scale: f32) -> egui::emath::TSTransform {
    egui::emath::TSTransform::new(origin.to_vec2() * (1.0 - scale), scale)
}

/// [`animate`] for a two-state value: 0.0 when `on` is false, 1.0 when true.
pub(crate) fn animate_bool(ctx: &egui::Context, id: egui::Id, on: bool) -> f32 {
    animate(ctx, id, if on { 1.0 } else { 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_is_a_quick_ease_out_from_0_to_1() {
        assert_eq!(curve(0.0), 0.0);
        assert_eq!(curve(1.0), 1.0);
        // Strong ease-out: about half the distance in the first fifth of the time.
        assert!((curve(0.2) - 0.494).abs() < 0.01, "{}", curve(0.2));
        assert!(curve(0.5) > 0.9, "{}", curve(0.5));
        let mut previous = 0.0;
        for step in 1..=100 {
            let value = curve(step as f32 / 100.0);
            assert!(value >= previous - 1e-5, "not monotonic at {step}");
            assert!(value <= 1.0 + 1e-5);
            previous = value;
        }
    }

    #[test]
    fn a_reversed_target_continues_from_where_it_was() {
        let first = Tween {
            from: 0.0,
            to: 1.0,
            started_at: 0.0,
        };
        let midway = first.value_at(0.05, DURATION);
        let reversed = Tween {
            from: midway,
            to: 0.0,
            started_at: 0.05,
        };
        assert_eq!(reversed.value_at(0.05, DURATION), midway);
        assert_eq!(reversed.value_at(0.05 + 0.25, DURATION), 0.0);
    }

    #[test]
    fn speed_and_the_off_switch_scale_the_duration() {
        let motion = |enabled, speed| Motion {
            enabled,
            speed,
            reduced: false,
        };
        assert_eq!(motion(true, 1.0).duration(), 0.25);
        assert_eq!(motion(true, 2.0).duration(), 0.125);
        assert_eq!(motion(false, 1.0).duration(), 0.0);
    }

    #[test]
    fn scaling_about_a_point_keeps_that_point_still() {
        let origin = egui::Pos2::new(120.0, 80.0);
        let transform = scale_about(origin, 0.97);
        assert_eq!(transform * origin, origin);
        let corner = transform * egui::Pos2::new(220.0, 180.0);
        assert!((corner.x - 217.0).abs() < 1e-3 && (corner.y - 177.0).abs() < 1e-3);
    }

    #[test]
    fn appearing_restarts_after_being_hidden() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("test_appear");
        let mut first = 1.0;
        let _ = ctx.run(egui::RawInput::default(), |ctx| first = appear(ctx, id));
        assert_eq!(first, 0.0);
        // Hidden for a few frames, then shown again: starts over.
        for _ in 0..3 {
            let _ = ctx.run(egui::RawInput::default(), |_| {});
        }
        let mut again = 1.0;
        let _ = ctx.run(egui::RawInput::default(), |ctx| again = appear(ctx, id));
        assert_eq!(again, 0.0);
    }

    #[test]
    fn values_start_at_their_target_and_snap_when_motion_is_off() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("test_ease");
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            assert_eq!(animate(ctx, id, 1.0), 1.0);
            Motion {
                enabled: false,
                speed: 1.0,
                reduced: false,
            }
            .store(ctx);
            assert_eq!(animate(ctx, id, 0.0), 0.0);
        });
    }
}

//! Card entrances that replay when the card's identity changes (the login card, the call
//! stage): content fades in on the app curve over 0.25 s (see [`super::ease`]).

use super::*;

/// Opacity a card's content starts from when it enters.
const INITIAL_OPACITY: f32 = 0.76;

#[derive(Clone)]
struct Entrance {
    identity: Id,
    started_at: f64,
}

/// A card's entrance, sampled once per frame.
#[derive(Clone, Copy)]
pub(super) struct CardMotion {
    elapsed: f64,
}

impl CardMotion {
    /// Dialog content fades in while the panel and its input targets stand still.
    pub(super) fn dialog_opacity(self) -> f32 {
        let progress = (self.elapsed / f64::from(super::ease::DURATION)).clamp(0.0, 1.0) as f32;
        1.0 - (1.0 - INITIAL_OPACITY) * (1.0 - super::ease::curve(progress))
    }
}

impl ZaloGuiApp {
    /// Tracks one visible identity per region and replays only when that identity changes.
    pub(super) fn card_motion(
        &self,
        ctx: &egui::Context,
        region: &'static str,
        identity: Option<Id>,
    ) -> CardMotion {
        let slot = Id::new(("card_motion", region));
        let now = ctx.input(|input| input.time);
        let Some(identity) = identity.filter(|_| self.settings.animations_enabled) else {
            ctx.data_mut(|data| data.remove::<Entrance>(slot));
            return CardMotion {
                elapsed: f64::INFINITY,
            };
        };

        let started_at = ctx.data_mut(|data| {
            let entrance = data.get_temp_mut_or_insert_with(slot, || Entrance {
                identity,
                started_at: now,
            });
            if entrance.identity != identity {
                *entrance = Entrance {
                    identity,
                    started_at: now,
                };
            }
            entrance.started_at
        });
        let elapsed =
            (now - started_at).max(0.0) * f64::from(self.settings.normalized_animation_speed());
        if elapsed < f64::from(super::ease::DURATION) {
            ctx.request_repaint();
        }
        CardMotion { elapsed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_content_fades_in_and_settles() {
        let start = CardMotion { elapsed: 0.0 };
        let early = CardMotion { elapsed: 0.05 };
        let settled = CardMotion {
            elapsed: f64::from(super::super::ease::DURATION),
        };
        assert_eq!(start.dialog_opacity(), INITIAL_OPACITY);
        assert!(early.dialog_opacity() > start.dialog_opacity());
        assert_eq!(settled.dialog_opacity(), 1.0);
    }
}

//! The one icon button used across the workspace: header calls, composer actions, the
//! settings gear and title-bar tools.
//!
//! Hover and press respond instantly. Only becoming enabled or disabled is animated, on
//! the app curve ([`super::ease`]). The hit area never changes size.

use super::ease;
use super::*;

/// What the button draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Glyph {
    /// One of the designer's SVG icons.
    Vector(icons::Icon),
    /// A Lucide icon-font character, for tools that have no SVG yet.
    Font(&'static str),
}

/// How the button is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Variant {
    /// No fill at rest; a soft fill fades in on hover or while selected.
    Ghost,
    /// The primary action (send): filled when enabled, fading out when disabled.
    Primary,
}

/// Builder for an icon button; finish with [`IconButton::show`].
pub(super) struct IconButton<'a> {
    glyph: Glyph,
    label: &'a str,
    size: Vec2,
    glyph_size: f32,
    rounding: Option<f32>,
    variant: Variant,
    enabled: bool,
    selected: bool,
    color: Option<Color32>,
    cursor: CursorIcon,
}

impl<'a> IconButton<'a> {
    /// A 32 pt ghost button; `label` names it for screen readers.
    pub(super) fn new(glyph: Glyph, label: &'a str) -> Self {
        Self {
            glyph,
            label,
            size: Vec2::splat(32.0),
            glyph_size: 20.0,
            rounding: Some(8.0),
            variant: Variant::Ghost,
            enabled: true,
            selected: false,
            color: None,
            cursor: CursorIcon::PointingHand,
        }
    }

    pub(super) fn size(mut self, size: impl Into<Vec2>) -> Self {
        self.size = size.into();
        self
    }

    pub(super) fn glyph_size(mut self, size: f32) -> Self {
        self.glyph_size = size;
        self
    }

    pub(super) fn rounding(mut self, radius: f32) -> Self {
        self.rounding = Some(radius);
        self
    }

    pub(super) fn circle(mut self) -> Self {
        self.rounding = None;
        self
    }

    pub(super) fn primary(mut self) -> Self {
        self.variant = Variant::Primary;
        self
    }

    pub(super) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Holds the hover look, e.g. while a menu this button opened is showing.
    pub(super) fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Resting glyph colour of a ghost button (defaults to secondary text).
    pub(super) fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }

    pub(super) fn cursor(mut self, cursor: CursorIcon) -> Self {
        self.cursor = cursor;
        self
    }

    pub(super) fn show(self, ui: &mut egui::Ui, pal: &ThemePalette) -> egui::Response {
        let (rect, response) = ui
            .add_enabled_ui(self.enabled, |ui| {
                ui.allocate_exact_size(self.size, Sense::click())
            })
            .inner;
        let enabled = response.enabled();
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, self.selected, self.label)
        });

        let hovered = enabled && (response.hovered() || response.is_pointer_button_down_on());
        let hover = if hovered || self.selected { 1.0 } else { 0.0 };
        let ready = ease::animate_bool(ui.ctx(), response.id.with("ready"), enabled);

        let disabled = if pal.is_dark {
            neutral::N600
        } else {
            neutral::N300
        };
        let (fill, foreground) = match self.variant {
            Variant::Primary => (
                mix(pal.primary, pal.primary_hover, hover).gamma_multiply(ready.clamp(0.0, 1.0)),
                mix(disabled, pal.primary_fg, ready),
            ),
            Variant::Ghost => {
                let resting = self.color.unwrap_or(pal.text_secondary);
                (
                    pal.icon_button_fill().gamma_multiply(hover.clamp(0.0, 1.0)),
                    mix(disabled, mix(resting, pal.text_primary, hover * 0.6), ready),
                )
            }
        };

        let drawn = rect;
        let painter = ui.painter();
        match self.rounding {
            Some(radius) => {
                painter.rect_filled(drawn, Rounding::same(radius), fill);
                if enabled && response.has_focus() {
                    painter.rect_stroke(
                        rect.shrink(0.5),
                        Rounding::same(radius),
                        Stroke::new(1.0_f32, pal.focus_ring()),
                    );
                }
            }
            None => {
                painter.circle_filled(drawn.center(), drawn.width() / 2.0, fill);
                if enabled && response.has_focus() {
                    painter.circle_stroke(
                        rect.center(),
                        rect.width() / 2.0 - 0.5,
                        Stroke::new(1.0_f32, pal.focus_ring()),
                    );
                }
            }
        }
        let glyph = Rect::from_center_size(
            rect.center(),
            Vec2::splat(self.glyph_size),
        );
        match self.glyph {
            Glyph::Vector(icon) => icons::paint_icon(painter, glyph, icon, foreground),
            Glyph::Font(character) => {
                painter.text(
                    glyph.center(),
                    egui::Align2::CENTER_CENTER,
                    character,
                    FontId::proportional(glyph.height()),
                    foreground,
                );
            }
        }

        if enabled {
            response.on_hover_cursor(self.cursor)
        } else {
            response
        }
    }
}

/// Linear blend in linear colour space, `amount` clamped to 0..=1.
fn mix(from: Color32, to: Color32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0);
    Color32::from(egui::Rgba::from(from) * (1.0 - amount) + egui::Rgba::from(to) * amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_mix_clamps_its_amount() {
        let black = Color32::BLACK;
        let white = Color32::WHITE;
        assert_eq!(mix(black, white, 0.0), black);
        assert_eq!(mix(black, white, 1.0), white);
        assert_eq!(mix(black, white, 1.08), white);
        assert_eq!(mix(black, white, -0.05), black);
    }

    #[test]
    fn buttons_keep_their_hit_area_in_every_state() {
        let ctx = egui::Context::default();
        let pal = ThemePalette::light();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (enabled, selected) in [(true, false), (false, false), (true, true)] {
                    let response = IconButton::new(Glyph::Vector(icons::Icon::Send), "Gửi")
                        .size(Vec2::splat(32.0))
                        .primary()
                        .enabled(enabled)
                        .selected(selected)
                        .show(ui, &pal);
                    assert_eq!(response.rect.size(), Vec2::splat(32.0));
                    assert_eq!(response.enabled(), enabled);
                }
            });
        });
    }
}

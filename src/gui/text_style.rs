//! Text styles from the Figma file (Ver 3): Inter with −2 % tracking, plus an untracked
//! caption for timeline metadata. Sizes, line heights and tracking are CSS pixels, which
//! egui points match because epaint scales fonts by units-per-em. Shared by every screen
//! that follows the design (the workspace, dropdown menus).

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Weight {
    Regular,
    Medium,
    SemiBold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TextStyle {
    pub(super) size: f32,
    pub(super) line_height: f32,
    pub(super) weight: Weight,
    /// Letter spacing as a fraction of the size (−0.02 is Figma's −2 %).
    pub(super) tracking_em: f32,
}

/// "Messages" heading: SemiBold 20 / 30.
pub(super) const TITLE: TextStyle = TextStyle {
    size: 20.0,
    line_height: 30.0,
    weight: Weight::SemiBold,
    tracking_em: -0.02,
};
/// Conversation rows, search and account name: 14 / 21 (line height 1.5).
pub(super) const LIST: TextStyle = TextStyle {
    size: 14.0,
    line_height: 21.0,
    weight: Weight::Regular,
    tracking_em: -0.02,
};
/// Message bubbles and transcript section labels: 14 / 19.6 (line height 1.4).
pub(super) const MESSAGE: TextStyle = TextStyle {
    size: 14.0,
    line_height: 19.6,
    weight: Weight::Regular,
    tracking_em: -0.02,
};

/// Timeline metadata (section labels, run times, sender names): 12 / 16, untracked —
/// Inter reads best at its default spacing this small.
pub(super) const CAPTION: TextStyle = TextStyle {
    size: 12.0,
    line_height: 16.0,
    weight: Weight::Regular,
    tracking_em: 0.0,
};

impl TextStyle {
    pub(super) const fn weight(self, weight: Weight) -> Self {
        Self { weight, ..self }
    }

    /// Letter spacing in px (−0.28 px for Figma's −2 % at 14 px).
    pub(super) fn tracking(self) -> f32 {
        self.tracking_em * self.size
    }

    pub(super) fn font_id(self) -> FontId {
        let family = match self.weight {
            Weight::Regular => egui::FontFamily::Proportional,
            Weight::Medium => font_family_medium(),
            Weight::SemiBold => font_family_semibold(),
        };
        FontId::new(self.size, family)
    }

    /// CSS splits the extra line height evenly above and below the glyphs; egui puts it
    /// all below. Offsetting by this half-leading lines egui text up with the design.
    pub(super) fn half_leading(self, ui: &egui::Ui) -> f32 {
        let natural = ui.fonts(|fonts| fonts.row_height(&self.font_id()));
        ((self.line_height - natural) / 2.0).max(0.0)
    }

    /// A layout job in this style; `wrap` decides wrapping or single-line truncation.
    pub(super) fn job(
        self,
        text: &str,
        color: Color32,
        wrap: egui::text::TextWrapping,
    ) -> egui::text::LayoutJob {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_owned(),
            egui::text::TextFormat {
                font_id: self.font_id(),
                extra_letter_spacing: self.tracking(),
                color,
                ..Default::default()
            },
        );
        job.wrap = wrap;
        job
    }

    /// Rich text for labels; pair with [`Self::half_leading`] in the surrounding margin.
    pub(super) fn rich(self, text: impl Into<String>, color: Color32) -> RichText {
        RichText::new(text)
            .font(self.font_id())
            .color(color)
            .extra_letter_spacing(self.tracking())
            .line_height(Some(self.line_height))
    }

    /// Paints one line inside the line box whose top-left is `top_left`, truncated with
    /// "…" to `max_width`. `align` is the line's horizontal anchor (left, centre, right).
    pub(super) fn paint_line(
        self,
        ui: &egui::Ui,
        top_left: Pos2,
        align: Align,
        text: &str,
        color: Color32,
        max_width: f32,
    ) -> Rect {
        let job = self.job(
            text,
            color,
            egui::text::TextWrapping::truncate_at_width(max_width.max(1.0)),
        );
        let galley = ui.fonts(|fonts| fonts.layout_job(job));
        let width = galley.size().x;
        let x = match align {
            Align::Min => top_left.x,
            Align::Center => top_left.x - width / 2.0,
            Align::Max => top_left.x - width,
        };
        let origin = Pos2::new(x, top_left.y + self.half_leading(ui));
        let rect = Rect::from_min_size(origin, galley.size());
        ui.painter().galley(origin, galley, color);
        rect
    }

    /// A text-edit layouter that applies this style's tracking to typed text.
    pub(super) fn layouter(
        self,
        color: Color32,
    ) -> impl FnMut(&egui::Ui, &str, f32) -> std::sync::Arc<egui::Galley> {
        move |ui, text, wrap_width| {
            let job = self.job(
                text,
                color,
                egui::text::TextWrapping::wrap_at_width(wrap_width),
            );
            ui.fonts(|fonts| fonts.layout_job(job))
        }
    }
}

//! Building blocks for the settings window (Figma 702:2030).
//!
//! Sections are a Medium 14 / 21 heading, 24 pt of space, then rows 16 pt apart; sections
//! are split by a rule with 24 pt above and below. Rows are 36 pt tall: a Regular 14 / 21
//! label in #303030 (with an optional #737373 description) on the left, a control on the
//! right. Controls: a switch with its "Bật"/"Tắt" state, a select box that opens the shared
//! dropdown, removable chips, and the amber call-to-action pill.

use super::dropdown::{self, Dropdown, MenuItem};
use super::text_style::{self, Weight};
use super::*;

/// Height of a settings row and of its controls' hit areas.
pub(super) const ROW_HEIGHT: f32 = 36.0;
/// Space between rows of one section.
pub(super) const ROW_GAP: f32 = 16.0;
/// Space between a section heading and its first row, and around section rules.
pub(super) const SECTION_GAP: f32 = 24.0;
/// Space between a row's label column and its control.
const CONTROL_GAP: f32 = 20.0;
const SWITCH: Vec2 = Vec2::new(48.0, 24.0);

/// The settings window's body text: #303030 in light mode.
pub(super) fn text_color(pal: &ThemePalette) -> Color32 {
    if pal.is_dark {
        pal.text_primary
    } else {
        Color32::from_gray(48)
    }
}

/// A section heading, then the space before its first row.
pub(super) fn section_heading(ui: &mut egui::Ui, pal: &ThemePalette, title: &str) {
    let style = text_style::LIST.weight(Weight::Medium);
    let (line, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), style.line_height),
        Sense::hover(),
    );
    style.paint_line(
        ui,
        line.min,
        Align::Min,
        title,
        text_color(pal),
        line.width(),
    );
    ui.add_space(SECTION_GAP);
}

/// The rule between two sections, with its space above and below.
pub(super) fn section_rule(ui: &mut egui::Ui, pal: &ThemePalette) {
    ui.add_space(SECTION_GAP);
    let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [line.left_center(), line.right_center()],
        Stroke::new(1.0_f32, pal.border),
    );
    ui.add_space(SECTION_GAP);
}

/// Paints wrapped body text inside `width` and returns its height.
fn paint_wrapped(ui: &mut egui::Ui, text: &str, color: Color32, width: f32, top_left: Pos2) -> f32 {
    let style = text_style::LIST;
    let mut job = style.job(text, color, egui::text::TextWrapping::wrap_at_width(width));
    for section in &mut job.sections {
        section.format.line_height = Some(style.line_height);
    }
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let height = galley.size().y;
    // Line height applied per row; offset by the half-leading as for single lines.
    ui.painter().galley(
        top_left + Vec2::new(0.0, style.half_leading(ui)),
        galley,
        color,
    );
    height
}

fn wrapped_height(ui: &egui::Ui, text: &str, width: f32) -> f32 {
    let style = text_style::LIST;
    let mut job = style.job(
        text,
        Color32::BLACK,
        egui::text::TextWrapping::wrap_at_width(width),
    );
    for section in &mut job.sections {
        section.format.line_height = Some(style.line_height);
    }
    ui.fonts(|fonts| fonts.layout_job(job)).size().y
}

/// A block heading with its description under it (Figma 702:1847): Medium 14 / 21, 4 pt,
/// then the description wrapped in #737373.
pub(super) fn heading_with_description(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    description: &str,
) {
    let width = ui.available_width();
    let style = text_style::LIST;
    let height = style.line_height + 4.0 + wrapped_height(ui, description, width);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    style.weight(Weight::Medium).paint_line(
        ui,
        rect.min,
        Align::Min,
        title,
        text_color(pal),
        width,
    );
    paint_wrapped(
        ui,
        description,
        pal.text_muted,
        width,
        rect.min + Vec2::new(0.0, style.line_height + 4.0),
    );
}

/// A row with a label (and optional description) and a switch. Returns whether the value
/// changed this frame. Without a description the label is centred on the 36 pt row; with
/// one, label, description and switch all align to the top, as in the design.
pub(super) fn toggle_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    description: Option<&str>,
    value: &mut bool,
) -> bool {
    let width = ui.available_width();
    let state = if *value { "Bật" } else { "Tắt" };
    let state_width = text_width(ui, state);
    let control_width = state_width + 8.0 + SWITCH.x;
    let text_column = (width - control_width - CONTROL_GAP).max(80.0);
    let style = text_style::LIST;
    let description_height = description
        .map(|text| 4.0 + wrapped_height(ui, text, text_column))
        .unwrap_or(0.0);
    let height = (style.line_height + description_height).max(ROW_HEIGHT);
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

    let top_aligned = description.is_some();
    let line_top = if top_aligned {
        row.top()
    } else {
        row.top() + (ROW_HEIGHT - style.line_height) / 2.0
    };
    style.paint_line(
        ui,
        Pos2::new(row.left(), line_top),
        Align::Min,
        label,
        text_color(pal),
        text_column,
    );
    if let Some(text) = description {
        paint_wrapped(
            ui,
            text,
            pal.text_muted,
            text_column,
            Pos2::new(row.left(), row.top() + style.line_height + 4.0),
        );
    }

    let control_center_y = if top_aligned {
        row.top() + SWITCH.y / 2.0
    } else {
        row.top() + ROW_HEIGHT / 2.0
    };
    style.paint_line(
        ui,
        Pos2::new(
            row.right() - SWITCH.x - 8.0,
            control_center_y - style.line_height / 2.0,
        ),
        Align::Max,
        state,
        text_color(pal),
        state_width + 1.0,
    );
    let switch = Rect::from_min_size(
        Pos2::new(row.right() - SWITCH.x, control_center_y - SWITCH.y / 2.0),
        SWITCH,
    );
    let mut switch_ui = ui.new_child(egui::UiBuilder::new().max_rect(switch));
    render_toggle_switch(&mut switch_ui, value, pal)
        .on_hover_text(label)
        .changed()
}

/// A row with a label and a select box listing `options`. Returns whether it changed.
pub(super) fn select_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    id: Id,
    label: &str,
    value: &mut String,
    options: &[&str],
) -> bool {
    match select_row_with(ui, pal, id, label, value.as_str(), options) {
        Some(index) if options[index] != value.as_str() => {
            *value = options[index].to_string();
            true
        }
        _ => false,
    }
}

/// A select row whose shown value need not be one of the options (e.g. "Mặc định hệ
/// thống" for an empty device). Returns the index chosen this frame. Long values are cut
/// with "…" so the box never pushes the label out of the row.
pub(super) fn select_row_with(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    id: Id,
    label: &str,
    shown: &str,
    options: &[&str],
) -> Option<usize> {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    let style = text_style::LIST;
    let label_width = text_width(ui, label).min(width * 0.45);
    let select_width =
        (12.0 + text_width(ui, shown) + 8.0 + 24.0 + 8.0).min(width - label_width - CONTROL_GAP);
    style.paint_line(
        ui,
        Pos2::new(row.left(), row.top() + (ROW_HEIGHT - style.line_height) / 2.0),
        Align::Min,
        label,
        text_color(pal),
        (width - select_width - CONTROL_GAP).max(40.0),
    );
    let select = Rect::from_min_size(
        Pos2::new(row.right() - select_width, row.top()),
        Vec2::new(select_width, ROW_HEIGHT),
    );
    if select_box(ui, pal, id, select, shown).clicked() {
        dropdown::toggle(ui.ctx(), id);
    }
    let items: Vec<MenuItem> = options.iter().map(|option| MenuItem::new(option)).collect();
    Dropdown::new(id, select, &items)
        .min_width(select.width())
        .show(ui.ctx(), pal)
}

/// The select box itself: #FAFAFA, a hairline ring and soft shadow, 8 pt corners, the value
/// and a chevron that flips while its menu is open.
fn select_box(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    id: Id,
    rect: Rect,
    value: &str,
) -> egui::Response {
    let response = ui
        .interact(rect, id.with("select"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let open = dropdown::is_open(ui.ctx(), id);
    let fill = if response.hovered() || open {
        pal.menu_hover()
    } else {
        control_fill(pal)
    };
    paint_control_surface(ui.painter(), rect, 8.0, fill, pal);
    let style = text_style::LIST;
    style.paint_line(
        ui,
        Pos2::new(
            rect.left() + 12.0,
            rect.center().y - style.line_height / 2.0,
        ),
        Align::Min,
        value,
        text_color(pal),
        rect.width() - 12.0 - 8.0 - 24.0 - 8.0,
    );
    icons::paint_icon_oriented(
        ui.painter(),
        Rect::from_min_size(
            Pos2::new(rect.right() - 8.0 - 24.0, rect.center().y - 12.0),
            Vec2::splat(24.0),
        ),
        icons::Icon::ChevronDown,
        pal.text_secondary,
        open,
    );
    response
}

/// A row whose control is a right-aligned list of removable chips, one per enabled source,
/// plus a select-style "Thêm" button listing the disabled ones. `sources` pairs each label
/// with its flag; returns whether any flag changed.
pub(super) fn chip_list_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    id: Id,
    label: &str,
    sources: &mut [(&str, &mut bool)],
) -> bool {
    let width = ui.available_width();
    let style = text_style::LIST;
    let chip = 32.0;
    let enabled: Vec<usize> = (0..sources.len()).filter(|&i| *sources[i].1).collect();
    let disabled: Vec<usize> = (0..sources.len()).filter(|&i| !*sources[i].1).collect();
    let lines = enabled.len() + usize::from(!disabled.is_empty());
    let height =
        (lines as f32 * chip + lines.saturating_sub(1) as f32 * 8.0).max(style.line_height);
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    style.paint_line(
        ui,
        row.min,
        Align::Min,
        label,
        text_color(pal),
        width * 0.55,
    );

    let mut changed = false;
    let mut y = row.top();
    for &index in &enabled {
        let remove = Rect::from_min_size(Pos2::new(row.right() - chip, y), Vec2::splat(chip));
        style.paint_line(
            ui,
            Pos2::new(remove.left() - 8.0, y + (chip - style.line_height) / 2.0),
            Align::Max,
            sources[index].0,
            text_color(pal),
            width * 0.4,
        );
        let response = ui
            .interact(remove, id.with(("remove", index)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(format!("Bỏ {}", sources[index].0));
        let fill = if response.hovered() {
            pal.menu_hover()
        } else {
            control_fill(pal)
        };
        paint_control_surface(ui.painter(), remove, 4.0, fill, pal);
        icons::paint_icon(
            ui.painter(),
            Rect::from_center_size(remove.center(), Vec2::splat(24.0)),
            icons::Icon::CrossSmall,
            pal.text_secondary,
        );
        if response.clicked() {
            *sources[index].1 = false;
            changed = true;
        }
        y += chip + 8.0;
    }
    if !disabled.is_empty() {
        let label = "Thêm";
        let add_width = 12.0 + text_width(ui, label) + 8.0 + 24.0 + 8.0;
        let add = Rect::from_min_size(
            Pos2::new(row.right() - add_width, y),
            Vec2::new(add_width, chip),
        );
        let menu_id = id.with("add");
        if select_box(ui, pal, menu_id, add, label).clicked() {
            dropdown::toggle(ui.ctx(), menu_id);
        }
        let items: Vec<MenuItem> = disabled
            .iter()
            .map(|&index| MenuItem::new(sources[index].0))
            .collect();
        if let Some(choice) = Dropdown::new(menu_id, add, &items).show(ui.ctx(), pal) {
            *sources[disabled[choice]].1 = true;
            changed = true;
        }
    }
    changed
}

/// The amber call-to-action pill (#FFBC2B, text #3C2A02, 12 × 8 pt padding, 20 pt icon).
pub(super) fn amber_button(ui: &mut egui::Ui, label: &str, icon: icons::Icon) -> egui::Response {
    const FILL: Color32 = Color32::from_rgb(255, 188, 43);
    const HOVER: Color32 = Color32::from_rgb(245, 176, 25);
    const INK: Color32 = Color32::from_rgb(60, 42, 2);
    let style = text_style::LIST;
    let size = Vec2::new(
        12.0 + 20.0 + 8.0 + text_width(ui, label) + 2.0 + 12.0,
        8.0 + 21.0 + 8.0,
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let fill = if response.hovered() { HOVER } else { FILL };
    ui.painter()
        .rect_filled(rect, Rounding::same(rect.height() / 2.0), fill);
    icons::paint_icon(
        ui.painter(),
        Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.center().y - 10.0),
            Vec2::splat(20.0),
        ),
        icon,
        INK,
    );
    style.paint_line(
        ui,
        Pos2::new(
            rect.left() + 12.0 + 20.0 + 8.0,
            rect.center().y - style.line_height / 2.0,
        ),
        Align::Min,
        label,
        INK,
        text_width(ui, label) + 1.0,
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A navigation row of the settings window: 20 pt icon, 8 pt gap, 14 / 21 label, 10 pt
/// padding, and #F4F4F4 under the selected or hovered row.
pub(super) fn nav_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: icon_button::Glyph,
    label: &str,
    selected: bool,
) -> egui::Response {
    let style = text_style::LIST;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), style.line_height + 20.0),
        Sense::click(),
    );
    if selected || response.hovered() {
        ui.painter()
            .rect_filled(rect, Rounding::same(8.0), pal.menu_hover());
    }
    let slot = Rect::from_min_size(
        Pos2::new(rect.left() + 10.0, rect.center().y - 10.0),
        Vec2::splat(20.0),
    );
    match icon {
        icon_button::Glyph::Vector(icon) => {
            icons::paint_icon(ui.painter(), slot, icon, text_color(pal))
        }
        icon_button::Glyph::Font(character) => {
            ui.painter().text(
                slot.center(),
                egui::Align2::CENTER_CENTER,
                character,
                FontId::proportional(16.0),
                text_color(pal),
            );
        }
    }
    style.paint_line(
        ui,
        Pos2::new(slot.right() + 8.0, rect.top() + 10.0),
        Align::Min,
        label,
        text_color(pal),
        rect.width() - 46.0,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
    });
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// The window title, "Cài đặt": Medium 20 / 30 with 10 pt padding.
pub(super) fn window_title(ui: &mut egui::Ui, pal: &ThemePalette, title: &str) {
    let style = text_style::TITLE.weight(Weight::Medium);
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), style.line_height + 20.0),
        Sense::hover(),
    );
    style.paint_line(
        ui,
        rect.min + Vec2::splat(10.0),
        Align::Min,
        title,
        text_color(pal),
        rect.width() - 20.0,
    );
}

/// How a [`button`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ButtonKind {
    /// The select-box surface with body text: the everyday action.
    Secondary,
    /// The same surface with red text, for leaving or removing.
    Danger,
}

/// A 36 pt button on the control surface (12 pt side padding, 8 pt corners).
pub(super) fn button(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
) -> egui::Response {
    let style = text_style::LIST;
    let size = Vec2::new(12.0 + text_width(ui, label) + 12.0, ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let fill = if enabled && response.hovered() {
        pal.menu_hover()
    } else {
        control_fill(pal)
    };
    paint_control_surface(ui.painter(), rect, 8.0, fill, pal);
    let color = match (enabled, kind) {
        (false, _) => pal.text_muted,
        (true, ButtonKind::Secondary) => text_color(pal),
        (true, ButtonKind::Danger) => pal.menu_danger(),
    };
    style.paint_line(
        ui,
        Pos2::new(rect.left() + 12.0, rect.center().y - style.line_height / 2.0),
        Align::Min,
        label,
        color,
        rect.width() - 23.0,
    );
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A section heading with an action button at its right, then the section's 24 pt gap.
/// Returns whether the button was clicked.
pub(super) fn section_heading_with_action(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    action: &str,
) -> bool {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    let style = text_style::LIST.weight(Weight::Medium);
    style.paint_line(
        ui,
        Pos2::new(row.left(), row.center().y - style.line_height / 2.0),
        Align::Min,
        title,
        text_color(pal),
        width * 0.6,
    );
    let action_width = 24.0 + text_width(ui, action);
    let mut action_ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        Pos2::new(row.right() - action_width, row.top()),
        Vec2::new(action_width, ROW_HEIGHT),
    )));
    let clicked = button(&mut action_ui, pal, action, ButtonKind::Secondary, true).clicked();
    ui.add_space(SECTION_GAP - 8.0);
    clicked
}

/// A label (with an optional muted description) and a button at the right. Returns
/// whether the button was clicked.
pub(super) fn action_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    description: Option<&str>,
    action: &str,
    kind: ButtonKind,
    enabled: bool,
) -> bool {
    let width = ui.available_width();
    let action_width = 24.0 + text_width(ui, action);
    let text_column = (width - action_width - CONTROL_GAP).max(80.0);
    let style = text_style::LIST;
    let description_height = description
        .map(|text| 4.0 + wrapped_height(ui, text, text_column))
        .unwrap_or(0.0);
    let height = (style.line_height + description_height).max(ROW_HEIGHT);
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let line_top = if description.is_some() {
        row.top()
    } else {
        row.top() + (ROW_HEIGHT - style.line_height) / 2.0
    };
    style.paint_line(ui, Pos2::new(row.left(), line_top), Align::Min, label, text_color(pal), text_column);
    if let Some(text) = description {
        paint_wrapped(
            ui,
            text,
            pal.text_muted,
            text_column,
            Pos2::new(row.left(), row.top() + style.line_height + 4.0),
        );
    }
    let mut action_ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        Pos2::new(row.right() - action_width, row.top()),
        Vec2::new(action_width, ROW_HEIGHT),
    )));
    button(&mut action_ui, pal, action, kind, enabled).clicked()
}

/// A label with a value in muted text at the right, on a 36 pt row.
pub(super) fn value_row(ui: &mut egui::Ui, pal: &ThemePalette, label: &str, value: &str) {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    let style = text_style::LIST;
    let y = row.center().y - style.line_height / 2.0;
    let value_width = text_width(ui, value).min(width * 0.6);
    style.paint_line(ui, Pos2::new(row.left(), y), Align::Min, label, text_color(pal), width - value_width - CONTROL_GAP);
    style.paint_line(ui, Pos2::new(row.right(), y), Align::Max, value, pal.text_muted, value_width + 1.0);
}

/// A label with a slider at the right. The slider's rail and fill follow the settings
/// window's visuals; `add` builds it so callers keep their own range and suffix.
pub(super) fn slider_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    enabled: bool,
    add: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    let style = text_style::LIST;
    let color = if enabled { text_color(pal) } else { pal.text_muted };
    style.paint_line(
        ui,
        Pos2::new(row.left(), row.center().y - style.line_height / 2.0),
        Align::Min,
        label,
        color,
        width * 0.45,
    );
    let control = Rect::from_min_max(Pos2::new(row.left() + width * 0.45, row.top()), row.max);
    let mut control_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(control)
            .layout(Layout::right_to_left(Align::Center)),
    );
    control_ui.spacing_mut().slider_width = (control.width() - 64.0).clamp(80.0, 200.0);
    control_ui.add_enabled_ui(enabled, add).inner
}

/// A label with a thin level meter at the right (0.0 – 1.0), e.g. the live microphone level.
pub(super) fn meter_row(ui: &mut egui::Ui, pal: &ThemePalette, label: &str, level: f32) {
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    let style = text_style::LIST;
    style.paint_line(
        ui,
        Pos2::new(row.left(), row.center().y - style.line_height / 2.0),
        Align::Min,
        label,
        text_color(pal),
        width * 0.45,
    );
    let track = Rect::from_min_max(
        Pos2::new(row.right() - 200.0_f32.min(width * 0.5), row.center().y - 3.0),
        Pos2::new(row.right(), row.center().y + 3.0),
    );
    let rounding = Rounding::same(3.0);
    ui.painter().rect_filled(track, rounding, pal.bg_input_track);
    let mut fill = track;
    fill.set_width(track.width() * level.clamp(0.0, 1.0));
    ui.painter().rect_filled(fill, rounding, switch_on(pal));
}

/// A one-line text field on the control surface, `width` wide and 36 pt tall.
pub(super) fn text_field(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_HEIGHT), Sense::hover());
    paint_control_surface(ui.painter(), rect, 8.0, control_fill(pal), pal);
    let style = text_style::LIST;
    let mut layouter = style.layouter(text_color(pal));
    let row_height = ui.fonts(|fonts| fonts.row_height(&style.font_id()));
    let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(12.0, 0.0))));
    field_ui.add(
        egui::TextEdit::singleline(value)
            .frame(false)
            .font(style.font_id())
            .layouter(&mut layouter)
            .margin(Margin::symmetric(0.0, (ROW_HEIGHT - row_height) / 2.0))
            .desired_width(rect.width() - 24.0)
            .hint_text(
                RichText::new(hint)
                    .font(style.font_id())
                    .extra_letter_spacing(style.tracking())
                    .color(pal.text_muted),
            ),
    )
}

/// Distance from the top of `style`'s line box to its text baseline, measured with the
/// bundled font, so text of different sizes can share one baseline.
pub(super) fn baseline(ui: &egui::Ui, style: text_style::TextStyle) -> f32 {
    let galley = ui.fonts(|fonts| {
        fonts.layout_job(style.job(
            "Cài",
            Color32::BLACK,
            egui::text::TextWrapping::no_max_width(),
        ))
    });
    let ascent = galley
        .rows
        .first()
        .and_then(|row| row.glyphs.first())
        .map_or(style.size * 0.97, |glyph| glyph.pos.y);
    style.half_leading(ui) + ascent
}

/// The settings switch's "on" colour: #363636 in light mode.
pub(super) fn switch_on(pal: &ThemePalette) -> Color32 {
    if pal.is_dark {
        neutral::N200
    } else {
        Color32::from_gray(54)
    }
}

fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    ui.fonts(|fonts| {
        fonts
            .layout_job(text_style::LIST.job(
                text,
                Color32::BLACK,
                egui::text::TextWrapping::no_max_width(),
            ))
            .size()
            .x
    })
}

/// #FAFAFA control fill (select boxes, chip buttons).
fn control_fill(pal: &ThemePalette) -> Color32 {
    if pal.is_dark {
        neutral::N900
    } else {
        neutral::N50
    }
}

/// `0 0 0 1px rgba(0,0,0,.09), 0 2px 4px -1px rgba(0,0,0,.06)` around a control.
fn paint_control_surface(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    fill: Color32,
    pal: &ThemePalette,
) {
    painter.add(
        egui::epaint::Shadow {
            offset: Vec2::new(0.0, 2.0),
            blur: 4.0,
            spread: -1.0,
            color: Color32::from_black_alpha(if pal.is_dark { 50 } else { 15 }),
        }
        .as_shape(rect, Rounding::same(radius)),
    );
    painter.rect_filled(rect, Rounding::same(radius), fill);
    let ring = if pal.is_dark {
        Color32::from_white_alpha(24)
    } else {
        Color32::from_black_alpha(23)
    };
    painter.rect_stroke(
        rect.expand(0.5),
        Rounding::same(radius + 0.5),
        Stroke::new(1.0_f32, ring),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_follow_the_frame_spacing() {
        // Frame 1046: 36 pt rows 16 pt apart; Frame 1043: heading, 24 pt, rows.
        assert_eq!(ROW_HEIGHT, 36.0);
        assert_eq!(ROW_GAP, 16.0);
        assert_eq!(SECTION_GAP, 24.0);
        // Frame 1049: "Bật", 8 pt, a 48 × 24 switch.
        assert_eq!(SWITCH, Vec2::new(48.0, 24.0));
    }

    #[test]
    fn toggles_report_changes_and_keep_their_row_height() {
        let ctx = egui::Context::default();
        let pal = ThemePalette::light();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.set_width(411.5);
                let mut on = true;
                let before = ui.cursor().top();
                let changed = toggle_row(ui, &pal, "Hiển thị trạng thái truy cập", None, &mut on);
                assert!(!changed);
                assert_eq!(
                    ui.cursor().top() - before,
                    ROW_HEIGHT + ui.spacing().item_spacing.y
                );
            });
        });
    }
}

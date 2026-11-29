//! The app's dropdown menu (Figma 701:1429 / 701:1453).
//!
//! A 12 pt rounded floating surface with 4 pt padding; rows of 14 / 19.6 text with 10 pt
//! padding, an optional 20 pt leading icon, and a #F4F4F4 highlight with 8 pt corners
//! (concentric with the surface: 12 − 4).
//! Rows can be red (destructive) or greyed out (disabled).
//! One component serves every menu: the conversation pill, the settings gear, and
//! right-click menus on messages.
//!
//! A menu is shown while egui popup `id` is open. It closes when a row is chosen, on
//! Escape, or on a click outside it and its anchor. Arrow keys move the highlight and
//! Enter chooses; hover and keys share one highlight, and neither is animated.

use super::text_style;
use super::*;

/// How much smaller a menu starts as it appears (it grows to full size).
const ENTRANCE_SHRINK: f32 = 0.03;
/// Space between the anchor and the menu.
const GAP: f32 = 8.0;
const PAD: f32 = 4.0;
/// Corner radius of a row's highlight.
const ITEM_RADIUS: f32 = 8.0;
const ITEM_PAD: f32 = 10.0;
const ICON: f32 = 20.0;
const ICON_GAP: f32 = 10.0;

/// One row of a [`Dropdown`].
pub(super) struct MenuItem<'a> {
    label: &'a str,
    icon: Option<icons::Icon>,
    danger: bool,
    enabled: bool,
}

impl<'a> MenuItem<'a> {
    pub(super) fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            danger: false,
            enabled: true,
        }
    }

    /// A destructive action ("Đăng xuất"), drawn in red.
    pub(super) fn danger(label: &'a str) -> Self {
        Self {
            danger: true,
            ..Self::new(label)
        }
    }

    pub(super) fn icon(self, icon: icons::Icon) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }

    /// Shown greyed out; cannot be chosen.
    pub(super) fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }
}

/// Where a menu opens relative to its anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Placement {
    /// Below, left edges aligned.
    BelowLeft,
    /// Above, right edges aligned.
    AboveRight,
}

impl Placement {
    fn position(self, anchor: Rect) -> (Pos2, egui::Align2) {
        match self {
            Placement::BelowLeft => (
                anchor.left_bottom() + Vec2::new(0.0, GAP),
                egui::Align2::LEFT_TOP,
            ),
            Placement::AboveRight => (
                anchor.right_top() - Vec2::new(0.0, GAP),
                egui::Align2::RIGHT_BOTTOM,
            ),
        }
    }
}

/// Opens the menu `id` if closed and closes it if open (for the button that owns it).
pub(super) fn toggle(ctx: &egui::Context, id: Id) {
    ctx.memory_mut(|memory| memory.toggle_popup(id));
}

pub(super) fn is_open(ctx: &egui::Context, id: Id) -> bool {
    ctx.memory(|memory| memory.is_popup_open(id))
}

/// A dropdown anchored to a control; see the module docs.
pub(super) struct Dropdown<'a> {
    id: Id,
    anchor: Rect,
    placement: Placement,
    min_width: f32,
    items: &'a [MenuItem<'a>],
}

impl<'a> Dropdown<'a> {
    /// A menu for popup `id`, opening below `anchor` with left edges aligned.
    pub(super) fn new(id: Id, anchor: Rect, items: &'a [MenuItem<'a>]) -> Self {
        Self {
            id,
            anchor,
            placement: Placement::BelowLeft,
            min_width: 0.0,
            items,
        }
    }

    pub(super) fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Never narrower than this; by default the menu fits its longest label.
    pub(super) fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    /// Draws the menu if it is open; returns the row chosen this frame.
    pub(super) fn show(self, ctx: &egui::Context, pal: &ThemePalette) -> Option<usize> {
        if !is_open(ctx, self.id) || self.items.is_empty() {
            return None;
        }
        let layout = MenuLayout::new(ctx, self.items, self.min_width);
        let (position, pivot) = self.placement.position(self.anchor);
        let focus_id = self.id.with("keyboard_focus");
        let mut focus = ctx.data(|data| data.get_temp::<usize>(focus_id));
        let mut chosen = keyboard(ctx, self.items, &mut focus);
        // Entrance: fade in and grow from 97 % at the corner nearest the anchor, on the app
        // curve. Closing is instant; under reduced motion only the fade remains.
        let appear = super::ease::appear(ctx, self.id.with("appear"));
        let area_id = self.id.with("dropdown");

        let area = egui::Area::new(area_id)
            .order(egui::Order::Foreground)
            .fixed_pos(position)
            .pivot(pivot)
            .constrain(true)
            .show(ctx, |ui| {
                ui.set_opacity(appear);
                let (rect, _) = ui.allocate_exact_size(layout.size, Sense::hover());
                paint_floating_surface(ui.painter(), rect, radius::CARD, pal);
                for (index, item) in self.items.iter().enumerate() {
                    let row = layout.row(rect, index);
                    let sense = if item.enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    };
                    let response = ui.interact(row, self.id.with(("item", index)), sense);
                    if item.enabled && response.hovered() {
                        focus = Some(index);
                    }
                    if item.enabled && focus == Some(index) {
                        ui.painter()
                            .rect_filled(row, Rounding::same(ITEM_RADIUS), pal.menu_hover());
                    }
                    paint_row(ui, pal, row, item, layout.lead);
                    if item.enabled && response.clicked() {
                        chosen = Some(index);
                    }
                    if item.enabled {
                        response.on_hover_cursor(CursorIcon::PointingHand);
                    }
                }
                rect
            });
        ctx.data_mut(|data| match focus {
            Some(index) => data.insert_temp(focus_id, index),
            None => data.remove::<usize>(focus_id),
        });

        let menu = area.inner;
        let scale = 1.0 - ENTRANCE_SHRINK * (1.0 - appear) * super::ease::travel(ctx);
        // The pivot corner is where the menu meets its anchor, even after `constrain` moved it.
        let origin = pivot.pos_in_rect(&area.response.rect);
        ctx.set_transform_layer(
            egui::LayerId::new(egui::Order::Foreground, area_id),
            super::ease::scale_about(origin, scale),
        );
        let anchor = self.anchor;
        let dismissed = ctx.input(|input| {
            input.key_pressed(Key::Escape)
                || (input.pointer.any_pressed()
                    && input.pointer.interact_pos().is_some_and(|pointer| {
                        !menu.contains(pointer) && !anchor.contains(pointer)
                    }))
        });
        if chosen.is_some() || dismissed {
            ctx.memory_mut(|memory| memory.close_popup());
            ctx.data_mut(|data| data.remove::<usize>(focus_id));
        }
        chosen
    }
}

/// A right-click menu: opens at the pointer when `response` is secondary-clicked and shows
/// `items` until one is chosen or it is dismissed. Returns the row chosen this frame.
pub(super) fn context_menu(
    response: &egui::Response,
    id: Id,
    pal: &ThemePalette,
    items: &[MenuItem<'_>],
) -> Option<usize> {
    let ctx = &response.ctx;
    let at_id = id.with("pointer");
    if response.secondary_clicked() {
        if let Some(pointer) = ctx.input(|input| input.pointer.interact_pos()) {
            ctx.data_mut(|data| data.insert_temp(at_id, pointer));
            ctx.memory_mut(|memory| memory.open_popup(id));
        }
    }
    let at = ctx.data(|data| data.get_temp::<Pos2>(at_id))?;
    // A zero-size anchor at the pointer: the menu opens down and to the right of it.
    let anchor = Rect::from_min_size(at - Vec2::new(0.0, GAP), Vec2::ZERO);
    let chosen = Dropdown::new(id, anchor, items).show(ctx, pal);
    if !is_open(ctx, id) {
        ctx.data_mut(|data| data.remove::<Pos2>(at_id));
    }
    chosen
}

/// Row geometry shared by drawing and hit-testing.
struct MenuLayout {
    size: Vec2,
    row_height: f32,
    /// Width before each label: icon and gap when any row has an icon, so labels align.
    lead: f32,
    /// Top of each row relative to the menu's padded top.
    offsets: Vec<f32>,
}

impl MenuLayout {
    fn new(ctx: &egui::Context, items: &[MenuItem<'_>], min_width: f32) -> Self {
        let style = text_style::MESSAGE;
        let label_width = ctx.fonts(|fonts| {
            items
                .iter()
                .map(|item| {
                    fonts
                        .layout_job(style.job(
                            item.label,
                            Color32::BLACK,
                            egui::text::TextWrapping::no_max_width(),
                        ))
                        .size()
                        .x
                })
                .fold(0.0, f32::max)
        });
        let lead = if items.iter().any(|item| item.icon.is_some()) {
            ICON + ICON_GAP
        } else {
            0.0
        };
        let row_height = style.line_height + 2.0 * ITEM_PAD;
        let mut offsets = Vec::with_capacity(items.len());
        let mut y = 0.0;
        for _ in items {
            offsets.push(y);
            y += row_height;
        }
        Self {
            size: Vec2::new(
                (lead + label_width + 2.0 * (ITEM_PAD + PAD)).max(min_width),
                y + 2.0 * PAD,
            ),
            row_height,
            lead,
            offsets,
        }
    }

    fn row(&self, menu: Rect, index: usize) -> Rect {
        Rect::from_min_size(
            menu.min + Vec2::new(PAD, PAD + self.offsets[index]),
            Vec2::new(menu.width() - 2.0 * PAD, self.row_height),
        )
    }
}

fn paint_row(ui: &egui::Ui, pal: &ThemePalette, row: Rect, item: &MenuItem<'_>, lead: f32) {
    let color = if !item.enabled {
        pal.text_muted
    } else if item.danger {
        pal.menu_danger()
    } else {
        pal.menu_text()
    };
    if let Some(icon) = item.icon {
        let slot = Rect::from_center_size(
            Pos2::new(row.left() + ITEM_PAD + ICON / 2.0, row.center().y),
            Vec2::splat(ICON),
        );
        let icon_color = if item.danger || !item.enabled {
            color
        } else {
            pal.text_secondary
        };
        icons::paint_icon(ui.painter(), slot, icon, icon_color);
    }
    text_style::MESSAGE.paint_line(
        ui,
        row.min + Vec2::new(ITEM_PAD + lead, ITEM_PAD),
        Align::Min,
        item.label,
        color,
        row.width() - 2.0 * ITEM_PAD - lead,
    );
}

/// Arrow keys move the highlight over enabled rows (wrapping); Enter chooses it. The keys
/// are consumed so the text field or list under the menu does not also react.
fn keyboard(
    ctx: &egui::Context,
    items: &[MenuItem<'_>],
    focus: &mut Option<usize>,
) -> Option<usize> {
    let (down, up, enter) = ctx.input_mut(|input| {
        (
            input.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
            input.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
            input.consume_key(egui::Modifiers::NONE, Key::Enter),
        )
    });
    if down {
        *focus = step_focus(items, *focus, true);
    } else if up {
        *focus = step_focus(items, *focus, false);
    }
    if enter {
        return focus.filter(|&index| items.get(index).is_some_and(|item| item.enabled));
    }
    None
}

/// The next enabled row after (or before) `from`, wrapping around; `None` when no row is
/// enabled. With no current focus, down starts at the top and up at the bottom.
fn step_focus(items: &[MenuItem<'_>], from: Option<usize>, forward: bool) -> Option<usize> {
    let count = items.len();
    if count == 0 {
        return None;
    }
    let mut index = match (from, forward) {
        (Some(index), true) => (index + 1) % count,
        (Some(index), false) => (index + count - 1) % count,
        (None, true) => 0,
        (None, false) => count - 1,
    };
    for _ in 0..count {
        if items[index].enabled {
            return Some(index);
        }
        index = if forward {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<MenuItem<'static>> {
        vec![
            MenuItem::new("Sao chép"),
            MenuItem::new("Trả lời").enabled(false),
            MenuItem::new("Lưu"),
            MenuItem::danger("Xoá"),
        ]
    }

    #[test]
    fn arrow_keys_skip_disabled_rows_and_wrap() {
        let items = items();
        assert_eq!(step_focus(&items, None, true), Some(0));
        assert_eq!(step_focus(&items, Some(0), true), Some(2));
        assert_eq!(step_focus(&items, Some(3), true), Some(0));
        assert_eq!(step_focus(&items, None, false), Some(3));
        assert_eq!(step_focus(&items, Some(2), false), Some(0));
        let none_enabled = vec![MenuItem::new("A").enabled(false)];
        assert_eq!(step_focus(&none_enabled, None, true), None);
    }

    #[test]
    fn rows_stack_at_one_height_inside_the_padding() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let items = items();
            let layout = MenuLayout::new(ctx, &items, 180.0);
            let row = text_style::MESSAGE.line_height + 2.0 * ITEM_PAD;
            assert_eq!(layout.offsets, vec![0.0, row, 2.0 * row, 3.0 * row]);
            assert_eq!(layout.size.y, 4.0 * row + 2.0 * PAD);
            assert_eq!(layout.size.x, 180.0);
            assert_eq!(layout.lead, 0.0);
        });
    }

    #[test]
    fn placements_put_the_menu_beside_the_anchor() {
        let anchor = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::new(40.0, 40.0));
        assert_eq!(
            Placement::BelowLeft.position(anchor),
            (Pos2::new(100.0, 148.0), egui::Align2::LEFT_TOP)
        );
        assert_eq!(
            Placement::AboveRight.position(anchor),
            (Pos2::new(140.0, 92.0), egui::Align2::RIGHT_BOTTOM)
        );
    }
}

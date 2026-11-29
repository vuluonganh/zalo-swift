//! The default desktop workspace for text conversations and calls.

use super::dropdown::{self, Dropdown, MenuItem, Placement};
use super::ease;
use super::icon_button::{Glyph, IconButton};
use super::*;
use crate::chat::Thread;
use std::cmp::Reverse;

const COMPACT_WORKSPACE_WIDTH: f32 = 650.0;
const SIDEBAR_MIN: f32 = 280.0;
const SIDEBAR_MAX: f32 = 448.0;
/// Gap between the sidebar edge and its controls; row content adds `ROW_PAD` on top.
const SIDEBAR_INSET: f32 = 16.0;
const ROW_PAD: f32 = 16.0;
const ROW_HEIGHT: f32 = 82.0;
const ROW_AVATAR: f32 = 44.0;
/// Space between the name line and the preview line (Figma `gap-8`).
const LINE_GAP: f32 = 8.0;
const SEARCH_HEIGHT: f32 = 36.0;
/// Space between the heading rule and the search field, and between the field and the
/// list (whose rows add their own 16 pt top padding).
const SEARCH_ABOVE: f32 = 20.0;
const SEARCH_BELOW: f32 = 12.0;
const ICON_BUTTON: f32 = 40.0;
/// Height of the fade between the conversation list and the account footer.
const LIST_FADE: f32 = 48.0;
const CHAT_INSET: f32 = 24.0;
const HEADER_HEIGHT: f32 = 76.0;
/// Figma frame 997: a 48 pt pill 25 pt below the panel top (24 pt column inset + 1).
const PILL_TOP: f32 = 25.0;
const PILL_HEIGHT: f32 = 48.0;
const PILL_PAD_X: f32 = 12.0;
const PILL_GAP: f32 = 12.0;
const PILL_AVATAR: f32 = 28.0;
const PILL_CHEVRON: f32 = 24.0;
const PILL_BUTTON: f32 = 32.0;
const PILL_NAME_MAX: f32 = 360.0;
const COMPOSER_RADIUS: f32 = 24.0;
/// Figma 701:1663: a 48 pt bar with 12 pt side and 8 pt top/bottom padding.
const COMPOSER_PAD_X: f32 = 12.0;
const COMPOSER_PAD_Y: f32 = 8.0;
/// The send button: 32 pt with a 24 pt icon.
const COMPOSER_CONTROL: f32 = 32.0;
/// Image and file buttons: 28 pt (4 pt padding) with 20 pt icons.
const COMPOSER_ATTACH: f32 = 28.0;
const COMPOSER_ATTACH_ICON: f32 = 20.0;
/// Space under the composer bar.
const COMPOSER_BOTTOM: f32 = 14.0;
/// Height above the window's bottom edge of the composer controls' centre line.
const COMPOSER_CONTROL_CENTER: f32 = COMPOSER_BOTTOM + COMPOSER_PAD_Y + COMPOSER_CONTROL / 2.0;
const COMPOSER_SEND_ICON: f32 = 20.0;
/// Concentric with the bar: its 24 pt radius minus the 8 pt inset around the button.
const COMPOSER_SEND_RADIUS: f32 = COMPOSER_RADIUS - COMPOSER_PAD_Y;
const COMPOSER_ATTACH_GAP: f32 = 6.0;
const COMPOSER_GAP: f32 = 10.0;
/// Widest the message column grows; keeps bubbles near a comfortable reading measure.
const MESSAGE_COLUMN_MAX: f32 = 760.0;
/// Widest a text bubble grows (about 70 characters of 14 px Inter).
const BUBBLE_MAX_WIDTH: f32 = 520.0;
const BUBBLE_RADIUS: f32 = 16.0;
/// Corner radius on the sender's side where a run continues above or below.
const BUBBLE_JOINED_RADIUS: f32 = 4.0;
const BUBBLE_PAD_X: f32 = 12.0;
const BUBBLE_PAD_Y: f32 = 8.0;
/// Messages of one run sit almost touching; runs from different senders sit apart.
const RUN_GAP: f32 = 2.0;
const RUN_BREAK: f32 = 16.0;
/// Space between a run's last bubble and its time / delivery line.
const RUN_FOOTER_GAP: f32 = 4.0;
/// Avatar beside incoming runs in group chats, and the gutter it occupies.
const RUN_AVATAR: f32 = 28.0;
const RUN_GUTTER: f32 = RUN_AVATAR + 8.0;
/// Space above the first message.
const TRANSCRIPT_TOP: f32 = 16.0;
/// Space above and below a section label (a new day, or a pause of an hour or more).
const SECTION_ABOVE: f32 = 28.0;
const SECTION_BELOW: f32 = 12.0;
/// A pause this long starts a new timestamped section of the transcript.
const SESSION_BREAK_MS: i64 = 60 * 60 * 1000;
const PHOTO_MAX_SIDE: f32 = 320.0;
const PHOTO_MIN_SIDE: f32 = 120.0;
const ATTACHMENT_TILE: f32 = 56.0;

/// Type scale for secondary labels the Figma file does not cover (menus, captions).
mod type_scale {
    pub(super) const TITLE: f32 = 15.0;
    pub(super) const BODY: f32 = 14.0;
    pub(super) const CALLOUT: f32 = 12.5;
    pub(super) const CAPTION: f32 = 11.0;
}

use super::text_style;
use text_style::{TextStyle, Weight};

impl ZaloGuiApp {
    /// Renders the two-pane workspace and its account, lookup, and call dialogs.
    pub(super) fn render_conversations(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if self
            .threads
            .get(self.selected_thread_index)
            .is_some_and(|thread| self.conversation_is_hidden(thread))
            && self.search_query.trim().is_empty()
        {
            if let Some(index) = self
                .threads
                .iter()
                .position(|thread| !self.conversation_is_hidden(thread))
            {
                self.switch_thread_with_draft(index);
            }
        }

        let compact = self.compact_workspace(ctx);
        let inbox_only = self.workspace_inbox_only(ctx);
        if !compact || inbox_only {
            self.render_conversation_list(ctx, pal, compact);
        }
        // Switching conversations is instant: it happens tens of times a day.
        if !inbox_only {
            self.render_chat_panel(ctx, pal, compact);
        }

        self.render_phone_lookup_modal(ctx, pal);
        self.render_settings_modal(ctx, pal);
        self.render_wipe_confirm(ctx, pal);
        self.render_logout_confirm(ctx, pal);
        self.render_image_viewer_modal(ctx, pal);
        self.render_doc_viewer_modal(ctx, pal);
        self.render_toast_overlay(ctx, pal);
        self.render_call_overlay(ctx, pal);
    }

    /// Indicates whether the compact layout shows the inbox without a visible conversation.
    pub(super) fn workspace_inbox_only(&self, ctx: &egui::Context) -> bool {
        !self.dev_mode
            && self.compact_workspace(ctx)
            && !ctx
                .data(|data| data.get_temp::<bool>(self.workspace_chat_id()))
                .unwrap_or(false)
    }

    fn compact_workspace(&self, ctx: &egui::Context) -> bool {
        ctx.screen_rect().width() < COMPACT_WORKSPACE_WIDTH
    }

    fn workspace_chat_id(&self) -> Id {
        Id::new(("workspace_chat_open", &self.user_uin))
    }

    fn set_compact_chat_open(&self, ctx: &egui::Context, open: bool) {
        ctx.data_mut(|data| data.insert_temp(self.workspace_chat_id(), open));
        ctx.request_repaint();
    }

    fn render_chat_panel(&mut self, ctx: &egui::Context, pal: &ThemePalette, compact: bool) {
        let selected = self
            .threads
            .get(self.selected_thread_index)
            .filter(|thread| {
                !self.conversation_is_hidden(thread) || !self.search_query.trim().is_empty()
            });
        let conversation = selected.map(|thread| {
            (
                thread.id.clone(),
                thread.is_group,
                !thread.is_group || thread.presentation.posting_restricted != Some(true),
            )
        });
        if conversation.is_some() {
            self.mark_active_thread_read_if_focused(ctx);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.bg_chat_canvas))
            .show(ctx, |ui| {
                if let Some((id, is_group, can_post)) = conversation {
                    let area = ui.max_rect();
                    if can_post {
                        self.handle_file_drop(ui, pal, area);
                    }
                    self.render_text_composer(ui, pal, &id, is_group, can_post);
                    self.render_text_history(ui, pal, &id);
                    // Drawn last so it floats over the transcript, which scrolls under it.
                    self.render_conversation_header(ui, pal, compact, area);
                } else {
                    let band = Rect::from_min_size(
                        ui.max_rect().min,
                        Vec2::new(ui.max_rect().width(), HEADER_HEIGHT),
                    );
                    self.window_drag_region(ui, band, Id::new("empty_chat_drag"));
                    empty_conversation(
                        ui,
                        pal,
                        "Bắt đầu trò chuyện",
                        "Tìm theo tên hoặc số điện thoại để nhắn tin và gọi.",
                    );
                }
            });
    }

    fn conversation_is_hidden(&self, thread: &Thread) -> bool {
        thread.presentation.hidden || self.settings.hidden_threads.contains(&thread.id)
    }

    fn render_conversation_list(&mut self, ctx: &egui::Context, pal: &ThemePalette, compact: bool) {
        let width = (ctx.screen_rect().width() * 0.31).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
        let frame = egui::Frame::none()
            .fill(pal.bg_sidebar)
            .inner_margin(Margin::symmetric(SIDEBAR_INSET, 0.0));
        let render_inbox = |ui: &mut egui::Ui| self.render_inbox(ui, pal);
        let selected = if compact {
            egui::CentralPanel::default()
                .frame(frame)
                .show(ctx, render_inbox)
                .inner
        } else {
            egui::SidePanel::left("conversations")
                .default_width(width)
                .width_range(SIDEBAR_MIN..=SIDEBAR_MAX)
                .resizable(true)
                .show_separator_line(true)
                .frame(frame)
                .show(ctx, render_inbox)
                .inner
        };
        if let Some(index) = selected {
            self.open_text_conversation(index, ctx);
        }
    }

    fn render_inbox(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) -> Option<usize> {
        let mut selected = None;
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
        self.render_inbox_toolbar(ui, pal);
        ui.add_space(SEARCH_ABOVE);

        let mut select_result = false;
        egui::Frame::none()
            .fill(pal.search_fill())
            .rounding(Rounding::same(8.0))
            .inner_margin(Margin::symmetric(ROW_PAD, 0.0))
            .show(ui, |ui| {
                ui.set_height(SEARCH_HEIGHT);
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = ROW_PAD;
                    let (icon, _) = ui.allocate_exact_size(Vec2::new(40.0, 24.0), Sense::hover());
                    ui.painter().text(
                        icon.center(),
                        egui::Align2::CENTER_CENTER,
                        lucide::SEARCH,
                        FontId::proportional(18.0),
                        pal.text_muted,
                    );
                    let style = text_style::LIST;
                    let mut layouter = style.layouter(pal.text_primary);
                    let row_height = ui.fonts(|fonts| fonts.row_height(&style.font_id()));
                    let search = ui.add(
                        egui::TextEdit::singleline(&mut self.search_query)
                            .id(Id::new("conversation_search"))
                            .frame(false)
                            .font(style.font_id())
                            .layouter(&mut layouter)
                            .margin(Margin::symmetric(0.0, (SEARCH_HEIGHT - row_height) / 2.0))
                            .desired_width(ui.available_width())
                            .hint_text(
                                RichText::new("Tìm người và nhóm…")
                                    .font(style.font_id())
                                    .extra_letter_spacing(style.tracking())
                                    .color(pal.text_muted),
                            ),
                    );
                    if search.has_focus() && ui.input(|input| input.key_pressed(Key::Escape)) {
                        self.search_query.clear();
                        search.surrender_focus();
                    }
                    select_result = (search.has_focus() || search.lost_focus())
                        && !self.ime_active
                        && !self.ime_just_committed
                        && ui.input(|input| input.key_pressed(Key::Enter));
                });
            });
        ui.add_space(SEARCH_BELOW);

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            self.render_conversation_account(ui, pal);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                let query = self.search_query.trim().to_lowercase();
                let query_folded = fold_vn_search(&query);
                let mut indices: Vec<_> = self
                    .threads
                    .iter()
                    .enumerate()
                    .filter(|(index, thread)| {
                        if query.is_empty() {
                            !self.conversation_is_hidden(thread)
                                && (!thread.messages.is_empty()
                                    || !thread.preview.is_empty()
                                    || *index == self.selected_thread_index)
                        } else {
                            matches_vn_query(&thread.name, &query, &query_folded)
                        }
                    })
                    .map(|(index, thread)| {
                        let pinned = thread.presentation.pinned
                            || crate::chat::is_pinned_in_list(
                                &thread.id,
                                thread.is_group,
                                &self.settings.pinned_threads,
                            );
                        let last_ts = thread
                            .messages
                            .last()
                            .map_or(0, |message| crate::clock::normalize_ts_ms(message.ts));
                        let activity = last_ts.max(crate::clock::normalize_ts_ms(
                            thread.presentation.last_message_ts,
                        ));
                        (index, pinned, activity)
                    })
                    .collect();
                indices.sort_by_key(|&(_, pinned, activity)| Reverse((pinned, activity)));
                if select_result && !query.is_empty() {
                    selected = indices.first().map(|&(index, _, _)| index);
                }

                if indices.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(24.0);
                        ui.label(
                            RichText::new(if query.is_empty() {
                                "Chưa có cuộc trò chuyện"
                            } else {
                                "Không tìm thấy kết quả"
                            })
                            .color(pal.text_muted),
                        );
                    });
                    return;
                }

                let now = crate::login::unix_now();
                let inbox_only = self.workspace_inbox_only(ui.ctx());
                // The list scrolls across the sidebar's right inset so its bar sits on the
                // sidebar edge instead of over the rows.
                let area = ui.available_rect_before_wrap();
                let area = area.with_max_x(area.max.x + SIDEBAR_INSET);
                let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
                // The scroll area's extra paint margin would let rows peek past the footer rule.
                list_ui.set_clip_rect(area.intersect(ui.clip_rect()));
                let ui = &mut list_ui;
                let list = egui::ScrollArea::vertical()
                    .id_salt(("conversation_list", query.as_str()))
                    .auto_shrink([false, false])
                    .show_rows(ui, ROW_HEIGHT, indices.len(), |ui, range| {
                        ui.set_max_width(ui.available_width() - SIDEBAR_INSET);
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for &(index, _, activity) in &indices[range] {
                            let thread = &self.threads[index];
                            let unread = self.unread_counts.get(&thread.id).copied().unwrap_or(0);
                            let time = workspace::format_sidebar_time(activity, now, &thread.time);
                            let response = conversation_row(
                                ui,
                                pal,
                                thread,
                                index == self.selected_thread_index && !inbox_only,
                                unread,
                                &time,
                                &self.sticker_textures,
                                &mut self.loading_stickers,
                            );
                            if response.clicked() {
                                selected = Some(index);
                            }
                        }
                    });
                let more_below =
                    list.state.offset.y + list.inner_rect.height() < list.content_size.y - 1.0;
                if more_below {
                    paint_edge_fade(ui, list.inner_rect, pal.bg_sidebar, LIST_FADE, Align::Max);
                }
            });
        });
        selected
    }

    /// The "Tin nhắn" heading with the new-chat and lock buttons, ruled off from the list.
    ///
    /// On macOS the heading sits on its own row under the traffic lights instead of beside
    /// them: the lights own the leading 78 pt of the 28 pt title-bar band, and a 20 pt title
    /// there would collide with them. The band and the title row both drag the window.
    fn render_inbox_toolbar(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        // The title starts 4 pt below the traffic-light band and keeps the design's 78 pt
        // block (24 above and below a 30 pt title line).
        let (title_top, title_bottom) = (NATIVE_TITLE_BAR_HEIGHT + 4.0, 16.0);
        let width = ui.available_width();
        let (band, _) = ui.allocate_exact_size(
            Vec2::new(
                width,
                title_top + text_style::TITLE.line_height + title_bottom,
            ),
            Sense::hover(),
        );
        self.window_drag_region(ui, band, Id::new("inbox_title_bar_drag"));
        let row = Rect::from_min_size(
            band.min + Vec2::new(0.0, title_top),
            Vec2::new(width, text_style::TITLE.line_height),
        );
        text_style::TITLE.paint_line(
            ui,
            Pos2::new(row.left() + ROW_PAD, row.top()),
            Align::Min,
            "Tin nhắn",
            pal.text_primary,
            row.width() - 2.0 * ROW_PAD - 64.0,
        );
        let mut compose = false;
        let mut lock = false;
        // `new_child` rather than `allocate_new_ui`: the latter would pull the layout cursor
        // back up to the title row, and the search field would start under the rule.
        let mut buttons = ui
            .new_child(egui::UiBuilder::new().max_rect(row.shrink2(Vec2::new(ROW_PAD - 6.0, 0.0))));
        {
            let ui = &mut buttons;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                compose = toolbar_icon_button(ui, pal, lucide::USER_PLUS, self.phone_modal_open)
                    .on_hover_text("Tìm theo số điện thoại")
                    .clicked();
                if self.shows_lock_button() {
                    lock = toolbar_icon_button(ui, pal, lucide::LOCK, false)
                        .on_hover_text(self.lock_button_tip())
                        .clicked();
                }
            });
        }
        draw_edge(ui, band.left_bottom(), band.right_bottom(), pal.border);
        if compose {
            if !self.phone_lookup_loading {
                self.phone_modal_input.clear();
                self.phone_lookup_result = None;
                self.phone_lookup_error = None;
            }
            self.phone_modal_open = true;
        }
        if lock {
            self.activate_app_lock(ui.ctx());
        }
    }

    fn render_conversation_account(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let name = if self.user_name.is_empty() {
            "Tài khoản"
        } else {
            &self.user_name
        };
        // The footer row shares a centre line with the composer's controls (which stay
        // bottom-aligned as the composer grows), so both sit on one line across the window.
        let footer = egui::Frame::none()
            .inner_margin(Margin {
                left: ROW_PAD,
                right: ROW_PAD,
                top: ROW_PAD,
                bottom: COMPOSER_CONTROL_CENTER - ROW_AVATAR / 2.0,
            })
            .show(ui, |ui| {
                // A fixed-height row: `ui.horizontal` inside this bottom-up layout reserves
                // only the default row height and then grows downward past the window edge.
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), ROW_AVATAR),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = ROW_PAD;
                        let (avatar_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(ROW_AVATAR), Sense::hover());
                        paint_avatar_tile(
                            ui.painter(),
                            avatar_rect,
                            pal,
                            name,
                            false,
                            self.user_avatar.as_deref(),
                            &self.sticker_textures,
                            &mut self.loading_stickers,
                        );
                        let title_width = (ui.available_width() - ICON_BUTTON - ROW_PAD).max(30.0);
                        // The name's 21 pt line box is centred on the 44 pt avatar.
                        let (name_box, _) = ui.allocate_exact_size(
                            Vec2::new(title_width, ROW_AVATAR),
                            Sense::hover(),
                        );
                        let style = text_style::LIST.weight(Weight::Medium);
                        style.paint_line(
                            ui,
                            Pos2::new(
                                name_box.left(),
                                name_box.center().y - style.line_height / 2.0,
                            ),
                            Align::Min,
                            name,
                            pal.text_primary,
                            title_width,
                        );
                        let menu_id = Id::new("account_settings_menu");
                        let open = dropdown::is_open(ui.ctx(), menu_id);
                        // No fill at rest; it fades in on hover and stays while the menu is open.
                        let gear = IconButton::new(Glyph::Vector(icons::Icon::Settings), "Cài đặt")
                            .size(Vec2::splat(ICON_BUTTON))
                            .rounding(8.0)
                            .selected(open)
                            .show(ui, pal)
                            .on_hover_text("Cài đặt");
                        if gear.clicked() {
                            dropdown::toggle(ui.ctx(), menu_id);
                        }
                        const TABS: [(&str, icons::Icon, SettingsTab); 5] = [
                            ("Thiết bị cuộc gọi", icons::Icon::Call, SettingsTab::Calls),
                            ("Giao diện", icons::Icon::Brush, SettingsTab::Appearance),
                            ("Thông báo", icons::Icon::Bell, SettingsTab::Notifications),
                            ("Quyền riêng tư", icons::Icon::Lock, SettingsTab::Privacy),
                            ("Tài khoản", icons::Icon::UserKey, SettingsTab::Account),
                        ];
                        let items: Vec<MenuItem> = TABS
                            .iter()
                            .map(|&(label, icon, _)| MenuItem::new(label).icon(icon))
                            .chain([MenuItem::danger("Đăng xuất")])
                            .collect();
                        match Dropdown::new(menu_id, gear.rect, &items)
                            .placement(Placement::AboveRight)
                            .min_width(SETTINGS_MENU_WIDTH)
                            .show(ui.ctx(), pal)
                        {
                            Some(index) if index < TABS.len() => {
                                self.settings_tab = TABS[index].2;
                                self.settings_modal_open = true;
                            }
                            Some(_) => self.logout_confirm_open = true,
                            None => {}
                        }
                    },
                );
            });
        let top = footer.response.rect.top();
        draw_edge(
            ui,
            Pos2::new(footer.response.rect.left(), top),
            Pos2::new(footer.response.rect.right(), top),
            pal.border,
        );
    }

    /// Selects a conversation, keeping its draft and loading an empty history on demand.
    pub(super) fn open_text_conversation(&mut self, index: usize, ctx: &egui::Context) {
        self.switch_thread_with_draft(index);
        let Some(thread) = self.threads.get(index) else {
            return;
        };
        self.set_compact_chat_open(ctx, true);
        let id = thread.id.clone();
        let is_group = thread.is_group;
        let needs_history = thread.messages.is_empty();
        let last_msg_id = thread.messages.last().map(|message| message.id.clone());
        if !self.settings.block_seen {
            if let Some(last_msg_id) = last_msg_id.filter(|id| !id.is_empty()) {
                if let Some(tx) = WORKER_TX.get() {
                    if let Err(error) = tx.send(WorkerCmd::SendSeen {
                        thread_id: id.clone(),
                        is_group,
                        last_msg_id,
                    }) {
                        logger::log_error("gui::send_seen", &error.to_string());
                    }
                }
            }
        }
        self.mark_active_thread_read_if_focused(ctx);
        if needs_history && !self.history_reached_start.contains(&id) {
            self.load_text_history(&id, is_group, 0);
        }
    }

    /// The floating conversation pill from Figma frame 997: avatar, name and a menu chevron,
    /// a divider, then the call buttons, on a white pill with a hairline ring and two soft
    /// shadows. It overlays the transcript, which scrolls under it.
    fn render_conversation_header(
        &mut self,
        parent: &mut egui::Ui,
        pal: &ThemePalette,
        compact: bool,
        area: Rect,
    ) {
        let thread = &self.threads[self.selected_thread_index];
        let thread_id = thread.id.clone();
        let is_group = thread.is_group;
        let pinned = thread.presentation.pinned
            || crate::chat::is_pinned_in_list(&thread.id, is_group, &self.settings.pinned_threads);
        let can_call = conversation_supports_calls(thread, &self.user_uin);
        let name = thread.name.clone();
        let mut call = None;
        let mut back = false;
        let mut menu_action = None;
        let mut title_bar = Vec::new();

        let band = Rect::from_min_size(area.min, Vec2::new(area.width(), HEADER_HEIGHT));
        let mut header_ui = parent.new_child(egui::UiBuilder::new().max_rect(band));
        let ui = &mut header_ui;

        let name_style = text_style::LIST.weight(Weight::Medium);
        let natural_name = ui.fonts(|fonts| {
            fonts
                .layout_job(name_style.job(
                    &name,
                    pal.text_primary,
                    egui::text::TextWrapping::no_max_width(),
                ))
                .size()
                .x
        });
        let actions = pill_actions_width(can_call);
        let fixed = pill_fixed_width(actions);
        let name_width = natural_name
            .min(PILL_NAME_MAX)
            .min(band.width() - 2.0 * CHAT_INSET - fixed)
            .max(24.0);
        // The pill eases to the new name's width instead of snapping when the conversation
        // changes; its contents are clipped to it meanwhile.
        let pill_width = ease::animate(
            ui.ctx(),
            Id::new(("conversation_pill_width", &self.user_uin)),
            fixed + name_width,
        );
        let pill = Rect::from_center_size(
            Pos2::new(band.center().x, band.top() + PILL_TOP + PILL_HEIGHT / 2.0),
            Vec2::new(pill_width, PILL_HEIGHT),
        );
        // The call group is anchored to the pill's right edge; the identity gets the rest.
        let divider_x = pill.right() - PILL_PAD_X - (actions - PILL_GAP);
        let identity_right = if can_call {
            divider_x - PILL_GAP
        } else {
            pill.right() - PILL_PAD_X
        };
        paint_header_pill(ui.painter(), pill, pal);

        // The strip above the pill and the pill's own padding drag the window; registered
        // before the controls so they keep priority.
        let strip = Rect::from_min_max(band.min, Pos2::new(band.max.x, pill.top()));
        for (index, rect) in [strip, pill].into_iter().enumerate() {
            title_bar.push(ui.interact(
                rect,
                Id::new(("conversation_header_drag", index)),
                Sense::click_and_drag(),
            ));
        }

        if compact {
            let leading = Rect::from_center_size(
                Pos2::new(band.left() + CHAT_INSET + 14.0, pill.center().y),
                Vec2::new(28.0, 24.0),
            );
            let mut leading_ui = ui.new_child(egui::UiBuilder::new().max_rect(leading));
            back = toolbar_icon_button(&mut leading_ui, pal, lucide::CHEVRON_LEFT, false)
                .on_hover_text("Về danh sách tin nhắn")
                .clicked();
        }

        // Identity: avatar, 12, name, 4, chevron. The whole group opens the conversation menu.
        // The identity only fades in; sliding it inside a pill that is itself resizing
        // read as a jolt.
        let center_y = pill.center().y;
        let identity = Rect::from_min_max(
            Pos2::new(pill.left() + PILL_PAD_X, center_y - PILL_AVATAR / 2.0),
            Pos2::new(identity_right, center_y + PILL_AVATAR / 2.0),
        );
        // With no call buttons the whole pill is the menu button, and its hover fills it.
        let menu_target = if can_call { identity } else { pill };
        let identity_response = ui
            .interact(
                menu_target,
                Id::new("conversation_menu_button"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let menu_id = Id::new(("conversation_menu", &thread_id));
        if identity_response.clicked() {
            dropdown::toggle(ui.ctx(), menu_id);
        }
        let menu_open = dropdown::is_open(ui.ctx(), menu_id);
        // Figma 701:1468: while the menu is open (or on hover) the avatar, name and chevron
        // sit on a #F6F6F6 capsule. Without call buttons that capsule is the whole pill.
        if identity_response.hovered() || menu_open {
            let (fill_rect, radius) = if can_call {
                (identity, PILL_AVATAR / 2.0)
            } else {
                (pill, pill.height() / 2.0)
            };
            ui.painter()
                .rect_filled(fill_rect, Rounding::same(radius), pal.pill_active());
        }
        let painter = ui.painter().clone();
        let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(identity));
        clipped.set_clip_rect(identity.intersect(ui.clip_rect()));
        let clipped_painter = clipped.painter().clone();
        let avatar = Rect::from_min_size(identity.min, Vec2::splat(PILL_AVATAR));
        paint_avatar_tile(
            &painter,
            avatar,
            pal,
            &name,
            is_group,
            self.threads[self.selected_thread_index].avatar.as_deref(),
            &self.sticker_textures,
            &mut self.loading_stickers,
        );
        // Frame 998 sits 2 pt into the 28 pt group; the 21 pt name line starts at its top.
        let name_left = avatar.right() + PILL_GAP;
        name_style.paint_line(
            &clipped,
            Pos2::new(name_left, identity.top() + 2.0),
            Align::Min,
            &name,
            pal.text_primary,
            name_width + 0.5,
        );
        let chevron = Rect::from_min_size(
            Pos2::new(name_left + name_width + 4.0, identity.top() + 2.0),
            Vec2::splat(PILL_CHEVRON),
        );
        icons::paint_icon_oriented(
            &clipped_painter,
            chevron,
            icons::Icon::ChevronDown,
            pal.text_secondary,
            menu_open,
        );

        let items = [
            MenuItem::new("Ẩn cuộc trò chuyện"),
            MenuItem::new(if pinned {
                "Bỏ ghim cuộc trò chuyện"
            } else {
                "Ghim cuộc trò chuyện"
            }),
        ];
        match Dropdown::new(menu_id, pill, &items).show(ui.ctx(), pal) {
            Some(0) => menu_action = Some(ConversationMenuAction::Hide),
            Some(_) => menu_action = Some(ConversationMenuAction::Pin(!pinned)),
            None => {}
        }

        if can_call {
            // Divider: 24 pt tall, centred, 12 pt after the identity group.
            painter.line_segment(
                [
                    Pos2::new(divider_x, center_y - 12.0),
                    Pos2::new(divider_x, center_y + 12.0),
                ],
                Stroke::new(1.0_f32, pill_divider(pal)),
            );
            let active = is_live_active_call(self.active_call.as_ref());
            let first = Pos2::new(divider_x + PILL_GAP, center_y - PILL_BUTTON / 2.0);
            for (index, (video, icon, title)) in [
                (false, icons::Icon::Call, "Gọi thoại"),
                (true, icons::Icon::Video, "Gọi video"),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = Rect::from_min_size(
                    first + Vec2::new(index as f32 * (PILL_BUTTON + 4.0), 0.0),
                    Vec2::splat(PILL_BUTTON),
                );
                let mut button_ui = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                let response = button_ui
                    .add_enabled_ui(!active, |ui| {
                        // Figma: 20 pt icons in #525252 inside 32 pt circular hit areas.
                        IconButton::new(Glyph::Vector(icon), title)
                            .size(Vec2::splat(PILL_BUTTON))
                            .circle()
                            .enabled(!active)
                            .show(ui, pal)
                    })
                    .inner;
                if response.on_hover_text(title).clicked() && !active {
                    call = Some(video);
                }
            }
        }

        if back {
            self.set_compact_chat_open(parent.ctx(), false);
        }
        match menu_action {
            Some(ConversationMenuAction::Pin(pin)) => {
                self.set_conversation_pinned(&thread_id, is_group, pin)
            }
            Some(ConversationMenuAction::Hide) => self.hide_conversation(&thread_id, is_group),
            None => {}
        }
        if let Some(video) = call {
            self.start_outgoing_call(
                thread_id.clone(),
                name.clone(),
                video,
                is_group,
                "Đang kết nối…".into(),
            );
        }
        for title_bar in title_bar {
            if title_bar.double_clicked() {
                self.title_bar_double_click(parent.ctx());
            } else if title_bar.drag_started_by(egui::PointerButton::Primary) {
                parent
                    .ctx()
                    .send_viewport_cmd(egui::ViewportCommand::StartDrag);
            }
        }
    }

    /// Pins or unpins a conversation locally and on the server, as the inbox menu does.
    fn set_conversation_pinned(&mut self, thread_id: &str, is_group: bool, pin: bool) {
        if pin {
            if !self
                .settings
                .pinned_threads
                .iter()
                .any(|id| id == thread_id)
            {
                self.settings.pinned_threads.push(thread_id.to_string());
            }
            self.show_toast("Đã ghim cuộc trò chuyện");
        } else {
            self.settings.pinned_threads.retain(|id| id != thread_id);
            self.show_toast("Đã bỏ ghim cuộc trò chuyện");
        }
        if let Some(thread) = self
            .threads
            .iter_mut()
            .find(|thread| thread.id == thread_id)
        {
            thread.presentation.pinned = pin;
        }
        self.settings.save();
        self.persist_threads_async();
        let command = WorkerCmd::PinThread {
            thread_id: thread_id.to_string(),
            is_group,
            pin,
        };
        if !WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
            logger::log_error("gui::pin_conversation", "worker channel closed");
        }
    }

    /// Hides a conversation locally and on the server; searching its name brings it back.
    fn hide_conversation(&mut self, thread_id: &str, is_group: bool) {
        self.settings.hidden_threads.insert(thread_id.to_string());
        if let Some(thread) = self
            .threads
            .iter_mut()
            .find(|thread| thread.id == thread_id)
        {
            thread.presentation.hidden = true;
        }
        self.settings.save();
        self.persist_threads_async();
        self.show_toast("Đã ẩn cuộc trò chuyện. Tìm theo tên để mở lại.");
        let command = WorkerCmd::HideThread {
            thread_id: thread_id.to_string(),
            is_group,
            hide: true,
        };
        if !WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
            logger::log_error("gui::hide_conversation", "worker channel closed");
        }
    }

    fn render_text_composer(
        &mut self,
        parent: &mut egui::Ui,
        pal: &ThemePalette,
        thread_id: &str,
        is_group: bool,
        can_post: bool,
    ) {
        egui::TopBottomPanel::bottom("text_composer")
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().inner_margin(Margin {
                left: CHAT_INSET - 4.0,
                right: CHAT_INSET - 4.0,
                top: 6.0,
                bottom: COMPOSER_BOTTOM,
            }))
            .show_inside(parent, |ui| {
                if !can_post {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Bạn không thể gửi tin nhắn trong nhóm này.")
                                .size(type_scale::CALLOUT)
                                .color(pal.text_muted),
                        );
                    });
                    return;
                }

                let input_id = Id::new(("text_composer", thread_id));
                if std::mem::take(&mut self.composer_focus_pending) {
                    ui.memory_mut(|memory| memory.request_focus(input_id));
                }
                let focused = ui.memory(|memory| memory.has_focus(input_id));
                let command_enter = self.settings.send_message_key == "cmd_enter";
                let ime_busy = self.ime_active || self.ime_just_committed;
                if self.pending_attachments_thread != thread_id {
                    self.pending_attachments.clear();
                    self.pending_attachments_thread = thread_id.to_string();
                }
                let nothing_focused = ui.memory(|memory| memory.focused().is_none());
                if focused || nothing_focused {
                    self.take_attachment_paste(ui.ctx());
                }
                if !self.pending_attachments.is_empty()
                    && self.image_viewer.is_none()
                    && (focused || nothing_focused)
                    && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape))
                {
                    self.pending_attachments.clear();
                }
                let submit = !ime_busy && take_send_shortcut(ui.ctx(), input_id, command_enter);
                let mut cancel_reply = false;
                let mut pick_mode = None;
                let mut remove_attachment = None;
                if let Some(count) = self.conversation_uploads.get(thread_id).copied() {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.add(egui::Spinner::new().size(12.0).color(pal.text_muted));
                        ui.label(
                            RichText::new(format!("Đang gửi {count} tệp…"))
                                .size(type_scale::CAPTION)
                                .color(pal.text_muted),
                        );
                    });
                    ui.add_space(4.0);
                }
                let surface = ui.painter().add(egui::Shape::Noop);
                let composer = egui::Frame::none()
                    // The send side matches the vertical padding so the button sits evenly in
                    // the bar's rounded end.
                    .inner_margin(Margin {
                        left: COMPOSER_PAD_X,
                        right: COMPOSER_PAD_X,
                        top: COMPOSER_PAD_Y,
                        bottom: COMPOSER_PAD_Y,
                    })
                    .show(ui, |ui| {
                        if let Some(quoted) = &self.replying_to {
                            let preview =
                                crate::chat::quote_preview_text(quoted).replace('\n', " ");
                            ui.horizontal(|ui| {
                                ui.add_space(10.0);
                                ui.add_sized(
                                    [(ui.available_width() - 32.0).max(40.0), 24.0],
                                    egui::Label::new(
                                        RichText::new(format!("Trả lời · {preview}"))
                                            .size(type_scale::CALLOUT)
                                            .color(pal.text_secondary),
                                    )
                                    .truncate(),
                                );
                                cancel_reply = toolbar_icon_button(ui, pal, lucide::X, false)
                                    .on_hover_text("Bỏ trả lời")
                                    .clicked();
                            });
                        }
                        if !self.pending_attachments.is_empty() {
                            remove_attachment =
                                pending_attachment_strip(ui, pal, &self.pending_attachments);
                        }
                        let row_width = ui.available_width();
                        // Two attachment buttons, the divider gaps, and the trailing send button.
                        let reserved = 2.0 * COMPOSER_ATTACH
                            + COMPOSER_CONTROL
                            + COMPOSER_ATTACH_GAP
                            + 3.0 * COMPOSER_GAP;
                        let width = (row_width - reserved).max(20.0);
                        let text_width = (width - ui.spacing().scroll.bar_width).max(20.0);
                        let font = FontId::proportional(type_scale::BODY);
                        // One line of text sits exactly in the middle of the 32 pt control line.
                        let line_height = ui.fonts(|fonts| fonts.row_height(&font));
                        let margin = Margin::symmetric(
                            0.0,
                            ((COMPOSER_CONTROL - line_height) / 2.0).max(0.0),
                        );
                        let text_height = ui.fonts(|fonts| {
                            fonts
                                .layout(
                                    self.input_message.clone(),
                                    font.clone(),
                                    pal.text_primary,
                                    text_width,
                                )
                                .size()
                                .y
                        });
                        let height = (text_height + margin.sum().y).clamp(COMPOSER_CONTROL, 120.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_width, height),
                            Layout::left_to_right(Align::Max),
                            |ui| {
                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                let can_attach = self.pending_attachments.len()
                                    < attachments::MAX_PENDING_ATTACHMENTS;
                                for (index, (icon, label, mode)) in [
                                    (
                                        icons::Icon::Images,
                                        "Gửi ảnh",
                                        attachments::PickMode::Images,
                                    ),
                                    (
                                        icons::Icon::Paperclip,
                                        "Đính kèm tệp",
                                        attachments::PickMode::Files,
                                    ),
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    if index > 0 {
                                        ui.add_space(COMPOSER_ATTACH_GAP);
                                    }
                                    // A 28 pt button centred in the 32 pt control line, so it
                                    // lines up with the text and the send button.
                                    let (slot, _) = ui.allocate_exact_size(
                                        Vec2::new(COMPOSER_ATTACH, COMPOSER_CONTROL),
                                        Sense::hover(),
                                    );
                                    let mut slot_ui = ui.new_child(
                                        egui::UiBuilder::new().max_rect(Rect::from_center_size(
                                            slot.center(),
                                            Vec2::splat(COMPOSER_ATTACH),
                                        )),
                                    );
                                    let response = IconButton::new(Glyph::Vector(icon), label)
                                        .size(Vec2::splat(COMPOSER_ATTACH))
                                        .glyph_size(COMPOSER_ATTACH_ICON)
                                        .rounding(8.0)
                                        .color(pal.text_muted)
                                        .enabled(can_attach)
                                        .show(&mut slot_ui, pal)
                                        .on_hover_text(label)
                                        .on_disabled_hover_text("Đã đạt giới hạn tệp đính kèm");
                                    if response.clicked() {
                                        pick_mode = Some(mode);
                                    }
                                }
                                ui.add_space(COMPOSER_GAP);
                                let (_, divider) =
                                    ui.allocate_space(Vec2::new(0.0, COMPOSER_CONTROL));
                                icons::paint_composer_divider(
                                    ui.painter(),
                                    divider.center(),
                                    pill_divider(pal),
                                );
                                ui.add_space(COMPOSER_GAP);

                                let hint = if self.pending_attachments.is_empty() {
                                    "Nhập tin nhắn…"
                                } else {
                                    "Thêm chú thích…"
                                };
                                let hint_color = if pal.is_dark {
                                    pal.text_muted
                                } else {
                                    neutral::N400
                                };
                                let input = egui::ScrollArea::vertical()
                                    .id_salt(("composer_input_scroll", thread_id))
                                    .max_width(width)
                                    .min_scrolled_height(height)
                                    .max_height(height)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut self.input_message)
                                                .id(input_id)
                                                .frame(false)
                                                .font(font.clone())
                                                .desired_rows(1)
                                                .desired_width(text_width)
                                                .margin(margin)
                                                .hint_text(
                                                    RichText::new(hint)
                                                        .font(font.clone())
                                                        .color(hint_color)
                                                        .extra_letter_spacing(-0.28),
                                                ),
                                        )
                                    })
                                    .inner;
                                ui.add_space(COMPOSER_GAP);
                                let can_send = (!self.input_message.trim().is_empty()
                                    || !self.pending_attachments.is_empty())
                                    && !ime_busy;
                                // Fades between disabled and ready as a message is typed or
                                // cleared. Centred on its outline's box like the other icons.
                                let clicked = IconButton::new(
                                    Glyph::Vector(icons::Icon::Send),
                                    "Gửi tin nhắn",
                                )
                                .size(Vec2::splat(COMPOSER_CONTROL))
                                .glyph_size(COMPOSER_SEND_ICON)
                                .rounding(COMPOSER_SEND_RADIUS)
                                .primary()
                                .enabled(can_send)
                                .show(ui, pal)
                                .on_hover_text(if command_enter {
                                    "Ctrl+Enter hoặc ⌘+Enter để gửi"
                                } else {
                                    "Enter để gửi · Shift+Enter để xuống dòng"
                                })
                                .on_disabled_hover_text(if ime_busy {
                                    "Đang soạn ký tự…"
                                } else {
                                    "Nhập tin nhắn hoặc đính kèm tệp để gửi"
                                })
                                .clicked();
                                (input, clicked)
                            },
                        )
                        .inner
                    });
                let ring = if focused {
                    pal.focus_ring()
                } else if pal.is_dark {
                    pal.outline()
                } else {
                    Color32::from_gray(223)
                };
                ui.painter().set(
                    surface,
                    floating_surface_shape(
                        composer.response.rect,
                        COMPOSER_RADIUS,
                        pal,
                        pal.bg_input,
                        ring,
                    ),
                );
                let (input, clicked) = composer.inner;
                if cancel_reply {
                    self.replying_to = None;
                }
                if let Some(index) = remove_attachment {
                    self.pending_attachments.remove(index);
                    input.request_focus();
                }
                if let Some(mode) = pick_mode {
                    self.pick_composer_attachments(thread_id, mode);
                }
                if submit || clicked {
                    if self.pending_attachments.is_empty() {
                        self.send_conversation_text(thread_id, is_group);
                    } else {
                        self.send_conversation_attachments(thread_id, is_group);
                    }
                    input.request_focus();
                }
            });
    }

    /// Queues a pasted screenshot or copied files instead of pasting their names as text.
    /// The clipboard is read on the worker; pasted text that turns out not to be files
    /// comes back through `GuiEvent::ClipboardAttachmentsRead` and is re-inserted.
    fn take_attachment_paste(&mut self, ctx: &egui::Context) {
        let (bare_shortcut, file_names) = ctx.input(|input| {
            let bare_shortcut = input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key { key: Key::V, pressed: true, modifiers, .. }
                        if modifiers.command
                )
            });
            let file_names = input.events.iter().find_map(|event| match event {
                egui::Event::Paste(text) if attachments::looks_like_copied_file_names(text) => {
                    Some(text.clone())
                }
                _ => None,
            });
            (bare_shortcut, file_names)
        });
        if !bare_shortcut && file_names.is_none() {
            return;
        }
        if file_names.is_some() {
            ctx.input_mut(|input| {
                input
                    .events
                    .retain(|event| !matches!(event, egui::Event::Paste(_)))
            });
        }
        let command = WorkerCmd::ReadClipboardAttachments {
            fallback_text: file_names.clone(),
        };
        if !WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
            if let Some(text) = file_names {
                self.input_message.push_str(&text);
            }
        }
    }

    fn pick_composer_attachments(&mut self, thread_id: &str, mode: attachments::PickMode) {
        let command = WorkerCmd::PickAttachments {
            mode,
            conversation: Some((self.user_uin.clone(), thread_id.to_string())),
        };
        if !WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
            self.show_toast("Không mở được hộp chọn tệp. Vui lòng thử lại.");
        }
    }

    /// Sends the queued files; the composer text goes out as the first photo's caption.
    fn send_conversation_attachments(&mut self, thread_id: &str, is_group: bool) {
        let paths: Vec<std::path::PathBuf> = self
            .pending_attachments
            .iter()
            .map(|item| item.path.clone())
            .collect();
        let count = paths.len();
        let command = WorkerCmd::SendAttachments {
            to_id: thread_id.to_string(),
            is_group,
            paths,
            caption: self.input_message.trim().to_string(),
            original_hd: self.send_hd_original,
        };
        if WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
            self.pending_attachments.clear();
            self.input_message.clear();
            self.save_current_draft();
            *self
                .conversation_uploads
                .entry(thread_id.to_string())
                .or_default() += count;
        } else {
            self.show_toast("Không thể gửi tệp. Vui lòng thử lại.");
        }
    }

    /// Queues files dropped on the window and dims the conversation while files hover it.
    fn handle_file_drop(&mut self, ui: &egui::Ui, pal: &ThemePalette, area: Rect) {
        let (hovering, dropped) = ui.input(|input| {
            (
                !input.raw.hovered_files.is_empty(),
                input
                    .raw
                    .dropped_files
                    .iter()
                    .filter_map(|file| file.path.clone())
                    .collect::<Vec<_>>(),
            )
        });
        if !dropped.is_empty() {
            let command = WorkerCmd::PrepareAttachments { paths: dropped };
            if !WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
                self.show_toast("Không thêm được tệp. Vui lòng thử lại.");
            }
        }
        if !hovering {
            return;
        }
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::new("conversation_file_drop"),
        ));
        painter.rect_filled(
            area,
            Rounding::ZERO,
            pal.bg_chat_canvas.gamma_multiply(0.92),
        );
        let target = area.shrink(16.0);
        painter.rect_stroke(
            target,
            Rounding::same(radius::CARD),
            Stroke::new(1.5_f32, pal.border_strong()),
        );
        painter.text(
            target.center() - Vec2::new(0.0, 14.0),
            egui::Align2::CENTER_CENTER,
            lucide::IMAGE,
            FontId::proportional(28.0),
            pal.text_secondary,
        );
        painter.text(
            target.center() + Vec2::new(0.0, 18.0),
            egui::Align2::CENTER_CENTER,
            "Thả vào đây để gửi",
            FontId::new(type_scale::BODY, font_family_semibold()),
            pal.text_primary,
        );
    }

    fn send_conversation_text(&mut self, thread_id: &str, is_group: bool) {
        let text = self.input_message.trim();
        if text.is_empty() {
            return;
        }
        let command = if let Some(quoted) = &self.replying_to {
            WorkerCmd::SendQuote {
                to_id: thread_id.to_string(),
                text: text.to_string(),
                quoted: quoted.clone(),
                is_group,
            }
        } else {
            WorkerCmd::SendMessage {
                to_id: thread_id.to_string(),
                text: text.to_string(),
                is_group,
            }
        };
        if WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
            self.input_message.clear();
            self.replying_to = None;
            self.save_current_draft();
        } else {
            self.show_toast("Không thể gửi tin nhắn. Vui lòng thử lại.");
        }
    }

    fn render_text_history(&mut self, parent: &mut egui::Ui, pal: &ThemePalette, thread_id: &str) {
        let ctx = parent.ctx().clone();
        let thread = &self.threads[self.selected_thread_index];
        let limit = if self.chat_render_window.0 == thread_id {
            self.chat_render_window.1
        } else {
            CHAT_RENDER_STEP
        };
        let start = thread.messages.len().saturating_sub(limit);
        let has_older = start > 0 || !self.history_reached_start.contains(thread_id);
        let loading = self.conversation_history_pending.contains(thread_id);
        let scroll_to_end = std::mem::take(&mut self.force_scroll_to_bottom);
        let mut load_older = false;
        let mut event = None;
        let is_group = thread.is_group;
        let have = thread.messages.len();
        let now = chrono::Local::now().naive_local();
        let arrivals = message_arrivals(&ctx, thread_id, &thread.messages);
        let travel = ease::travel(&ctx);
        let mut photos = PhotoFetch {
            textures: &self.sticker_textures,
            loading: &mut self.loading_stickers,
            failed: &self.failed_stickers,
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show_inside(parent, |ui| {
                let mut rendered_y = 0.0;
                let transcript = egui::ScrollArea::vertical()
                    .id_salt(("text_history", &self.user_uin, thread_id))
                    .auto_shrink([false, false])
                    .animated(self.settings.animations_enabled)
                    .stick_to_bottom(true)
                    .show_viewport(ui, |ui, viewport| {
                        rendered_y = viewport.top();
                        ui.add_space(HEADER_HEIGHT + TRANSCRIPT_TOP);
                        if has_older {
                            ui.vertical_centered(|ui| {
                                load_older = ui
                                    .add_enabled(
                                        !loading,
                                        egui::Button::new(
                                            RichText::new(if loading {
                                                "Đang tải…"
                                            } else if have == 0 {
                                                "Tải tin nhắn"
                                            } else {
                                                "Tải tin cũ"
                                            })
                                            .color(pal.text_secondary)
                                            .size(type_scale::CALLOUT),
                                        )
                                        .frame(false),
                                    )
                                    .clicked();
                            });
                        }
                        if thread.messages.is_empty() {
                            if !loading {
                                ui.add_space(30.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("Chưa có tin nhắn").color(pal.text_muted),
                                    );
                                });
                            }
                            return;
                        }
                        // The scroll area spans the whole panel so its bar sits on the panel's
                        // right edge; the column inset lives inside the scrolled content.
                        let inset =
                            ((ui.available_width() - MESSAGE_COLUMN_MAX) / 2.0).max(CHAT_INSET);
                        egui::Frame::none()
                            .inner_margin(Margin::symmetric(inset, 0.0))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let visible = &thread.messages[start..];
                                let latest_outgoing = thread
                                    .messages
                                    .iter()
                                    .rev()
                                    .find(|message| message.is_outgoing)
                                    .map(|message| message.id.as_str());
                                let mut previous_ts = None;
                                for (index, message) in visible.iter().enumerate() {
                                    let ts = crate::clock::normalize_ts_ms(message.ts);
                                    let starts_section =
                                        ts > 0 && starts_new_section(previous_ts, ts);
                                    let previous = index.checked_sub(1).map(|i| &visible[i]);
                                    let place = RunPlace {
                                        first: starts_section
                                            || !previous.is_some_and(|previous| {
                                                same_message_group(previous, message)
                                            }),
                                        last: !visible
                                            .get(index + 1)
                                            .is_some_and(|next| same_message_group(message, next)),
                                    };
                                    if starts_section {
                                        if let Some(date) = crate::clock::local_datetime(ts) {
                                            if index > 0 {
                                                ui.add_space(SECTION_ABOVE);
                                            }
                                            let new_day = !previous_ts.is_some_and(|previous| {
                                                same_local_day(previous, ts)
                                            });
                                            paint_section_label(
                                                ui,
                                                pal,
                                                &section_label(date.naive_local(), now, new_day),
                                            );
                                            ui.add_space(SECTION_BELOW);
                                        }
                                    } else if index > 0 {
                                        ui.add_space(if place.first { RUN_BREAK } else { RUN_GAP });
                                    }
                                    if ts > 0 {
                                        previous_ts = Some(ts);
                                    }
                                    let latest = latest_outgoing == Some(message.id.as_str());
                                    // A message that just arrived fades in and rises 6 pt.
                                    let entrance = arrivals
                                        .iter()
                                        .find(|(id, _)| *id == message.id)
                                        .map_or(1.0, |&(_, started)| {
                                            ease::since(ui.ctx(), started)
                                        });
                                    let action = ui
                                        .scope(|ui| {
                                            ui.set_opacity(entrance);
                                            let lift = egui::emath::TSTransform::from_translation(
                                                Vec2::new(
                                                    0.0,
                                                    MESSAGE_RISE * (1.0 - entrance) * travel,
                                                ),
                                            );
                                            ui.with_visual_transform(lift, |ui| {
                                                message_bubble(
                                                    ui,
                                                    pal,
                                                    thread,
                                                    message,
                                                    place,
                                                    latest,
                                                    &mut photos,
                                                )
                                            })
                                            .inner
                                        })
                                        .inner;
                                    if let Some(action) = action {
                                        event = Some(action);
                                    }
                                }
                            });
                        ui.add_space(12.0);
                    });
                ctx.data_mut(|data| {
                    let probe_id = Id::new("macos_chat_scroll_probe");
                    if data.get_temp::<f32>(probe_id).is_some() {
                        data.insert_temp(probe_id, rendered_y);
                    }
                });
                // ScrollArea resolves the bottom after laying out the bubbles. Repaint the
                // measured offset in the same frame so switching chats needs no blank frames.
                if let Some(target_y) = workspace::compute_chat_scroll_resync(
                    scroll_to_end,
                    false,
                    rendered_y,
                    transcript.state.offset.y,
                    transcript.content_size.y,
                    transcript.inner_rect.height(),
                ) {
                    workspace::sync_chat_scroll_bottom_pass(
                        &ctx,
                        transcript.id,
                        target_y,
                        transcript.state.offset.x,
                    );
                }
                let fade_strength = (rendered_y / TRANSCRIPT_TOP).clamp(0.0, 1.0);
                if fade_strength > 0.0 {
                    paint_edge_fade(
                        ui,
                        transcript.inner_rect,
                        pal.bg_chat_canvas.gamma_multiply(fade_strength),
                        HEADER_HEIGHT,
                        Align::Min,
                    );
                }
            });
        if load_older {
            if have > 0 {
                self.chat_render_window = (thread_id.to_string(), limit + CHAT_RENDER_STEP);
                ctx.request_repaint();
            }
            if start == 0 {
                self.load_text_history(thread_id, is_group, have);
            }
        }
        match event {
            Some(BubbleEvent::Reply(message)) => {
                self.replying_to = Some(*message);
                ctx.memory_mut(|memory| {
                    memory.request_focus(Id::new(("text_composer", thread_id)))
                });
            }
            Some(BubbleEvent::OpenPhoto(photo)) => self.open_photo_viewer(photo),
            Some(BubbleEvent::SavePhoto { url, file_name }) => self.save_media(url, file_name),
            Some(BubbleEvent::DownloadFile(file)) => {
                let command = WorkerCmd::DownloadFile {
                    url: file.url,
                    file_name: file.name,
                    download_dir: self.settings.download_dir.clone(),
                };
                if WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
                    self.show_toast("Đang tải tập tin…");
                } else {
                    self.show_toast("Không thể tải tập tin. Vui lòng thử lại.");
                }
            }
            Some(BubbleEvent::PreviewFile(file)) => {
                let key = format!(
                    "file:{}:{thread_id}:{}",
                    self.user_uin,
                    crate::crypto::md5_hex(&file.url)
                );
                self.doc_viewer = Some((key.clone(), file.name.clone()));
                if !self.doc_previews.contains_key(&key)
                    && self.doc_preview_loading.insert(key.clone())
                {
                    self.doc_preview_errors.remove(&key);
                    let command = WorkerCmd::FetchDocPreview {
                        msg_id: key.clone(),
                        url: file.url,
                        file_name: file.name,
                    };
                    if !WORKER_TX.get().is_some_and(|tx| tx.send(command).is_ok()) {
                        self.doc_preview_loading.remove(&key);
                        self.doc_preview_errors
                            .insert(key, "Không thể tải bản xem trước. Vui lòng thử lại.".into());
                    }
                }
            }
            None => {}
        }
    }

    /// Opens the in-app viewer on `photo`; the viewer then gathers the conversation's other
    /// photos for arrow-key browsing.
    fn open_photo_viewer(&mut self, photo: PhotoTarget) {
        let hd_tex_key = self.request_hd_texture(&photo.full_url);
        self.image_viewer = Some(ImageViewerModal {
            tex_key: photo.tex_key,
            hd_tex_key,
            full_url: photo.full_url,
            title: photo.title,
            sender: photo.sender,
            time: photo.time,
            zoom: 1.0,
            pan: Vec2::ZERO,
            gallery: Vec::new(),
            gallery_index: 0,
        });
    }

    fn load_text_history(&mut self, thread_id: &str, is_group: bool, have: usize) {
        if self.conversation_history_pending.contains(thread_id) {
            return;
        }
        if WORKER_TX.get().is_some_and(|tx| {
            tx.send(WorkerCmd::LoadGroupHistory {
                group_id: thread_id.to_string(),
                is_group,
                have,
            })
            .is_ok()
        }) {
            self.conversation_history_pending
                .insert(thread_id.to_string());
        } else {
            self.show_toast("Không tải được tin nhắn. Vui lòng thử lại.");
        }
    }
}

fn conversation_supports_calls(thread: &Thread, self_id: &str) -> bool {
    !thread.name.contains("Cloud của tôi")
        && (thread.is_group
            || (thread.id != self_id
                && !crate::chat::is_system_or_oa_thread(&thread.id, &thread.name)))
}

fn take_send_shortcut(ctx: &egui::Context, input_id: Id, command_enter: bool) -> bool {
    if !ctx.memory(|memory| memory.has_focus(input_id)) {
        return false;
    }
    ctx.input_mut(|input| {
        let before = input.events.len();
        input.events.retain(|event| {
            !matches!(
                event,
                egui::Event::Key { key: Key::Enter, modifiers, pressed: true, .. }
                    if !modifiers.shift
                        && !modifiers.alt
                        && (modifiers.command || modifiers.ctrl) == command_enter
            )
        });
        input.events.len() < before
    })
}

fn semibold(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, font_family_semibold()))
        .color(color)
}

/// Thumbnails of the files waiting to be sent; returns the index whose remove button was
/// clicked.
fn pending_attachment_strip(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    items: &[attachments::PendingAttachment],
) -> Option<usize> {
    let mut remove = None;
    egui::ScrollArea::horizontal()
        .id_salt("composer_attachment_strip")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                for (index, item) in items.iter().enumerate() {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::splat(ATTACHMENT_TILE), Sense::hover());
                    let rounding = Rounding::same(10.0);
                    match (&item.thumb, item.dims) {
                        (Some(thumb), Some((width, height))) => {
                            egui::Image::new(thumb)
                                .uv(square_crop_uv(width, height))
                                .rounding(rounding)
                                .paint_at(ui, rect);
                            ui.painter().rect_stroke(
                                rect,
                                rounding,
                                Stroke::new(1.0_f32, pal.border),
                            );
                        }
                        _ => {
                            ui.painter().rect_filled(rect, rounding, pal.bg_input_track);
                            ui.painter().text(
                                rect.center() - Vec2::new(0.0, 6.0),
                                egui::Align2::CENTER_CENTER,
                                lucide::FILE_TEXT,
                                FontId::proportional(18.0),
                                pal.text_secondary,
                            );
                            let extension = item
                                .path
                                .extension()
                                .and_then(|extension| extension.to_str())
                                .unwrap_or("")
                                .to_uppercase();
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 14.0),
                                egui::Align2::CENTER_CENTER,
                                extension,
                                FontId::proportional(type_scale::CAPTION - 1.0),
                                pal.text_muted,
                            );
                        }
                    }
                    let name = item
                        .path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("tập tin");
                    response.on_hover_text(name);

                    let close = Rect::from_center_size(
                        rect.right_top() + Vec2::new(-9.0, 9.0),
                        Vec2::splat(18.0),
                    );
                    let close_response = ui
                        .interact(close, Id::new(("remove_attachment", index)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Bỏ tệp này");
                    let fill = if close_response.hovered() {
                        Color32::from_black_alpha(210)
                    } else {
                        Color32::from_black_alpha(150)
                    };
                    ui.painter()
                        .circle_filled(close.center(), close.width() / 2.0, fill);
                    ui.painter().text(
                        close.center(),
                        egui::Align2::CENTER_CENTER,
                        lucide::X,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                    if close_response.clicked() {
                        remove = Some(index);
                    }
                }
            });
        });
    ui.add_space(2.0);
    remove
}

/// Texture coordinates that crop a `width` × `height` image to its centred square.
fn square_crop_uv(width: u32, height: u32) -> Rect {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    if width > height {
        let inset = (1.0 - height / width) / 2.0;
        Rect::from_min_max(Pos2::new(inset, 0.0), Pos2::new(1.0 - inset, 1.0))
    } else {
        let inset = (1.0 - width / height) / 2.0;
        Rect::from_min_max(Pos2::new(0.0, inset), Pos2::new(1.0, 1.0 - inset))
    }
}

/// The largest rect with a `width` × `height` image's proportions, centred inside `bounds`.
fn contain_rect(width: f32, height: f32, bounds: Rect) -> Rect {
    let scale = (bounds.width() / width.max(1.0)).min(bounds.height() / height.max(1.0));
    let size = Vec2::new(width.max(1.0) * scale, height.max(1.0) * scale);
    if (size - bounds.size()).length() < 0.5 {
        bounds
    } else {
        Rect::from_center_size(bounds.center(), size)
    }
}

/// Width of the call group with its divider: 12, a hairline Figma counts as 0 wide, 12,
/// then two 32 pt buttons 4 apart.
fn pill_actions_width(can_call: bool) -> f32 {
    if can_call {
        PILL_GAP + PILL_GAP + 2.0 * PILL_BUTTON + 4.0
    } else {
        0.0
    }
}

/// Everything in the pill except the name: padding, avatar, gaps, chevron and actions.
fn pill_fixed_width(actions: f32) -> f32 {
    2.0 * PILL_PAD_X + PILL_AVATAR + PILL_GAP + 4.0 + PILL_CHEVRON + actions
}

/// The pill's divider: #EBEBEB in the design, a touch lighter than the list rules.
fn pill_divider(pal: &ThemePalette) -> Color32 {
    if pal.is_dark {
        pal.outline()
    } else {
        Color32::from_gray(235)
    }
}

/// Chosen from the conversation pill's menu.
enum ConversationMenuAction {
    Pin(bool),
    Hide,
}

/// Figma frame 997's surface: white, fully rounded, with
/// `0 0 0 1px rgba(0,0,0,.09), 0 2px 4px -1px rgba(0,0,0,.06), 0 6px 8px -1px rgba(0,0,0,.06)`.
fn paint_header_pill(painter: &egui::Painter, rect: Rect, pal: &ThemePalette) {
    paint_floating_surface(painter, rect, rect.height() / 2.0, pal);
}

/// Width of the settings menu (Figma 701:1453).
const SETTINGS_MENU_WIDTH: f32 = 180.0;

fn draw_edge(ui: &egui::Ui, start: Pos2, end: Pos2, color: Color32) {
    ui.painter_at(Rect::from_two_pos(start, end).expand(1.0))
        .line_segment([start, end], Stroke::new(1.0_f32, color));
}

#[allow(clippy::too_many_arguments)]
fn paint_avatar_tile(
    painter: &egui::Painter,
    rect: Rect,
    pal: &ThemePalette,
    name: &str,
    is_group: bool,
    avatar: Option<&str>,
    textures: &HashMap<String, TextureHandle>,
    loading: &mut HashSet<String>,
) {
    if let Some(avatar) = avatar {
        paint_user_avatar(
            painter,
            rect.center(),
            rect.width() * 0.5,
            name,
            is_group,
            Some(avatar),
            textures,
            loading,
        );
    } else {
        let fill = if pal.is_dark {
            neutral::N600
        } else {
            neutral::N300
        };
        painter.circle_filled(rect.center(), rect.width() * 0.5, fill);
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            avatar_initials(name),
            FontId::new(rect.width() * 0.36, font_family_semibold()),
            if pal.is_dark {
                neutral::N100
            } else {
                neutral::N700
            },
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn conversation_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    thread: &Thread,
    selected: bool,
    unread: usize,
    time: &str,
    textures: &HashMap<String, egui::TextureHandle>,
    loading: &mut HashSet<String>,
) -> egui::Response {
    let (_, rect) = ui.allocate_space(Vec2::new(ui.available_width(), ROW_HEIGHT));
    let response = ui.interact(rect, ui.make_persistent_id(&thread.id), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            true,
            selected,
            &thread.name,
        )
    });
    // Hover is immediate; only selection moves.
    let hover = if response.hovered() { 1.0 } else { 0.0 };
    let rounding = Rounding::same(radius::CARD);
    if selected {
        ui.painter().rect_filled(rect, rounding, pal.bg_selected);
    } else if hover > 0.0 {
        ui.painter()
            .rect_filled(rect, rounding, pal.row_hover().gamma_multiply(hover));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            rounding,
            Stroke::new(1.0_f32, pal.focus_ring()),
        );
    }

    let narrow = rect.width() < 200.0;
    let avatar = Rect::from_min_size(
        rect.min + Vec2::new(ROW_PAD, ROW_PAD + 3.0),
        Vec2::splat(ROW_AVATAR),
    );
    paint_avatar_tile(
        ui.painter(),
        avatar,
        pal,
        &thread.name,
        thread.is_group,
        thread.avatar.as_deref(),
        textures,
        loading,
    );
    let left = avatar.right() + ROW_PAD;
    let right = rect.right() - ROW_PAD;
    if !selected && hover < 0.5 {
        draw_edge(
            ui,
            Pos2::new(left, rect.bottom() - 0.5),
            Pos2::new(right, rect.bottom() - 0.5),
            pal.border,
        );
    }

    // Two 21 pt line boxes 8 pt apart, starting at the row's 16 pt top padding.
    let style = text_style::LIST;
    let first_line = rect.top() + ROW_PAD;
    let second_line = first_line + style.line_height + LINE_GAP;
    let time_width = if narrow || time.is_empty() {
        0.0
    } else {
        style
            .paint_line(
                ui,
                Pos2::new(right, first_line),
                Align::Max,
                time,
                pal.timestamp(selected),
                right - left,
            )
            .width()
            + 12.0
    };
    let dot = if unread > 0 { 8.0 + 10.0 } else { 0.0 };
    let name_style = style.weight(if unread > 0 {
        Weight::SemiBold
    } else {
        Weight::Medium
    });
    let name_rect = name_style.paint_line(
        ui,
        Pos2::new(left, first_line),
        Align::Min,
        &thread.name,
        pal.text_primary,
        right - time_width - left - dot,
    );
    if unread > 0 {
        ui.painter().circle_filled(
            Pos2::new(
                name_rect.right() + 8.0 + 5.0,
                first_line + style.line_height / 2.0,
            ),
            5.0,
            pal.unread_dot(),
        );
    }

    let preview = thread.sidebar_preview();
    let preview = if preview.trim().is_empty() {
        if thread.is_group {
            "Nhóm"
        } else {
            "Liên hệ"
        }
    } else {
        &preview
    };
    style.paint_line(
        ui,
        Pos2::new(left, second_line),
        Align::Min,
        preview,
        pal.text_secondary,
        right - left,
    );
    if unread > 0 {
        response.on_hover_text(format!("{unread} tin nhắn chưa đọc"))
    } else {
        response
    }
}

/// Fades the top (`Align::Min`) or bottom (`Align::Max`) `height` of a scrolled `area`
/// into `background`, so content dissolves at the edge instead of being cut off.
fn paint_edge_fade(ui: &egui::Ui, area: Rect, background: Color32, height: f32, edge: Align) {
    const STEPS: usize = 12;
    let height = height.min(area.height() / 3.0);
    let (from, to) = match edge {
        Align::Min => (area.top(), area.top() + height),
        _ => (area.bottom(), area.bottom() - height),
    };
    let mut mesh = egui::Mesh::default();
    mesh.reserve_vertices(2 * (STEPS + 1));
    mesh.reserve_triangles(2 * STEPS);
    for step in 0..=STEPS {
        let progress = step as f32 / STEPS as f32;
        let y = egui::lerp(from..=to, progress);
        let color = background.gamma_multiply(edge_fade_opacity(progress));
        mesh.colored_vertex(Pos2::new(area.left(), y), color);
        mesh.colored_vertex(Pos2::new(area.right(), y), color);
        if step > 0 {
            let start = 2 * (step as u32 - 1);
            mesh.add_triangle(start, start + 1, start + 2);
            mesh.add_triangle(start + 1, start + 3, start + 2);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

fn edge_fade_opacity(progress: f32) -> f32 {
    1.0 - progress * progress * (3.0 - 2.0 * progress)
}

/// How far a newly arrived message rises as it fades in.
const MESSAGE_RISE: f32 = 6.0;

/// What the transcript last showed, to tell newly arrived messages from history.
#[derive(Clone, Default)]
struct Timeline {
    thread: String,
    last_id: Option<String>,
    count: usize,
    /// Messages still easing in, with the egui time they arrived.
    entering: Vec<(String, f64)>,
}

/// Messages appended to the open conversation since the last frame start easing in.
/// Opening a conversation, loading older history above, or the server replacing a sent
/// message's id does not animate. Returns the messages still entering.
fn message_arrivals(
    ctx: &egui::Context,
    thread_id: &str,
    messages: &[ChatMessage],
) -> Vec<(String, f64)> {
    let id = Id::new("timeline_arrivals");
    let now = ctx.input(|input| input.time);
    let last_id = messages.last().map(|message| message.id.clone());
    let mut timeline = ctx
        .data(|data| data.get_temp::<Timeline>(id))
        .filter(|timeline| timeline.thread == thread_id)
        .unwrap_or_else(|| Timeline {
            thread: thread_id.to_string(),
            last_id: last_id.clone(),
            count: messages.len(),
            entering: Vec::new(),
        });
    if timeline.count > 0 && messages.len() > timeline.count && last_id != timeline.last_id {
        let after = timeline.last_id.as_ref().and_then(|previous| {
            messages
                .iter()
                .rposition(|message| &message.id == previous)
                .map(|index| index + 1)
        });
        if let Some(after) = after {
            timeline.entering.extend(
                messages[after..]
                    .iter()
                    .map(|message| (message.id.clone(), now)),
            );
        }
    }
    timeline.last_id = last_id;
    timeline.count = messages.len();
    let duration = f64::from(ease::Motion::current(ctx).duration());
    timeline
        .entering
        .retain(|(_, started)| now - started < duration);
    let entering = timeline.entering.clone();
    ctx.data_mut(|data| data.insert_temp(id, timeline));
    entering
}

/// Whether two timestamps (ms) fall on the same local calendar day.
fn same_local_day(first_ms: i64, second_ms: i64) -> bool {
    let day = |ms| crate::clock::local_datetime(ms).map(|date| date.date_naive());
    day(first_ms) == day(second_ms)
}

/// Whether a message at `ts` (ms) opens a new timestamped section: the first message, a
/// new calendar day, or a pause of at least an hour.
fn starts_new_section(previous_ts: Option<i64>, ts: i64) -> bool {
    let Some(previous_ts) = previous_ts else {
        return true;
    };
    ts - previous_ts >= SESSION_BREAK_MS || !same_local_day(previous_ts, ts)
}

/// A section heading: the day (only when the day changes) and the time.
#[derive(Debug, PartialEq)]
struct SectionLabel {
    day: Option<String>,
    time: String,
}

/// Names the section starting at `at`: "Hôm nay", "Hôm qua", "T2, 12/10" or "12/10/2025"
/// for a new day, and just the time for a pause within the same day.
fn section_label(
    at: chrono::NaiveDateTime,
    now: chrono::NaiveDateTime,
    new_day: bool,
) -> SectionLabel {
    use chrono::Datelike;

    let time = at.format("%H:%M").to_string();
    if !new_day {
        return SectionLabel { day: None, time };
    }
    let days_ago = (now.date() - at.date()).num_days();
    let day = if days_ago == 0 {
        "Hôm nay".to_string()
    } else if days_ago == 1 {
        "Hôm qua".to_string()
    } else if at.year() == now.year() {
        let weekday = match at.weekday() {
            chrono::Weekday::Mon => "T2",
            chrono::Weekday::Tue => "T3",
            chrono::Weekday::Wed => "T4",
            chrono::Weekday::Thu => "T5",
            chrono::Weekday::Fri => "T6",
            chrono::Weekday::Sat => "T7",
            chrono::Weekday::Sun => "CN",
        };
        format!("{weekday}, {}", at.format("%d/%m"))
    } else {
        at.format("%d/%m/%Y").to_string()
    };
    SectionLabel {
        day: Some(day),
        time,
    }
}

/// A centred caption line: the day in Medium secondary text, the time in muted Regular.
/// Metadata stays a step below message text so the eye lands on messages first.
fn paint_section_label(ui: &mut egui::Ui, pal: &ThemePalette, label: &SectionLabel) {
    let style = text_style::CAPTION;
    let (line, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), style.line_height),
        Sense::hover(),
    );
    let mut job = egui::text::LayoutJob::default();
    if let Some(day) = &label.day {
        job.append(
            &format!("{day}  "),
            0.0,
            egui::text::TextFormat {
                font_id: style.weight(Weight::Medium).font_id(),
                color: pal.text_secondary,
                ..Default::default()
            },
        );
    }
    job.append(
        &label.time,
        0.0,
        egui::text::TextFormat {
            font_id: style.font_id(),
            color: pal.text_muted,
            ..Default::default()
        },
    );
    let galley = ui.fonts(|fonts| fonts.layout_job(job));
    let origin = Pos2::new(
        line.center().x - galley.size().x / 2.0,
        line.top() + style.half_leading(ui),
    );
    ui.painter().galley(origin, galley, pal.text_muted);
}

fn empty_conversation(ui: &mut egui::Ui, pal: &ThemePalette, title: &str, description: &str) {
    ui.add_space(((ui.available_height() - 132.0) * 0.46).max(4.0));
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), rect.width() / 2.0, pal.bg_hover);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            lucide::MESSAGE_SQUARE,
            FontId::proportional(20.0),
            pal.text_muted,
        );
        ui.add_space(10.0);
        ui.label(semibold(title, type_scale::TITLE + 2.0, pal.text_primary));
        ui.label(
            RichText::new(description)
                .size(type_scale::CALLOUT)
                .color(pal.text_muted),
        );
    });
}

/// The text body of a message: a bubble shaped by `rounding`, at most `max_width` wide.
/// Returns whether "Trả lời" was chosen from its menu.
fn text_bubble(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    thread: &Thread,
    message: &ChatMessage,
    rounding: Rounding,
    max_width: f32,
) -> bool {
    use crate::message_model::MessageKind;

    let text = if matches!(message.kind, MessageKind::Text | MessageKind::Recall) {
        message.text.clone()
    } else {
        crate::chat::quote_preview_text(message)
    };
    let text = if text.is_empty() {
        message.link_title.as_deref().unwrap_or("Tin nhắn")
    } else {
        &text
    };
    let (fill, foreground, meta) = if message.is_outgoing {
        (pal.bubble_out_bg, pal.bubble_out_text, pal.bubble_out_meta)
    } else {
        (pal.bubble_in_bg, pal.bubble_in_text, pal.bubble_in_meta)
    };
    let time = message_time_label(message);
    let style = text_style::MESSAGE;
    let mut reply = false;
    egui::Frame::none()
        .fill(fill)
        .stroke(
            if message.is_outgoing || pal.bubble_in_border == pal.bubble_in_bg {
                Stroke::NONE
            } else {
                Stroke::new(1.0_f32, pal.bubble_in_border)
            },
        )
        .rounding(rounding)
        .inner_margin(bubble_margin(ui, style))
        .show(ui, |ui| {
            ui.set_max_width(max_width - 2.0 * BUBBLE_PAD_X);
            ui.spacing_mut().item_spacing.y = 3.0;
            if let Some(quote) = &message.reply_to_text {
                ui.add(
                    egui::Label::new(
                        RichText::new(quote)
                            .size(type_scale::CALLOUT)
                            .italics()
                            .color(meta),
                    )
                    .truncate(),
                );
            }
            let response = ui.add(
                egui::Label::new(style.rich(text, foreground))
                    .halign(Align::Min)
                    .wrap()
                    .selectable(true),
            );
            let response = if time.is_empty() {
                response
            } else {
                response.on_hover_text(time)
            };
            let can_reply =
                !thread.is_group || thread.presentation.posting_restricted != Some(true);
            let mut items = vec![MenuItem::new("Sao chép")];
            if can_reply {
                items.push(MenuItem::new("Trả lời"));
            }
            let menu_id = Id::new(("message_menu", &message.id, message.ts));
            match dropdown::context_menu(&response, menu_id, pal, &items) {
                Some(0) => ui.ctx().copy_text(text.to_string()),
                Some(_) => reply = true,
                None => {}
            }
        });
    reply
}

/// Local "HH:MM" of a message, falling back to the server's preformatted time.
fn message_time_label(message: &ChatMessage) -> String {
    let time = crate::clock::message_time(message.ts);
    if time.is_empty() {
        message.time.clone()
    } else {
        time
    }
}

/// Where a message sits in its run of consecutive messages from one sender.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RunPlace {
    first: bool,
    last: bool,
}

/// Corner radii for a bubble: the sender's side tightens where the run continues, so a run
/// reads as one connected shape rather than a stack of separate cards.
fn bubble_rounding(outgoing: bool, place: RunPlace) -> Rounding {
    let top = if place.first {
        BUBBLE_RADIUS
    } else {
        BUBBLE_JOINED_RADIUS
    };
    let bottom = if place.last {
        BUBBLE_RADIUS
    } else {
        BUBBLE_JOINED_RADIUS
    };
    if outgoing {
        Rounding {
            nw: BUBBLE_RADIUS,
            ne: top,
            sw: BUBBLE_RADIUS,
            se: bottom,
        }
    } else {
        Rounding {
            nw: top,
            ne: BUBBLE_RADIUS,
            sw: bottom,
            se: BUBBLE_RADIUS,
        }
    }
}

/// The line under a run: its time, plus delivery for your own messages. Read and delivered
/// show only on your latest message; sending and failures show wherever they happen.
fn run_footer(
    message: &ChatMessage,
    latest_outgoing: bool,
    pal: &ThemePalette,
) -> (String, Color32) {
    use crate::message_model::DeliveryState;

    let time = message_time_label(message);
    let status = if !message.is_outgoing {
        None
    } else {
        match message.delivery {
            DeliveryState::Pending => Some(("Đang gửi…", pal.text_muted)),
            DeliveryState::Failed => Some(("Không gửi được", pal.danger_text)),
            DeliveryState::Read if latest_outgoing => Some(("Đã xem", pal.text_secondary)),
            DeliveryState::Delivered if latest_outgoing => Some(("Đã nhận", pal.text_muted)),
            DeliveryState::ServerAccepted if latest_outgoing => Some(("Đã gửi", pal.text_muted)),
            _ => None,
        }
    };
    let mut parts: Vec<&str> = Vec::new();
    if !time.is_empty() {
        parts.push(&time);
    }
    if message.edited {
        parts.push("Đã sửa");
    }
    let color = status.map_or(pal.text_muted, |(_, color)| color);
    if let Some((label, _)) = status {
        parts.push(label);
    }
    (parts.join(" · "), color)
}

/// What a click inside one transcript message asks the workspace to do.
enum BubbleEvent {
    Reply(Box<ChatMessage>),
    OpenPhoto(PhotoTarget),
    SavePhoto { url: String, file_name: String },
    DownloadFile(ConversationFile),
    PreviewFile(ConversationFile),
}

#[derive(Clone)]
struct ConversationFile {
    url: String,
    name: String,
}

fn conversation_file(
    message: &ChatMessage,
) -> Option<(ConversationFile, messages::AttachmentKind)> {
    if message.kind == crate::message_model::MessageKind::Recall
        || message.text.starts_with("[Đã thu hồi]")
        || message.text.trim() == crate::chat::VANISH_EXPIRED_TEXT
    {
        return None;
    }
    let kind = messages::classify_attachment(message)?;
    let url = message
        .link_url
        .as_deref()
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))?;
    let name = crate::chat::resolve_attachment_file_name(
        message.link_title.as_deref(),
        &message.text,
        url,
    );
    Some((
        ConversationFile {
            url: url.into(),
            name,
        },
        kind,
    ))
}

fn file_bubble(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    file: ConversationFile,
    kind: messages::AttachmentKind,
    message: &ChatMessage,
    can_reply: bool,
    max_width: f32,
) -> Option<BubbleEvent> {
    let (icon, label) = messages::attachment_kind_label(kind);
    let mut action = None;
    pal.card().inner_margin(Margin::same(12.0)).show(ui, |ui| {
        ui.set_width((max_width - 24.0).clamp(1.0, 288.0));
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon).size(18.0).color(pal.text_secondary));
            ui.vertical(|ui| {
                let name = ui
                    .add(
                        egui::Label::new(
                            RichText::new(&file.name).color(pal.text_primary).strong(),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&file.name);
                let mut items = vec![MenuItem::new("Sao chép")];
                if can_reply {
                    items.push(MenuItem::new("Trả lời"));
                }
                let menu_id = Id::new(("file_menu", &message.id, message.ts));
                match dropdown::context_menu(&name, menu_id, pal, &items) {
                    Some(0) => ui.ctx().copy_text(file.name.clone()),
                    Some(_) => action = Some(BubbleEvent::Reply(Box::new(message.clone()))),
                    None => {}
                }
                ui.label(RichText::new(label).size(12.0).color(pal.text_muted));
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            if messages::previewable_ext(&file.name)
                && ui
                    .button("Xem trước")
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
            {
                action = Some(BubbleEvent::PreviewFile(file.clone()));
            }
            if ui
                .button("Tải về")
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                action = Some(BubbleEvent::DownloadFile(file));
            }
        });
    });
    action
}

/// The photo a bubble hands to the image viewer.
#[derive(Clone)]
struct PhotoTarget {
    tex_key: String,
    full_url: String,
    title: String,
    sender: String,
    time: String,
}

/// Photo textures the transcript reads, and the fetch queue it may add to, this frame.
struct PhotoFetch<'a> {
    textures: &'a HashMap<String, egui::TextureHandle>,
    loading: &'a mut HashSet<String>,
    failed: &'a HashMap<String, (u8, std::time::Instant)>,
}

/// Texture cache key of a photo thumbnail; the image viewer's gallery uses the same key.
fn photo_texture_key(thumb_url: &str) -> String {
    format!("thumb_{}", crate::crypto::md5_hex(thumb_url))
}

/// Fits a `width` × `height` image inside a `max_side` square without enlarging it, keeping
/// very thin images tappable.
fn photo_display_size(width: usize, height: usize, max_side: f32) -> Vec2 {
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let scale = (max_side / width).min(max_side / height).min(1.0);
    Vec2::new(
        (width * scale).max(PHOTO_MIN_SIDE.min(max_side)),
        (height * scale).max(PHOTO_MIN_SIDE.min(max_side)),
    )
}

/// One message in its run: sender name above the run, avatar beside its last bubble in
/// group chats, the bubble, and the time / delivery line under the run.
fn message_bubble(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    thread: &Thread,
    message: &ChatMessage,
    place: RunPlace,
    latest_outgoing: bool,
    photos: &mut PhotoFetch<'_>,
) -> Option<BubbleEvent> {
    use crate::message_model::DeliveryState;

    let edge = if message.is_outgoing {
        Align::Max
    } else {
        Align::Min
    };
    let with_avatar = thread.is_group && !message.is_outgoing;
    let gutter = if with_avatar { RUN_GUTTER } else { 0.0 };
    let rounding = bubble_rounding(message.is_outgoing, place);
    let caption = text_style::CAPTION;
    let mut event = None;

    ui.with_layout(Layout::top_down(edge), |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let max_width = ((ui.available_width() - gutter) * 0.75).clamp(80.0, BUBBLE_MAX_WIDTH);

        if with_avatar && place.first && !message.sender.is_empty() {
            let (line, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), caption.line_height),
                Sense::hover(),
            );
            caption.weight(Weight::Medium).paint_line(
                ui,
                Pos2::new(line.left() + gutter + BUBBLE_PAD_X, line.top()),
                Align::Min,
                &resolve_reactor_name(thread, &message.sender),
                pal.text_secondary,
                max_width,
            );
            ui.add_space(4.0);
        }

        // Seed the row at the top so it only reserves the height of its contents.
        let body = ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            if with_avatar {
                ui.add_space(gutter);
            }
            ui.with_layout(Layout::top_down(edge), |ui| {
                ui.spacing_mut().item_spacing.y = RUN_GAP;
                let photo = (message.kind != crate::message_model::MessageKind::Recall
                    && message.text.trim() != crate::chat::VANISH_EXPIRED_TEXT
                    && is_zalo_photo_message(message))
                .then(|| photo_primary_url(message))
                .flatten();
                match photo {
                    Some(thumb_url) => {
                        event = photo_bubble(
                            ui, pal, thread, message, thumb_url, rounding, max_width, photos,
                        );
                    }
                    None => {
                        if let Some((file, kind)) = conversation_file(message) {
                            let can_reply = !thread.is_group
                                || thread.presentation.posting_restricted != Some(true);
                            event = file_bubble(ui, pal, file, kind, message, can_reply, max_width);
                        } else if text_bubble(ui, pal, thread, message, rounding, max_width) {
                            event = Some(BubbleEvent::Reply(Box::new(message.clone())));
                        }
                    }
                }
            })
            .response
            .rect
        });

        if with_avatar && place.last {
            let bubble = body.inner;
            let avatar = Rect::from_min_size(
                Pos2::new(bubble.left() - gutter, bubble.bottom() - RUN_AVATAR),
                Vec2::splat(RUN_AVATAR),
            );
            let member_avatar = thread
                .presentation
                .members
                .iter()
                .find(|member| member.id == message.sender)
                .and_then(|member| member.avatar.as_deref());
            paint_avatar_tile(
                ui.painter(),
                avatar,
                pal,
                &resolve_reactor_name(thread, &message.sender),
                false,
                member_avatar,
                photos.textures,
                photos.loading,
            );
        }

        let needs_status = matches!(
            message.delivery,
            DeliveryState::Pending | DeliveryState::Failed
        ) && message.is_outgoing;
        if place.last || needs_status {
            let (label, color) = run_footer(message, latest_outgoing, pal);
            if !label.is_empty() {
                ui.add_space(RUN_FOOTER_GAP);
                let (line, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), caption.line_height),
                    Sense::hover(),
                );
                let (anchor, align) = if message.is_outgoing {
                    (line.right() - 4.0, Align::Max)
                } else {
                    (line.left() + gutter + 4.0, Align::Min)
                };
                caption.paint_line(
                    ui,
                    Pos2::new(anchor, line.top()),
                    align,
                    &label,
                    color,
                    line.width(),
                );
            }
        }
    });
    event
}

#[allow(clippy::too_many_arguments)]
fn photo_bubble(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    thread: &Thread,
    message: &ChatMessage,
    thumb_url: &str,
    rounding: Rounding,
    max_width: f32,
    photos: &mut PhotoFetch<'_>,
) -> Option<BubbleEvent> {
    let key = photo_texture_key(thumb_url);
    crate::gui::queue_sticker_fetch(
        photos.textures,
        photos.loading,
        photos.failed,
        key.clone(),
        thumb_url.to_string(),
    );
    let full_url = photo_open_target(message, thumb_url);
    let title = message
        .link_title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty() && !title.contains("://"))
        .unwrap_or("Hình ảnh")
        .to_string();
    let can_post = !thread.is_group || thread.presentation.posting_restricted != Some(true);
    let max_side = max_width.clamp(PHOTO_MIN_SIDE, PHOTO_MAX_SIDE);
    let mut event = None;

    {
        let texture = photos.textures.get(&key);
        // Zalo serves a 1×1 or 2×2 image for photos that have expired from its CDN.
        let expired = texture.is_some_and(|tex| tex.size()[0] <= 2 || tex.size()[1] <= 2);
        let failed =
            texture.is_none() && !photos.loading.contains(&key) && photos.failed.contains_key(&key);
        let size = match texture {
            Some(tex) if !expired => photo_display_size(tex.size()[0], tex.size()[1], max_side),
            _ => Vec2::new(max_side.min(240.0), max_side.min(240.0) * 0.75),
        };
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter();
        match texture {
            Some(tex) if !expired => {
                crate::gui::mark_texture_used(&key);
                // Zalo thumbnails are small; once the thumbnail proves the photo is live,
                // fetch the full image (shared with the viewer's cache) and paint it instead.
                let full = crate::chat::is_zalo_photo_cdn_url(&full_url)
                    .then(|| format!("hd_{}", crate::crypto::md5_hex(&full_url)))
                    .filter(|hd_key| hd_key != &key);
                let tex = match full {
                    Some(hd_key) => {
                        crate::gui::queue_sticker_fetch(
                            photos.textures,
                            photos.loading,
                            photos.failed,
                            hd_key.clone(),
                            full_url.clone(),
                        );
                        match photos.textures.get(&hd_key) {
                            Some(hd) if hd.size()[0] > 2 && hd.size()[1] > 2 => {
                                crate::gui::mark_texture_used(&hd_key);
                                hd
                            }
                            _ => tex,
                        }
                    }
                    None => tex,
                };
                // Very thin or very small photos keep their shape on a neutral backdrop
                // rather than being stretched or cropped to the minimum bubble size.
                let [width, height] = tex.size();
                let fitted = contain_rect(width as f32, height as f32, rect);
                if fitted != rect {
                    painter.rect_filled(rect, rounding, pal.bg_input_track);
                }
                egui::Image::new(tex)
                    .rounding(rounding)
                    .paint_at(ui, fitted);
                painter.rect_stroke(rect, rounding, Stroke::new(1.0_f32, pal.border));
                if response.hovered() {
                    painter.rect_filled(rect, rounding, Color32::from_black_alpha(22));
                }
            }
            _ => {
                painter.rect_filled(rect, rounding, pal.bg_input_track);
                if expired || failed {
                    painter.text(
                        rect.center() - Vec2::new(0.0, 10.0),
                        egui::Align2::CENTER_CENTER,
                        lucide::IMAGE,
                        FontId::proportional(22.0),
                        pal.text_muted,
                    );
                    painter.text(
                        rect.center() + Vec2::new(0.0, 16.0),
                        egui::Align2::CENTER_CENTER,
                        if expired {
                            "Ảnh đã hết hạn"
                        } else {
                            "Không tải được ảnh"
                        },
                        FontId::proportional(type_scale::CALLOUT),
                        pal.text_muted,
                    );
                } else {
                    egui::Spinner::new()
                        .size(18.0)
                        .color(pal.text_muted)
                        .paint_at(ui, Rect::from_center_size(rect.center(), Vec2::splat(18.0)));
                }
            }
        }

        let open = PhotoTarget {
            tex_key: key.clone(),
            full_url: full_url.clone(),
            title: title.clone(),
            sender: if message.is_outgoing {
                "Bạn".to_string()
            } else {
                resolve_reactor_name(thread, &message.sender)
            },
            time: message.time.clone(),
        };
        let sent_at = crate::clock::message_time(message.ts);
        let response = response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(match (expired, sent_at.is_empty()) {
                (true, _) => "Mở liên kết ảnh gốc".to_string(),
                (false, true) => "Xem ảnh".to_string(),
                (false, false) => format!("Xem ảnh · {sent_at}"),
            });
        if response.clicked() {
            if expired {
                if let Err(error) = open_external_url(&full_url) {
                    crate::logger::log_error("gui::open_photo_link", &error);
                }
            } else {
                event = Some(BubbleEvent::OpenPhoto(open.clone()));
            }
        }
        let items = [
            MenuItem::new("Xem ảnh").enabled(!expired),
            MenuItem::new("Lưu ảnh…"),
            MenuItem::new("Trả lời").enabled(can_post),
        ];
        let menu_id = Id::new(("photo_menu", &message.id, message.ts));
        match dropdown::context_menu(&response, menu_id, pal, &items) {
            Some(0) => event = Some(BubbleEvent::OpenPhoto(open.clone())),
            Some(1) => {
                event = Some(BubbleEvent::SavePhoto {
                    url: full_url.clone(),
                    file_name: title.clone(),
                })
            }
            Some(_) => event = Some(BubbleEvent::Reply(Box::new(message.clone()))),
            None => {}
        }

        if let Some(caption) = extract_photo_user_caption(message) {
            let (fill, foreground) = if message.is_outgoing {
                (pal.bubble_out_bg, pal.bubble_out_text)
            } else {
                (pal.bubble_in_bg, pal.bubble_in_text)
            };
            egui::Frame::none()
                .fill(fill)
                .rounding(rounding)
                .inner_margin(bubble_margin(ui, text_style::MESSAGE))
                .show(ui, |ui| {
                    ui.set_max_width(max_side - 2.0 * BUBBLE_PAD_X);
                    ui.add(
                        egui::Label::new(
                            text_style::MESSAGE
                                .rich(crate::chat::text_emoticons_to_emoji(caption), foreground),
                        )
                        .wrap()
                        .selectable(true),
                    );
                });
        }
    }
    event
}

/// Bubble padding around text laid out in `style`, with the half-leading egui leaves under
/// each line moved above it, as CSS would place it.
fn bubble_margin(ui: &egui::Ui, style: TextStyle) -> Margin {
    let half_leading = style.half_leading(ui);
    Margin {
        left: BUBBLE_PAD_X,
        right: BUBBLE_PAD_X,
        top: BUBBLE_PAD_Y + half_leading,
        bottom: BUBBLE_PAD_Y - half_leading,
    }
}

/// Whether `second` continues `first`'s run: the same sender, back to back, inside one
/// timestamped section. Runs sit `RUN_GAP` apart inside and `RUN_BREAK` between.
fn same_message_group(first: &ChatMessage, second: &ChatMessage) -> bool {
    let first_ts = crate::clock::normalize_ts_ms(first.ts);
    let second_ts = crate::clock::normalize_ts_ms(second.ts);
    first.is_outgoing == second.is_outgoing
        && (first.is_outgoing || (!first.sender.is_empty() && first.sender == second.sender))
        && first_ts > 0
        && second_ts > 0
        && !starts_new_section(Some(first_ts), second_ts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_footer_shares_the_composer_centre_line() {
        let footer_centre = (COMPOSER_CONTROL_CENTER - ROW_AVATAR / 2.0) + ROW_AVATAR / 2.0;
        assert_eq!(footer_centre, COMPOSER_CONTROL_CENTER);
        assert_eq!(COMPOSER_CONTROL_CENTER, 38.0);
    }

    fn message(id: &str) -> ChatMessage {
        ChatMessage {
            id: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn only_messages_appended_while_open_ease_in() {
        let ctx = egui::Context::default();
        let mut thread = vec![message("a"), message("b")];
        let run = |messages: &[ChatMessage], conversation: &str| {
            let mut entering = Vec::new();
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                entering = message_arrivals(ctx, conversation, messages)
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect::<Vec<_>>();
            });
            entering
        };
        // Opening a conversation shows its history without animation.
        assert!(run(&thread, "t1").is_empty());
        // A message arriving at the end eases in.
        thread.push(message("c"));
        assert_eq!(run(&thread, "t1"), vec!["c".to_string()]);
        // Older history loading above does not.
        let mut with_history = vec![message("old")];
        with_history.extend(thread.iter().cloned());
        assert_eq!(run(&with_history, "t1"), vec!["c".to_string()]);
        // Switching to another conversation starts fresh.
        assert!(run(&[message("x")], "t2").is_empty());
    }

    #[test]
    fn message_row_height_does_not_depend_on_available_transcript_height() {
        let row_height = |height| {
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, height))),
                ..Default::default()
            };
            let message = ChatMessage {
                text: "A wrapped message should stay next to the following message. ".repeat(3),
                ..Default::default()
            };
            let mut photos = PhotoFetch {
                textures: &HashMap::new(),
                loading: &mut HashSet::new(),
                failed: &HashMap::new(),
            };
            let mut row_height = 0.0;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let top = ui.next_widget_position().y;
                    message_bubble(
                        ui,
                        &ThemePalette::dark(),
                        &Thread::default(),
                        &message,
                        RunPlace {
                            first: true,
                            last: false,
                        },
                        false,
                        &mut photos,
                    );
                    row_height = ui.next_widget_position().y - top;
                });
            });
            row_height
        };
        assert_eq!(row_height(280.0), row_height(600.0));
    }

    #[test]
    fn edge_fade_eases_between_opaque_and_clear() {
        assert_eq!(edge_fade_opacity(0.0), 1.0);
        assert!(edge_fade_opacity(0.25) > 0.75);
        assert!(edge_fade_opacity(0.75) < 0.25);
        assert_eq!(edge_fade_opacity(1.0), 0.0);
    }

    #[test]
    fn header_pill_matches_figma_frame_997() {
        // "Omar Al-Farsi" is 90 pt wide in the frame; the pill is 274 × 48.
        let width = pill_fixed_width(pill_actions_width(true)) + 90.0;
        assert_eq!(width, 274.0);
        assert_eq!(PILL_HEIGHT, 48.0);
        // Vertical padding: (48 − 32 pt buttons) / 2 = 8, the frame's p-8.
        assert_eq!((PILL_HEIGHT - PILL_BUTTON) / 2.0, 8.0);
    }

    /// Natural row height of bundled Inter at `size`, measured through egui's own fonts.
    fn inter_row_height(size: f32) -> f32 {
        let mut fonts = egui::FontDefinitions::empty();
        fonts.font_data.insert(
            "inter".to_owned(),
            egui::FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.ttf")),
        );
        fonts
            .families
            .insert(egui::FontFamily::Proportional, vec!["inter".to_owned()]);
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut height = 0.0;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            height = ctx.fonts(|fonts| fonts.row_height(&FontId::proportional(size)));
        });
        height
    }

    #[test]
    fn inter_line_boxes_match_the_figma_half_leading() {
        // Inter's ascender + descender is 1.2109 em, so CSS "normal" at 14 px is ~16.95 px.
        let natural = inter_row_height(14.0);
        assert!((natural - 16.95).abs() < 0.1, "{natural}");
        // A 21 px line box (Figma 1.5) leaves ~2 px above and below the glyphs.
        let list = (text_style::LIST.line_height - natural) / 2.0;
        assert!((list - 2.02).abs() < 0.1, "{list}");
        // A 19.6 px line box (Figma 1.4) leaves ~1.3 px.
        let message = (text_style::MESSAGE.line_height - natural) / 2.0;
        assert!((message - 1.32).abs() < 0.1, "{message}");
    }

    #[test]
    fn text_styles_carry_the_design_tracking() {
        assert!((text_style::LIST.tracking() + 0.28).abs() < 1e-6);
        assert!((text_style::MESSAGE.tracking() + 0.28).abs() < 1e-6);
        assert!((text_style::TITLE.tracking() + 0.4).abs() < 1e-6);
        assert_eq!(text_style::CAPTION.tracking(), 0.0);
        assert_eq!(
            text_style::LIST.weight(Weight::Medium).font_id().family,
            font_family_medium()
        );
    }

    #[test]
    fn conversation_row_lines_sit_where_the_frame_puts_them() {
        // Frame 964: 16 pt top padding, a 21 pt name line, gap-8, then the preview line.
        let second_line = ROW_PAD + text_style::LIST.line_height + LINE_GAP;
        assert_eq!(second_line, 45.0);
        // Two lines and gap-8 make the 50 pt content block; gap-16 then the divider: 82 pt.
        let line = text_style::LIST.line_height;
        assert_eq!(ROW_PAD + line + LINE_GAP + line + 16.0, ROW_HEIGHT);
    }

    fn at(text: &str) -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
    }

    #[test]
    fn runs_join_on_the_senders_side_only() {
        let middle = RunPlace {
            first: false,
            last: false,
        };
        let incoming = bubble_rounding(false, middle);
        assert_eq!(
            (incoming.nw, incoming.sw),
            (BUBBLE_JOINED_RADIUS, BUBBLE_JOINED_RADIUS)
        );
        assert_eq!((incoming.ne, incoming.se), (BUBBLE_RADIUS, BUBBLE_RADIUS));
        let outgoing = bubble_rounding(true, middle);
        assert_eq!(
            (outgoing.ne, outgoing.se),
            (BUBBLE_JOINED_RADIUS, BUBBLE_JOINED_RADIUS)
        );
        let alone = bubble_rounding(
            true,
            RunPlace {
                first: true,
                last: true,
            },
        );
        assert_eq!(alone, Rounding::same(BUBBLE_RADIUS));
    }

    #[test]
    fn run_footer_reports_delivery_only_where_it_matters() {
        use crate::message_model::DeliveryState;

        let pal = ThemePalette::light();
        let sent = |delivery| ChatMessage {
            is_outgoing: true,
            time: "10:19".into(),
            delivery,
            ..Default::default()
        };
        assert_eq!(
            run_footer(&sent(DeliveryState::Read), true, &pal).0,
            "10:19 · Đã xem"
        );
        // Read receipts belong on the latest message, not every older one.
        assert_eq!(
            run_footer(&sent(DeliveryState::Read), false, &pal).0,
            "10:19"
        );
        assert_eq!(
            run_footer(&sent(DeliveryState::Failed), false, &pal),
            ("10:19 · Không gửi được".to_string(), pal.danger_text)
        );
        // Unknown delivery is not reported as delivered.
        assert_eq!(
            run_footer(&sent(DeliveryState::Unknown), true, &pal).0,
            "10:19"
        );
        let received = ChatMessage {
            time: "09:00".into(),
            ..Default::default()
        };
        assert_eq!(run_footer(&received, false, &pal).0, "09:00");
    }

    #[test]
    fn section_labels_name_the_day_then_the_time() {
        let now = at("2026-11-28 15:00");
        let label = |text: &str, new_day: bool| {
            let label = section_label(at(text), now, new_day);
            match label.day {
                Some(day) => format!("{day} {}", label.time),
                None => label.time,
            }
        };
        assert_eq!(label("2026-11-28 12:32", true), "Hôm nay 12:32");
        assert_eq!(label("2026-11-27 23:05", true), "Hôm qua 23:05");
        assert_eq!(label("2026-10-12 12:32", true), "T2, 12/10 12:32");
        assert_eq!(label("2026-10-13 08:00", true), "T3, 13/10 08:00");
        assert_eq!(label("2025-10-12 12:32", true), "12/10/2025 12:32");
        // A pause later the same day repeats only the time.
        assert_eq!(label("2026-11-28 14:05", false), "14:05");
    }

    #[test]
    fn an_hour_long_pause_starts_a_new_section() {
        use chrono::TimeZone;

        let noon = chrono::Local
            .with_ymd_and_hms(2026, 11, 28, 12, 0, 0)
            .unwrap()
            .timestamp_millis();
        let minute = 60_000;
        assert!(starts_new_section(None, noon));
        assert!(!starts_new_section(Some(noon), noon + 59 * minute));
        assert!(starts_new_section(Some(noon), noon + 60 * minute));
    }

    #[test]
    fn photos_fit_the_bubble_without_being_enlarged() {
        assert_eq!(
            photo_display_size(1600, 1200, 320.0),
            Vec2::new(320.0, 240.0)
        );
        assert_eq!(
            photo_display_size(900, 1800, 320.0),
            Vec2::new(160.0, 320.0)
        );
        assert_eq!(photo_display_size(200, 150, 320.0), Vec2::new(200.0, 150.0));
        // A panorama strip stays tall enough to tap.
        assert_eq!(photo_display_size(4000, 100, 320.0).y, PHOTO_MIN_SIDE);
    }

    #[test]
    fn thin_photos_keep_their_shape_inside_the_bubble() {
        let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 120.0));
        let strip = contain_rect(4000.0, 100.0, bounds);
        assert_eq!(strip.size(), Vec2::new(320.0, 8.0));
        assert_eq!(strip.center(), bounds.center());
        let fitted = Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 240.0));
        assert_eq!(contain_rect(1600.0, 1200.0, fitted), fitted);
    }

    #[test]
    fn queued_thumbnails_crop_to_their_centred_square() {
        let wide = square_crop_uv(200, 100);
        assert_eq!(
            wide,
            Rect::from_min_max(Pos2::new(0.25, 0.0), Pos2::new(0.75, 1.0))
        );
        let tall = square_crop_uv(100, 400);
        assert_eq!(
            tall,
            Rect::from_min_max(Pos2::new(0.0, 0.375), Pos2::new(1.0, 0.625))
        );
        assert_eq!(
            square_crop_uv(64, 64),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
        );
    }

    #[test]
    fn photo_texture_key_matches_the_viewer_gallery() {
        let url = "https://photo-stal-1.zdn.vn/sample.jpg";
        assert_eq!(
            photo_texture_key(url),
            format!("thumb_{}", crate::crypto::md5_hex(url))
        );
    }

    #[test]
    fn messages_group_by_sender_within_a_section() {
        let first = ChatMessage {
            sender: "Minh".into(),
            ts: 1_800_000_000,
            ..Default::default()
        };
        let next = ChatMessage {
            ts: (first.ts + 10) * 1000,
            ..first.clone()
        };
        assert!(same_message_group(&first, &next));
        assert!(!same_message_group(
            &first,
            &ChatMessage {
                sender: "Lan".into(),
                ..next.clone()
            }
        ));
        assert!(!same_message_group(
            &first,
            &ChatMessage {
                is_outgoing: true,
                ..next.clone()
            }
        ));
        // A few minutes later still continues the run…
        assert!(same_message_group(
            &first,
            &ChatMessage {
                ts: first.ts + 5 * 60,
                ..first.clone()
            }
        ));
        // …but an hour later opens a new section, and with it a new run.
        assert!(!same_message_group(
            &first,
            &ChatMessage {
                ts: first.ts + 60 * 60,
                ..first.clone()
            }
        ));
        assert!(!same_message_group(
            &first,
            &ChatMessage {
                ts: 0,
                ..first.clone()
            }
        ));
    }

    #[test]
    fn composer_consumes_only_the_configured_submit_key() {
        for (command_enter, send, newline) in [
            (false, egui::Modifiers::NONE, egui::Modifiers::SHIFT),
            (true, egui::Modifiers::CTRL, egui::Modifiers::NONE),
        ] {
            let ctx = egui::Context::default();
            let input_id = Id::new("composer");
            let enter = |modifiers| egui::Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            let line_break = enter(newline);
            let _ = ctx.run(
                egui::RawInput {
                    events: vec![enter(send), line_break.clone()],
                    ..Default::default()
                },
                |ctx| {
                    assert!(!take_send_shortcut(ctx, input_id, command_enter));
                    ctx.memory_mut(|memory| memory.request_focus(input_id));
                    assert!(take_send_shortcut(ctx, input_id, command_enter));
                    ctx.input(|input| {
                        assert!(matches!(
                            input.events.as_slice(),
                            [egui::Event::Key { key: Key::Enter, modifiers, pressed: true, .. }]
                                if *modifiers == newline
                        ));
                    });
                },
            );
        }
    }
}

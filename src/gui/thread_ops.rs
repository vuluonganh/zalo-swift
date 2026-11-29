//! Thread mutations shared by the egui app and the SwiftUI bridge, so both apply the
//! worker's results (replies, recalls, edits, reactions, read receipts) the same way.

use crate::chat::{ChatMessage, SeenEvent, Thread};
use crate::reactions::{ReactionEvent, ReactionInbox};

/// Text an outgoing message keeps once recalled.
pub(crate) const RECALLED_TEXT: &str = "[Tin nhắn đã thu hồi]";

/// Whether `m` is the message a worker event names: by id, or by timestamp when the
/// event has no id.
fn names(m: &ChatMessage, msg_id: &str, ts: i64) -> bool {
    (!msg_id.is_empty() && m.id == msg_id) || (msg_id.is_empty() && m.ts == ts)
}

/// The outgoing reply the worker confirmed with `QuoteSent`.
pub(crate) fn quote_reply(
    client_message_id: String,
    text: String,
    msg_id: String,
    quoted: &ChatMessage,
) -> ChatMessage {
    let id = if msg_id.is_empty() {
        format!("out_{client_message_id}")
    } else {
        msg_id
    };
    ChatMessage {
        id,
        client_message_id,
        sender: "Tôi".into(),
        text,
        time: crate::ui::clock(),
        is_outgoing: true,
        ts: crate::login::unix_now() * 1000,
        reply_to_id: Some(quoted.id.clone()),
        reply_to_sender: Some(quoted.sender.clone()),
        reply_to_text: Some(quoted.text.clone()),
        ..Default::default()
    }
}

/// The outgoing sticker the worker confirmed with `StickerSent`.
pub(crate) fn sticker_message(
    client_message_id: String,
    msg_id: String,
    sticker_id: u64,
    cate_id: u64,
    sticker_type: u32,
) -> ChatMessage {
    let id = if msg_id.is_empty() {
        format!("out_{client_message_id}")
    } else {
        msg_id
    };
    ChatMessage {
        id,
        client_message_id,
        sender: "Tôi".into(),
        text: "[Nhãn dán]".into(),
        time: crate::ui::clock(),
        is_outgoing: true,
        ts: crate::login::unix_now() * 1000,
        sticker_id: Some(sticker_id),
        sticker_cate_id: Some(cate_id),
        sticker_type: Some(sticker_type),
        ..Default::default()
    }
}

/// Flips a message's pin flag before the server confirms it. Returns the message as sent
/// and the board topic an unpin removes.
pub(crate) fn pin_optimistically(
    thread: &mut Thread,
    msg_id: &str,
    pin: bool,
) -> Option<(ChatMessage, String)> {
    let m = thread.messages.iter_mut().find(|m| m.id == msg_id)?;
    let topic_id = m.board_topic_id.clone();
    m.is_pinned = pin;
    Some((m.clone(), topic_id))
}

/// Settles a pin: a refusal rolls the optimistic flip back; a new pin records its topic.
/// Returns whether the message changed.
pub(crate) fn apply_pin_result(
    thread: &mut Thread,
    msg_id: &str,
    pin: bool,
    topic_id: String,
    failed: bool,
) -> bool {
    let Some(m) = thread.messages.iter_mut().find(|m| m.id == msg_id) else {
        return false;
    };
    if failed {
        m.is_pinned = !pin;
        if !pin {
            m.board_topic_id.clear();
        }
        true
    } else if !topic_id.is_empty() {
        m.board_topic_id = topic_id;
        true
    } else {
        false
    }
}

/// Removes a message deleted on this device and refreshes the preview.
pub(crate) fn apply_delete(thread: &mut Thread, msg_id: &str, ts: i64) {
    thread.messages.retain(|m| !names(m, msg_id, ts));
    if let Some(last) = thread.messages.last() {
        thread.preview = last.text.clone();
    }
}

/// Applies a recall. An outgoing message loses its content; an incoming one keeps it,
/// marked "[Đã thu hồi]". Returns whether the recalled message was outgoing.
pub(crate) fn apply_recall(thread: &mut Thread, msg_id: &str, ts: i64) -> bool {
    let mut recalled_outgoing = false;
    if let Some(m) = thread.messages.iter_mut().find(|m| names(m, msg_id, ts)) {
        if m.is_outgoing {
            recalled_outgoing = true;
            m.text = RECALLED_TEXT.into();
            m.link_url = None;
            m.link_thumb = None;
            m.link_title = None;
            m.link_desc = None;
            m.link_src = None;
            m.sticker_id = None;
            m.sticker_cate_id = None;
            m.sticker_type = None;
            m.oa_card = None;
            m.media_group = None;
            m.kind = crate::message_model::MessageKind::Text;
        } else if !m.text.starts_with("[Đã thu hồi]") {
            if m.text.trim().is_empty() {
                m.text = RECALLED_TEXT.into();
            } else {
                m.text = format!("[Đã thu hồi] {}", m.text);
            }
        }
    }
    if let Some(last) = thread.messages.last() {
        thread.preview = if last.text.trim() == RECALLED_TEXT {
            "Tin nhắn đã được thu hồi".into()
        } else {
            last.text.clone()
        };
    }
    recalled_outgoing
}

/// Replaces an edited message's text and id, marking it edited.
pub(crate) fn apply_edit(
    thread: &mut Thread,
    old_msg_id: &str,
    new_text: &str,
    new_msg_id: &str,
    new_ts: i64,
) {
    if let Some(m) = thread.messages.iter_mut().find(|m| names(m, old_msg_id, new_ts)) {
        m.text = new_text.to_owned();
        m.edited = true;
        m.id = new_msg_id.to_owned();
        m.ts = new_ts;
    }
    if let Some(last) = thread.messages.last() {
        thread.preview = last.text.clone();
    }
}

/// Marks outgoing messages read up to each receipt's time (all of them when it has none).
pub(crate) fn apply_seen(threads: &mut [Thread], events: &[SeenEvent]) {
    for ev in events {
        if let Some(t) = threads.iter_mut().find(|t| t.id == ev.thread_id) {
            for m in t.messages.iter_mut().filter(|m| m.is_outgoing) {
                if ev.seen_ts == 0 || m.ts <= ev.seen_ts * 1000 + 5000 {
                    m.delivery = crate::message_model::DeliveryState::Read;
                }
            }
        }
    }
}

/// Clears this account's reaction on a message after the server confirmed it. Adding a
/// reaction needs nothing here: the count arrives with the `chat.reaction` echo.
/// Returns whether any message changed.
pub(crate) fn clear_own_reaction(
    inbox: &mut ReactionInbox,
    thread: &mut Thread,
    own_uin: &str,
    msg_id: &str,
    ts: i64,
) -> bool {
    let now_ms = crate::login::unix_now();
    let target = |m: &ChatMessage| (!msg_id.is_empty() && m.id == msg_id) || (ts > 0 && m.ts == ts);
    let client_message_id = thread
        .messages
        .iter()
        .find(|m| target(m))
        .map(|m| m.client_message_id.clone())
        .unwrap_or_default();
    let clear = |sender_id: &str| ReactionEvent {
        message_id: msg_id.to_owned(),
        client_message_id: client_message_id.clone(),
        thread_id: thread.id.clone(),
        sender_id: sender_id.to_owned(),
        r_type: -1,
        ts: now_ms,
        ..Default::default()
    };
    let mut events = vec![clear("0")];
    if !own_uin.is_empty() && own_uin != "0" {
        events.push(clear(own_uin));
    }
    inbox.record_new(&events);
    let mut changed = inbox.apply_to(&mut thread.messages);
    for m in thread.messages.iter_mut().filter(|m| target(m)) {
        for ev in &events {
            changed |= m.apply_reaction(ev);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thread() -> Thread {
        Thread {
            id: "t".into(),
            messages: vec![
                ChatMessage {
                    id: "1".into(),
                    text: "Chào".into(),
                    ..Default::default()
                },
                ChatMessage {
                    id: "2".into(),
                    text: "Ảnh".into(),
                    is_outgoing: true,
                    link_url: Some("https://example.com/a.jpg".into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn recall_clears_outgoing_content_and_keeps_incoming_text() {
        let mut t = thread();
        assert!(apply_recall(&mut t, "2", 0));
        assert_eq!(t.messages[1].text, RECALLED_TEXT);
        assert!(t.messages[1].link_url.is_none());
        assert_eq!(t.preview, "Tin nhắn đã được thu hồi");
        assert!(!apply_recall(&mut t, "1", 0));
        assert_eq!(t.messages[0].text, "[Đã thu hồi] Chào");
    }

    #[test]
    fn a_refused_pin_rolls_back_and_a_confirmed_one_keeps_its_topic() {
        let mut t = thread();
        let (sent, topic) = pin_optimistically(&mut t, "1", true).unwrap();
        assert!(sent.is_pinned && topic.is_empty());
        assert!(apply_pin_result(&mut t, "1", true, String::new(), true));
        assert!(!t.messages[0].is_pinned);
        pin_optimistically(&mut t, "1", true);
        assert!(apply_pin_result(&mut t, "1", true, "topic-9".into(), false));
        assert_eq!((t.messages[0].is_pinned, t.messages[0].board_topic_id.as_str()), (true, "topic-9"));
    }

    #[test]
    fn edit_and_delete_update_the_preview() {
        let mut t = thread();
        apply_edit(&mut t, "2", "Ảnh mới", "3", 9);
        assert_eq!((t.messages[1].id.as_str(), t.messages[1].edited), ("3", true));
        assert_eq!(t.preview, "Ảnh mới");
        apply_delete(&mut t, "3", 0);
        assert_eq!(t.messages.len(), 1);
        assert_eq!(t.preview, "Chào");
    }
}

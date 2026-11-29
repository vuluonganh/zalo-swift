//! Private pipe adapter for the macOS SwiftUI frontend and the desktop session worker.

use super::{messages, GuiEvent, GuiTx, WorkerCmd, KNOWN_THREADS, VANISH_THREADS, WORKER_TX};
use crate::chat::{merge_sent_message, merge_thread_into, ChatMessage, Thread};
use crate::session::Session;
use anyhow::{bail, Context, Result};
use base64::Engine;
use eframe::egui;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PAGE: usize = 150;
/// How many recent, still-empty conversations are filled in after sign-in.
const PRELOAD_THREADS: usize = 25;
/// How many more messages "load older" reveals at a time.
const PAGE_STEP: usize = 50;
/// Messages a conversation opens with: the latest ones; older pages load on scroll.
const VIEW_PAGE: usize = 50;
const MAX_COMMAND: u64 = 128 * 1024;
/// Most files one `send_files` command may queue.
const MAX_SEND_FILES: usize = 30;

/// Which image of a message Swift asks for.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
enum Variant {
    /// What the transcript shows: a photo's thumbnail, a sticker, a video's poster frame.
    Thumb,
    /// The full-size photo, for the viewer.
    Full,
    /// A conversation photo or an individual tile of its composite avatar.
    Avatar,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Self::Thumb => "thumb",
            Self::Full => "full",
            Self::Avatar => "avatar",
        }
    }
}

/// A media request waiting on the worker's image fetch.
struct MediaWaiter {
    thread_id: String,
    message_id: String,
    variant: Variant,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum Command {
    RequestQr,
    Refresh,
    Logout,
    Send {
        thread_id: String,
        text: String,
    },
    Call {
        thread_id: String,
        video: bool,
    },
    Answer {
        accept: bool,
    },
    EndCall,
    Media {
        microphone: bool,
        camera: bool,
    },
    CallPlayback {
        enabled: bool,
    },
    Download {
        thread_id: String,
        message_id: String,
    },
    Preview {
        thread_id: String,
        message_id: String,
    },
    /// Fetch one image of a message into the media cache; answered with `media`.
    FetchMedia {
        thread_id: String,
        #[serde(default)]
        message_id: String,
        variant: Variant,
    },
    /// Save a photo or video to Downloads; answered with `downloaded`.
    SaveMedia {
        thread_id: String,
        message_id: String,
    },
    /// Download a video or voice message for playback; answered with `video_ready`.
    OpenVideo {
        thread_id: String,
        message_id: String,
    },
    /// Reply to `message_id` with `text`.
    Reply {
        thread_id: String,
        message_id: String,
        text: String,
    },
    /// React with an emoji (`""` clears this account's reactions).
    React {
        thread_id: String,
        message_id: String,
        reaction: String,
    },
    Recall {
        thread_id: String,
        message_id: String,
    },
    /// Delete a message on this device only.
    DeleteMessage {
        thread_id: String,
        message_id: String,
    },
    Edit {
        thread_id: String,
        message_id: String,
        text: String,
    },
    Forward {
        thread_id: String,
        message_id: String,
        target_id: String,
    },
    /// The conversation is on screen: clear its unread count and send a read receipt.
    MarkRead {
        thread_id: String,
    },
    Typing {
        thread_id: String,
    },
    PinThread {
        thread_id: String,
        pin: bool,
    },
    MuteThread {
        thread_id: String,
        mute: bool,
    },
    MarkUnread {
        thread_id: String,
        unread: bool,
    },
    HideThread {
        thread_id: String,
    },
    /// The conversation is on screen: fetch its history from Zalo the first time, as egui
    /// does when a conversation opens; answered with `history_loaded`.
    OpenThread {
        thread_id: String,
    },
    /// Show older messages: more of the local history, then the server's.
    LoadOlder {
        thread_id: String,
    },
    /// Load the sticker store's pack list; answered with `sticker_store`.
    StickerStore,
    /// Load one pack's stickers; answered with `sticker_pack`.
    StickerPack {
        cate_id: u64,
        #[serde(default)]
        name: String,
    },
    SearchStickers {
        keyword: String,
    },
    SendSticker {
        thread_id: String,
        sticker_id: u64,
        cate_id: u64,
        #[serde(default)]
        sticker_type: u32,
    },
    /// Send a recorded voice note (16 kHz mono AAC in ADTS, like egui's).
    SendVoice {
        thread_id: String,
        path: String,
        duration: u64,
    },
    Translate {
        thread_id: String,
        message_id: String,
    },
    LookupPhone {
        phone: String,
    },
    /// Open (or create) the 1-1 conversation with a looked-up user.
    OpenUser {
        user_id: String,
    },
    AddFriend {
        user_id: String,
    },
    AcceptFriend {
        user_id: String,
    },
    /// Load a group's members; answered with `members`.
    Members {
        thread_id: String,
    },
    LeaveGroup {
        thread_id: String,
    },
    /// Pin or unpin a message for everyone in the conversation.
    PinMessage {
        thread_id: String,
        message_id: String,
        pin: bool,
    },
    /// Load the poll a message refers to; answered with `poll`.
    Poll {
        thread_id: String,
        message_id: String,
    },
    Vote {
        poll_id: String,
        option_ids: Vec<i64>,
    },
    /// Load a user's profile; answered with `profile`.
    Profile {
        user_id: String,
    },
    /// Ask the phone to send its message history (Zalo's "đồng bộ tin nhắn").
    SyncPhone,
    /// Fetch the server-side history of groups and Cloud của tôi.
    SyncHistory,
    /// Saved accounts on this Mac; answered with `accounts`.
    Accounts,
    SwitchAccount {
        user_id: String,
    },
    /// Forget a saved account (not the current one).
    RemoveAccount {
        user_id: String,
    },
    /// App lock state and preferences; answered with `lock_status`.
    LockStatus,
    /// Turn the app lock on with a passcode (4 digits, or 4–32 characters when `custom`).
    LockEnable {
        passcode: String,
        #[serde(default)]
        custom: bool,
    },
    /// Check a passcode; answered with `lock_result`.
    LockVerify {
        passcode: String,
    },
    /// Turn the app lock off after checking the passcode.
    LockDisable {
        passcode: String,
    },
    LockPreferences {
        idle_secs: u64,
        lock_on_sleep: bool,
        hide_notifications: bool,
    },
    /// Route the worker through an HTTP or SOCKS proxy (empty clears it).
    SetProxy {
        #[serde(default)]
        url: String,
    },
    /// Sign out and erase this account's local data.
    WipeData,
    /// Disappearing messages: 0 turns them off.
    SetVanish {
        thread_id: String,
        duration: i64,
    },
    /// Delete a conversation's history for this account.
    DeleteThread {
        thread_id: String,
    },
    /// Keep this account signed in and show the login screen for another.
    AddAccount,
    /// Leave "add account" and return to the account it started from.
    CancelAddAccount,
    LoginPassword {
        phone: String,
        password: String,
    },
    RejectFriend {
        user_id: String,
    },
    UndoFriend {
        user_id: String,
    },
    /// Sticker suggestions for a word being typed; answered with `sticker_suggestions`.
    SuggestStickers {
        keyword: String,
    },
    /// Preview a link the user is typing; answered with `link_preview`.
    ParseLink {
        url: String,
    },
    /// Save (star) or unsave a message.
    SaveMessage {
        thread_id: String,
        message_id: String,
        saved: bool,
    },
    /// Saved messages across conversations; answered with `saved`.
    ListSaved,
    /// Remind about a message at `at` (Unix seconds).
    Remind {
        thread_id: String,
        message_id: String,
        at: i64,
    },
    /// Pending reminders; answered with `reminders`.
    ListReminders,
    /// A group's private note on this Mac; answered with `note`.
    GroupNote {
        thread_id: String,
    },
    SetGroupNote {
        thread_id: String,
        text: String,
    },
    /// Activity statistics and a summary of a conversation; answered with `stats`.
    Stats {
        thread_id: String,
    },
    /// Microphones and cameras, and the chosen ones; answered with `devices`.
    Devices,
    SetDevices {
        #[serde(default)]
        mic_device: String,
        #[serde(default)]
        camera_device: String,
    },
    /// Invite group members into the current group call.
    InviteToCall {
        user_ids: Vec<String>,
    },
    /// Friends' recent posts; answered with `timeline`.
    Timeline,
    /// Upload local files to a conversation, `caption` on the first photo.
    SendFiles {
        thread_id: String,
        paths: Vec<String>,
        #[serde(default)]
        caption: String,
    },
}

enum Input {
    Command(Command),
    Invalid,
    // Boxed: worker events are far larger than the other inputs.
    Worker(Box<GuiEvent>),
    Closed,
}

#[derive(Default)]
struct Bridge {
    uin: String,
    threads: Vec<Thread>,
    video_available: bool,
    active_call: bool,
    preview_request: Option<String>,
    preview_sequence: u64,
    last_frame: Option<Instant>,
    /// Image fetches in flight, by worker key.
    media: HashMap<String, Vec<MediaWaiter>>,
    /// Video downloads in flight: their cache folder and the message they belong to.
    videos: Vec<(PathBuf, String, String)>,
    /// Media saves in flight, by URL.
    saves: Vec<String>,
    reactions: crate::reactions::ReactionInbox,
    /// Messages shown per conversation, when more than [`PAGE`].
    limits: HashMap<String, usize>,
    /// Unread incoming messages per conversation.
    unread: HashMap<String, usize>,
    /// Conversations the user marked unread.
    marked_unread: HashSet<String>,
    /// Sticker pack icons, by pack id.
    pack_icons: HashMap<u64, String>,
    /// The last phone lookup, for opening its conversation.
    looked_up: Option<(crate::chat::PhoneLookupResult, Option<crate::chat::VanishSetting>)>,
    translations: u64,
    /// Avatar and cover URLs of loaded profiles, by user id.
    profile_images: HashMap<String, (String, String)>,
    /// The account "add account" started from.
    adding_from: Option<String>,
    /// Conversations whose server history was requested this session.
    history_requested: HashSet<String>,
    /// Whether recent conversations were preloaded after this sign-in.
    preloaded: bool,
    /// Timeline photo URLs, by "<feed id>:<index>".
    feed_images: HashMap<String, String>,
}

fn queue(command: WorkerCmd) -> Result<()> {
    WORKER_TX
        .get()
        .context("Worker is unavailable")?
        .send(command)
        .map_err(|_| anyhow::anyhow!("Worker stopped"))
}

fn emit(event: Value) -> Result<()> {
    let mut out = io::stdout().lock();
    // Some legacy worker diagnostics share stdout. Only framed records are IPC events.
    out.write_all(b"ZALO ")?;
    serde_json::to_writer(&mut out, &event)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

fn encode_image(image: &egui::ColorImage, video: bool) -> Result<String> {
    use image::ImageEncoder;
    let width = u32::try_from(image.size[0])?;
    let height = u32::try_from(image.size[1])?;
    let mut bytes = Vec::new();
    if video {
        let pixels: Vec<u8> = image
            .pixels
            .iter()
            .flat_map(|p| [p.r(), p.g(), p.b()])
            .collect();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 70).encode(
            &pixels,
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )?;
    } else {
        let pixels: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(
            &pixels,
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )?;
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn attachment(message: &ChatMessage) -> Option<(&str, String)> {
    if recalled(message) || !messages::is_zalo_file_or_video_message(message) {
        return None;
    }
    let url = message.link_url.as_deref()?;
    if message.id.is_empty() || !crate::chat::is_safe_external_image_url(url) {
        return None;
    }
    Some((
        url,
        crate::chat::resolve_attachment_file_name(
            message.link_title.as_deref(),
            &message.text,
            url,
        ),
    ))
}

fn recalled(message: &ChatMessage) -> bool {
    message.kind == crate::message_model::MessageKind::Recall
        || message.text.trim() == crate::chat::VANISH_EXPIRED_TEXT
        || message.text.starts_with("[Đã thu hồi]")
}

fn is_video(message: &ChatMessage) -> bool {
    message.kind == crate::message_model::MessageKind::Video
        || message.link_src.as_deref() == Some("Video Zalo")
        || message.text.trim_start().starts_with("[Video]")
}

fn is_voice(message: &ChatMessage) -> bool {
    message.kind == crate::message_model::MessageKind::Voice
        || message.text.trim_start().starts_with("[Tin nhắn thoại]")
}

/// The web page a link message points to, when it has a title to show.
fn link_url(message: &ChatMessage) -> Option<&str> {
    let url = message.link_url.as_deref()?;
    let web = url.starts_with("https://") || url.starts_with("http://");
    (web && message.link_title.as_deref().is_some_and(|t| !t.trim().is_empty())).then_some(url)
}

/// What a message shows instead of text, if anything.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum MediaKind {
    Photo,
    Sticker,
    Video,
    Voice,
    /// A shared web link with a preview card.
    Link,
    /// A voice or video call record ("Cuộc gọi thoại đi · 2 phút 5 giây").
    Call,
}

impl MediaKind {
    fn of(message: &ChatMessage) -> Option<Self> {
        if recalled(message) {
            return None;
        }
        if messages::extract_call_card_view(message).is_some() {
            return Some(Self::Call);
        }
        if let Some((_, cid)) = messages::is_sticker_message(message) {
            // The bundled cat set is drawn from embedded GIFs, never fetched.
            return (cid != super::stickers::AMI_FAT_CAT_CATE_ID).then_some(Self::Sticker);
        }
        if messages::is_zalo_file_or_video_message(message) {
            attachment(message)?;
            if is_voice(message) {
                return Some(Self::Voice);
            }
            return is_video(message).then_some(Self::Video);
        }
        if messages::is_zalo_photo_message(message) && messages::photo_primary_url(message).is_some() {
            return Some(Self::Photo);
        }
        link_url(message).map(|_| Self::Link)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Photo => "photo",
            Self::Sticker => "sticker",
            Self::Video => "video",
            Self::Voice => "voice",
            Self::Link => "link",
            Self::Call => "call",
        }
    }
}

/// The URL of one image of `message`, if it has that image.
fn media_url(message: &ChatMessage, variant: Variant) -> Option<String> {
    match (MediaKind::of(message)?, variant) {
        (MediaKind::Sticker, Variant::Thumb | Variant::Full) => {
            let (sid, cid) = messages::is_sticker_message(message)?;
            Some(messages::sticker_url(sid, cid))
        }
        (MediaKind::Photo, Variant::Thumb) => messages::photo_primary_url(message).map(str::to_owned),
        (MediaKind::Photo, Variant::Full) => {
            let thumb = messages::photo_primary_url(message)?;
            Some(messages::photo_open_target(message, thumb))
        }
        (MediaKind::Video | MediaKind::Link, Variant::Thumb | Variant::Full) => message
            .link_thumb
            .as_deref()
            .filter(|url| crate::chat::is_safe_external_image_url(url))
            .map(str::to_owned),
        (MediaKind::Voice | MediaKind::Call, _) => None,
        (_, Variant::Avatar) => None,
    }
}

/// A call record as egui reads it (`extract_call_card_view`): title, status line without
/// its direction arrow, and what kind of call it was.
fn call_dto(message: &ChatMessage) -> Option<Value> {
    let card = messages::extract_call_card_view(message)?;
    let incoming = card.status_badge.starts_with('↙');
    let detail = card.status_badge.trim_start_matches(['↙', '↗']).trim().to_owned();
    Some(json!({
        "title": card.title,
        "detail": detail,
        "reason": card.reason,
        "video": card.is_video,
        "missed": card.is_missed_or_failed,
        "incoming": incoming,
    }))
}

fn media_dto(message: &ChatMessage) -> Option<Value> {
    let kind = MediaKind::of(message)?;
    let caption = match kind {
        MediaKind::Photo => messages::extract_photo_user_caption(message),
        _ => None,
    };
    let link = (kind == MediaKind::Link).then(|| {
        let url = link_url(message).unwrap_or_default();
        json!({
            "url": url,
            "title": message.link_title,
            "description": message.link_desc,
            "domain": url.split("://").nth(1).and_then(|rest| rest.split('/').next()),
        })
    });
    Some(json!({
        "kind": kind.name(),
        "link": link,
        "call": (kind == MediaKind::Call).then(|| call_dto(message)).flatten(),
        "caption": caption,
        "album": message.media_group.as_ref().map(|group| &group.id),
        "has_thumb": media_url(message, Variant::Thumb).is_some(),
    }))
}

/// The worker's cache lives under its data directory, independent of the SwiftUI process.
fn media_cache_path(key: &str) -> PathBuf {
    let path = crate::account_manager::ensure_media_cache_dir().join(format!("{key}.png"));
    std::env::current_dir().map_or(path.clone(), |directory| directory.join(path))
}

fn avatar_photo(url: &str) -> Option<&str> {
    let url = url.trim();
    let path = url.split(['?', '#']).next().unwrap_or(url);
    (!path.trim_end_matches('/').ends_with("/default") && crate::chat::is_safe_external_image_url(url))
        .then_some(url)
}

fn avatar_token(url: &str) -> String {
    crate::crypto::md5_hex(url)
}

fn avatar_tiles(avatar: &str) -> Vec<(&str, Option<&str>)> {
    avatar.strip_prefix("multi:").into_iter()
        .flat_map(|slots| slots.split(';').skip(1))
        .filter_map(|slot| slot.split_once('|'))
        .take(4)
        .map(|(name, url)| (name.trim(), avatar_photo(url)))
        .collect()
}

fn conversation_avatar_url(avatar: &str, token: &str) -> Option<String> {
    if let Some(url) = avatar_photo(avatar) {
        return (token.is_empty() || avatar_token(url) == token).then(|| url.to_owned());
    }
    avatar_tiles(avatar).into_iter().filter_map(|(_, url)| url)
        .find(|url| avatar_token(url) == token).map(str::to_owned)
}

fn media_key(variant: Variant, url: &str) -> String {
    format!("swift_{}_{}", variant.name(), crate::crypto::md5_hex(url))
}

/// One conversation as the SwiftUI app reads it: its newest messages, with media described
/// but never their URLs (Swift asks for images by message id).
pub fn chat_dto(thread: &Thread) -> Value {
    chat_view(thread, PAGE, 0, "")
}

/// How a group message names its sender: the member's name, else the raw sender when it
/// is not an id.
fn sender_name(thread: &Thread, message: &ChatMessage) -> Option<String> {
    if !thread.is_group || message.is_outgoing {
        return None;
    }
    thread
        .presentation
        .members
        .iter()
        .find(|member| member.id == message.sender && !member.name.is_empty())
        .map(|member| member.name.clone())
        .or_else(|| {
            (!message.sender.is_empty() && !message.sender.chars().all(|c| c.is_ascii_digit()))
                .then(|| message.sender.clone())
        })
}

fn delivery(message: &ChatMessage) -> Option<&'static str> {
    use crate::message_model::DeliveryState;
    if !message.is_outgoing {
        return None;
    }
    match message.delivery {
        DeliveryState::Pending => Some("sending"),
        DeliveryState::ServerAccepted | DeliveryState::Delivered => Some("sent"),
        DeliveryState::Read => Some("read"),
        DeliveryState::Failed => Some("failed"),
        DeliveryState::Unknown | DeliveryState::DeliveryUnknown => None,
    }
}

fn chat_view(thread: &Thread, limit: usize, unread: usize, own_uin: &str) -> Value {
    let rows: Vec<_> = thread.messages.iter().enumerate().rev().take(limit).rev().map(|(index, message)| {
        let file = attachment(message);
        let reactions: Vec<_> = message
            .reaction_summaries
            .iter()
            .filter(|summary| summary.count > 0)
            .map(|summary| json!({
                "emoji": summary.emoji,
                "count": summary.count,
                "mine": !own_uin.is_empty() && summary.reactor_ids.iter().any(|id| id == own_uin),
            }))
            .collect();
        let reply = message.reply_to_text.as_deref().filter(|text| !text.trim().is_empty()).map(|text| json!({
            "sender": message.reply_to_sender.as_deref().map(|sender| {
                thread.presentation.members.iter().find(|m| m.id == sender).map_or(sender, |m| m.name.as_str())
            }),
            "text": text,
        }));
        json!({
            "id": message.id, "row_id": if message.id.is_empty() { Some(format!("local:{}:{index}", message.ts)) } else { None },
            "sender": message.sender, "text": message.text,
            "ts": crate::clock::normalize_ts_ms(message.ts), "time": crate::clock::message_time(message.ts),
            "is_outgoing": message.is_outgoing,
            "link_title": file.as_ref().map(|(_, name)| name),
            "can_preview": file.as_ref().is_some_and(|(_, name)| messages::previewable_ext(name)),
            "media": media_dto(message),
            "sender_name": sender_name(thread, message),
            "reply": reply,
            "reactions": reactions,
            "edited": message.edited,
            "recalled": recalled(message) || message.text.trim() == super::thread_ops::RECALLED_TEXT,
            "delivery": delivery(message),
            "translation": message.translation,
            "pinned": message.is_pinned,
            "saved": message.is_starred,
            "poll": crate::poll::poll_ref(message).map(|poll| json!({"id": poll.poll_id, "question": poll.question})),
        })
    }).collect();
    let avatar = thread.avatar.as_deref().unwrap_or_default();
    let photo = avatar_photo(avatar);
    let tiles = avatar_tiles(avatar);
    let composite = tiles.iter().any(|(_, url)| url.is_some()).then(|| {
        tiles.into_iter().map(|(name, url)| json!({"name":name,"key":url.map(avatar_token)})).collect::<Vec<_>>()
    });
    json!({
        "id": thread.id, "name": thread.name, "preview": thread.preview, "time": thread.time,
        "last_ts": thread.presentation.last_message_ts, "messages": rows,
        "is_group": thread.is_group,
        "unread": unread,
        "pinned": thread.presentation.pinned,
        "muted": thread.presentation.muted,
        "member_count": thread.presentation.member_count,
        "has_older": thread.messages.len() > limit || thread.messages.len() >= limit.min(VIEW_PAGE),
        "vanish": thread.vanish.as_ref().filter(|v| v.enabled()).map(|v| v.duration_sec),
        "has_avatar": photo.is_some(),
        "avatar_key": photo.map(avatar_token),
        "avatar_tiles": composite
    })
}

/// Checks a passcode against the saved lock, counting failures and lockouts on disk.
fn verify_lock(passcode: &str) -> Result<crate::app_lock::VerifyOutcome> {
    let Some(mut config) = crate::app_lock::AppLockConfig::load_default()? else {
        return Ok(crate::app_lock::VerifyOutcome::Unlocked);
    };
    let outcome = config.verify_attempt(passcode, chrono::Utc::now().timestamp());
    config.save_default()?;
    Ok(outcome)
}

fn lock_result(outcome: crate::app_lock::VerifyOutcome) -> Value {
    use crate::app_lock::VerifyOutcome;
    match outcome {
        VerifyOutcome::Unlocked => json!({"event":"lock_result","state":"unlocked"}),
        VerifyOutcome::Wrong { remaining_attempts } => {
            json!({"event":"lock_result","state":"wrong","code":remaining_attempts})
        }
        VerifyOutcome::LockedOut { remaining_secs } => {
            json!({"event":"lock_result","state":"locked_out","code":remaining_secs})
        }
    }
}

fn emit_lock_status() -> Result<()> {
    let config = crate::app_lock::AppLockConfig::load_default().ok().flatten();
    let enabled = config.as_ref().is_some_and(|c| c.enabled);
    emit(json!({"event":"lock_status","lock": {
        "enabled": enabled,
        "custom": config.as_ref().is_some_and(|c| c.mode == crate::app_lock::PasscodeMode::Custom),
        "idle_secs": config.as_ref().map_or(0, |c| c.idle_timeout_secs),
        "lock_on_sleep": config.as_ref().is_none_or(|c| c.lock_on_sleep),
        "hide_notifications": config.as_ref().is_none_or(|c| c.hide_notifications_when_locked),
    }}))
}

fn option_json(option: &crate::poll::PollOption) -> Value {
    json!({"id": option.id, "content": option.content, "votes": option.votes, "voted": option.voted})
}

fn poll_json(detail: &crate::poll::PollDetail) -> Value {
    json!({
        "id": detail.poll_id,
        "question": detail.question,
        "options": detail.options.iter().map(option_json).collect::<Vec<_>>(),
        "closed": detail.closed,
        "multiple": detail.allow_multi_choices,
        "anonymous": detail.is_anonymous,
        "voters": detail.num_vote,
    })
}

fn friendship(status: crate::chat::FriendshipStatus) -> &'static str {
    use crate::chat::FriendshipStatus;
    match status {
        FriendshipStatus::Friend => "friend",
        FriendshipStatus::OutgoingPending => "requested",
        FriendshipStatus::IncomingPending => "incoming",
        FriendshipStatus::Stranger => "stranger",
        FriendshipStatus::Unknown => "unknown",
    }
}

fn emit_media(waiter: &MediaWaiter, path: Option<&Path>) -> Result<()> {
    emit(json!({
        "event": if path.is_some() { "media" } else { "media_failed" },
        "thread_id": waiter.thread_id,
        "message_id": waiter.message_id,
        "variant": waiter.variant.name(),
        "path": path,
    }))
}

impl Bridge {
    fn view(&self, thread: &Thread) -> Value {
        let unread = self.unread.get(&thread.id).copied().unwrap_or(0)
            + usize::from(self.marked_unread.contains(&thread.id));
        chat_view(
            thread,
            self.limits.get(&thread.id).copied().unwrap_or(VIEW_PAGE),
            unread,
            &self.uin,
        )
    }

    /// A conversation whose newest message is ours, sent from this or another device, has
    /// been read up to there: advance its read point so it stops counting as unread.
    fn read_where_answered(&mut self, changed: &[String]) {
        let mut reads = Vec::new();
        for thread in self.threads.iter_mut().filter(|t| changed.contains(&t.id)) {
            if thread.messages.last().is_some_and(|m| m.is_outgoing) {
                let before = thread.unread.last_seen_id.clone();
                if let Some(seen) = super::advance_thread_read_point(thread) {
                    if before.as_deref() != Some(seen.as_str()) {
                        reads.push((thread.id.clone(), seen));
                    }
                }
            }
        }
        if reads.is_empty() {
            return;
        }
        for (thread_id, _) in &reads {
            self.marked_unread.remove(thread_id);
        }
        let db = crate::store::db_path_for_account(&self.uin);
        std::thread::spawn(move || {
            if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                for (thread_id, seen) in reads {
                    let _ = store.set_thread_read(&thread_id, &seen);
                }
            }
        });
    }

    /// Asks the worker for a conversation's server history once per session, while it
    /// holds less than a page of messages. Returns whether a request went out.
    fn request_history(&mut self, thread_id: &str) -> bool {
        let Some(t) = self
            .threads
            .iter()
            .find(|t| t.id == thread_id && !t.presentation.hidden)
        else {
            return false;
        };
        if t.messages.len() >= PAGE || self.history_requested.contains(thread_id) {
            return false;
        }
        let t_len = t.messages.len();
        let command = WorkerCmd::LoadGroupHistory {
            group_id: t.id.clone(),
            is_group: t.is_group,
            have: t_len,
        };
        if queue(command).is_err() {
            return false;
        }
        self.history_requested.insert(thread_id.to_owned());
        crate::logger::log_sync(&format!("swift: tải lịch sử khi mở hội thoại ({} tin sẵn có)", t_len));
        true
    }

    /// After sign-in, fills the most recent conversations that have no messages yet, so the
    /// sidebar shows their last message. Spaced out to stay gentle on Zalo's servers.
    fn preload_recent(&mut self) {
        if self.preloaded {
            return;
        }
        self.preloaded = true;
        let mut recent: Vec<&Thread> = self
            .threads
            .iter()
            .filter(|t| !t.presentation.hidden && t.messages.is_empty())
            .collect();
        recent.sort_by_key(|t| std::cmp::Reverse(t.presentation.last_message_ts));
        let commands: Vec<_> = recent
            .iter()
            .take(PRELOAD_THREADS)
            .map(|t| WorkerCmd::LoadGroupHistory {
                group_id: t.id.clone(),
                is_group: t.is_group,
                have: 0,
            })
            .collect();
        for t in recent.iter().take(PRELOAD_THREADS) {
            self.history_requested.insert(t.id.clone());
        }
        crate::logger::log_sync(&format!("swift: tải trước lịch sử {} hội thoại gần đây", commands.len()));
        std::thread::spawn(move || {
            for command in commands {
                if queue(command).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(350));
            }
        });
    }

    fn thread_mut(&mut self, thread_id: &str) -> Option<&mut Thread> {
        self.threads.iter_mut().find(|t| t.id == thread_id)
    }

    fn publish_known(&self) {
        if let Ok(mut known) = KNOWN_THREADS.lock() {
            *known = self
                .threads
                .iter()
                .map(|t| (t.id.clone(), t.name.clone(), t.is_group))
                .collect();
        }
        if let Ok(mut watch) = VANISH_THREADS.lock() {
            *watch = self
                .threads
                .iter()
                .filter(|t| t.vanish.as_ref().is_some_and(|v| v.enabled()))
                .map(|t| t.id.clone())
                .collect();
        }
    }

    fn publish_changed(&self, changed: &[String]) -> Result<()> {
        let updates: Vec<_> = self
            .threads
            .iter()
            .filter(|t| changed.contains(&t.id))
            .collect();
        if updates.is_empty() {
            return Ok(());
        }
        let visible = updates
            .iter()
            .filter(|t| !t.presentation.hidden)
            .map(|t| self.view(t))
            .collect::<Vec<_>>();
        let hidden = updates
            .iter()
            .filter(|t| t.presentation.hidden)
            .map(|t| &t.id)
            .collect::<Vec<_>>();
        // The worker writes the complete thread cache. Swift only needs the changed rows.
        queue(WorkerCmd::PersistThreads {
            uin: self.uin.clone(),
            threads: self.threads.clone(),
        })?;
        emit(json!({"event":"threads","chats":visible,"removed":hidden}))
    }

    fn merge(&mut self, incoming: Vec<Thread>) -> Result<()> {
        if self.uin.is_empty() {
            return Ok(());
        }
        let mut changed = Vec::with_capacity(incoming.len());
        for thread in incoming {
            if thread.id.is_empty() {
                continue;
            }
            changed.push(thread.id.clone());
            if let Some(current) = self.threads.iter_mut().find(|t| t.id == thread.id) {
                merge_thread_into(current, thread, false);
            } else {
                self.threads.push(thread);
            }
        }
        self.publish_known();
        self.read_where_answered(&changed);
        self.unread = super::unread_counts_from_read_points(&self.threads);
        if changed.is_empty() && self.threads.is_empty() {
            return emit(json!({"event":"threads","chats":[],"removed":[]}));
        }
        self.publish_changed(&changed)
    }

    fn ack(&mut self, thread_id: String, message: ChatMessage) -> Result<()> {
        if self.uin.is_empty() {
            return Ok(());
        }
        let acknowledges_send = !message.client_message_id.is_empty();
        if let Some(thread) = self.threads.iter_mut().find(|t| t.id == thread_id) {
            merge_sent_message(thread, message);
            self.publish_changed(std::slice::from_ref(&thread_id))?;
        }
        if acknowledges_send {
            emit(json!({"event":"sent","thread_id":thread_id}))?;
        }
        Ok(())
    }

    fn worker(&mut self, event: GuiEvent) -> Result<()> {
        match event {
            GuiEvent::QrReady { qr_image, .. } => {
                emit(json!({"event":"qr","image":encode_image(&qr_image,false)?}))
            }
            GuiEvent::QrScanned { .. } => emit(json!({"event":"qr_scanned"})),
            GuiEvent::LoginSuccess { name, uin, .. }
                if !uin.is_empty() && uin == crate::account_manager::active_uin() =>
            {
                if self.uin != uin {
                    self.threads.clear();
                    self.uin = uin;
                }
                self.adding_from = None;
                emit(
                    json!({"event":"signed_in","name":name,"video_available":self.video_available}),
                )
            }
            GuiEvent::LoginFailed(_) if self.uin.is_empty() => {
                emit(json!({"event":"login_failed"}))
            }
            GuiEvent::SessionExpired(_) | GuiEvent::LoggedOut => {
                self.uin.clear();
                self.threads.clear();
                self.media.clear();
                self.videos.clear();
                self.saves.clear();
                self.limits.clear();
                self.unread.clear();
                self.marked_unread.clear();
                self.history_requested.clear();
                self.preloaded = false;
                self.active_call = false;
                self.preview_request = None;
                self.publish_known();
                // Expiry queues a new ticket in the existing worker. Explicit logout does not.
                if matches!(event, GuiEvent::LoggedOut) {
                    queue(WorkerCmd::RequestQr)?;
                }
                emit(json!({"event":"signed_out"}))
            }
            GuiEvent::ThreadsUpdated(threads) => self.merge(threads),
            GuiEvent::PhoneSyncFinished {
                manual, threads, added, cancelled, error, phone_error, warnings, ..
            } => {
                let result = self.merge(threads);
                if manual {
                    let problem = error.or(phone_error).or_else(|| warnings.into_iter().next());
                    emit(json!({"event":"sync_finished","state":"phone","code":added,
                        "text":problem,"cancelled":cancelled}))?;
                }
                result
            }
            GuiEvent::PhoneSyncProgress { manual: true, progress, status } => {
                emit(json!({"event":"sync_progress","state":"phone","progress":progress,"text":status}))
            }
            GuiEvent::HistorySyncProgress { completed, total, status } => {
                let progress = completed as f64 / total.max(1) as f64;
                emit(json!({"event":"sync_progress","state":"history","progress":progress,"text":status}))
            }
            GuiEvent::SyncBusy { phone } => {
                let kind = if phone { "phone" } else { "history" };
                emit(json!({"event":"sync_finished","state":kind,
                    "text":"Đang có tiến trình đồng bộ. Vui lòng chờ rồi thử lại."}))
            }
            GuiEvent::SyncFinished { added, errors, cancelled } => {
                emit(json!({"event":"sync_finished","state":"history","code":added,"text":errors.first(),
                    "cancelled":cancelled}))
            }
            GuiEvent::MessageSent {
                client_message_id,
                thread_id,
                text,
                msg_id,
            } => {
                let ts = chrono::Local::now().timestamp_millis();
                self.ack(
                    thread_id,
                    ChatMessage {
                        id: if msg_id.is_empty() {
                            format!("out_{client_message_id}")
                        } else {
                            msg_id
                        },
                        client_message_id,
                        text,
                        ts,
                        is_outgoing: true,
                        sender: self.uin.clone(),
                        ..Default::default()
                    },
                )
            }
            GuiEvent::QuoteSent {
                client_message_id,
                thread_id,
                text,
                msg_id,
                quoted,
            } => {
                if let Some(t) = self.thread_mut(&thread_id) {
                    t.preview = text.clone();
                    merge_sent_message(
                        t,
                        super::thread_ops::quote_reply(client_message_id, text, msg_id, &quoted),
                    );
                    self.publish_changed(std::slice::from_ref(&thread_id))?;
                }
                emit(json!({"event":"sent","thread_id":thread_id}))
            }
            GuiEvent::Reacted {
                thread_id,
                msg_id,
                ts,
                reaction,
            } => {
                if crate::chat::is_clear_reaction(&reaction) {
                    let uin = self.uin.clone();
                    let mut inbox = std::mem::take(&mut self.reactions);
                    let changed = self
                        .thread_mut(&thread_id)
                        .is_some_and(|t| super::thread_ops::clear_own_reaction(&mut inbox, t, &uin, &msg_id, ts));
                    self.reactions = inbox;
                    if changed {
                        self.publish_changed(&[thread_id])?;
                    }
                }
                Ok(())
            }
            GuiEvent::ReactionEventsReceived(events) => {
                self.reactions.record_new(&events);
                let mut changed = Vec::new();
                for thread in &mut self.threads {
                    if self.reactions.apply_to(&mut thread.messages) {
                        changed.push(thread.id.clone());
                    }
                }
                self.publish_changed(&changed)
            }
            GuiEvent::MessageDeleted {
                thread_id,
                msg_id,
                ts,
            } => {
                if let Some(t) = self.thread_mut(&thread_id) {
                    super::thread_ops::apply_delete(t, &msg_id, ts);
                    self.publish_changed(&[thread_id])?;
                }
                Ok(())
            }
            GuiEvent::MessageRecalled {
                thread_id,
                msg_id,
                ts,
            } => {
                let Some(t) = self.thread_mut(&thread_id) else {
                    return Ok(());
                };
                if super::thread_ops::apply_recall(t, &msg_id, ts) {
                    let db = crate::store::db_path_for_account(&self.uin);
                    let (tid, mid) = (thread_id.clone(), msg_id.clone());
                    std::thread::spawn(move || {
                        if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                            let _ = store.mark_outgoing_recalled(&tid, &mid, ts);
                        }
                    });
                }
                self.publish_changed(&[thread_id])
            }
            GuiEvent::MessageEdited {
                thread_id,
                old_msg_id,
                old_text,
                new_text,
                new_msg_id,
                new_ts,
            } => {
                let Some(t) = self.thread_mut(&thread_id) else {
                    return Ok(());
                };
                super::thread_ops::apply_edit(t, &old_msg_id, &new_text, &new_msg_id, new_ts);
                let db = crate::store::db_path_for_account(&self.uin);
                let tid = thread_id.clone();
                std::thread::spawn(move || {
                    if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                        let _ = store.save_message_edit(&old_msg_id, &tid, &old_text, new_ts);
                    }
                });
                self.publish_changed(&[thread_id])
            }
            GuiEvent::SeenEventsReceived(events) => {
                super::thread_ops::apply_seen(&mut self.threads, &events);
                let changed: Vec<_> = events.into_iter().map(|ev| ev.thread_id).collect();
                self.publish_changed(&changed)
            }
            GuiEvent::TypingEventsReceived(events) => {
                for ev in events {
                    let Some(t) = self.threads.iter().find(|t| t.id == ev.thread_id) else {
                        continue;
                    };
                    let name = if t.is_group {
                        t.presentation
                            .members
                            .iter()
                            .find(|m| m.id == ev.uid)
                            .map_or_else(|| "Thành viên".to_owned(), |m| m.name.clone())
                    } else {
                        t.name.clone()
                    };
                    emit(json!({"event":"typing","thread_id":ev.thread_id,"name":name,
                        "state": if ev.is_typing { "typing" } else { "stopped" }}))?;
                }
                Ok(())
            }
            GuiEvent::HistoryLoadFinished { thread_id, added } => {
                if added.is_none() {
                    // A failed load may be retried the next time the conversation opens.
                    self.history_requested.remove(&thread_id);
                }
                emit(json!({"event":"history_loaded","thread_id":thread_id,"code":added.map(|n| n as i64)}))
            }
            GuiEvent::ForwardFinished { error, .. } => {
                if error.is_some() {
                    emit(json!({"event":"forward_failed"}))
                } else {
                    emit(json!({"event":"forwarded"}))
                }
            }
            GuiEvent::StickerSent {
                client_message_id,
                thread_id,
                msg_id,
                sticker_id,
                cate_id,
                sticker_type,
            } => {
                if let Some(t) = self.thread_mut(&thread_id) {
                    t.preview = "[Nhãn dán]".into();
                    merge_sent_message(
                        t,
                        super::thread_ops::sticker_message(
                            client_message_id,
                            msg_id,
                            sticker_id,
                            cate_id,
                            sticker_type,
                        ),
                    );
                    self.publish_changed(&[thread_id])?;
                }
                Ok(())
            }
            GuiEvent::StickerStoreLoaded(packs) => {
                self.pack_icons = packs.iter().map(|p| (p.id, p.icon_url.clone())).collect();
                let packs: Vec<_> = packs
                    .iter()
                    .map(|p| json!({"id": p.id, "name": p.name, "count": p.total_image}))
                    .collect();
                emit(json!({"event":"sticker_store","packs":packs}))
            }
            GuiEvent::StickerPackItemsLoaded { cate_id, items, .. } => {
                emit(json!({"event":"sticker_pack","cate_id":cate_id,"items":items}))
            }
            GuiEvent::StickerSearchResults { keyword, items } => {
                emit(json!({"event":"sticker_search","text":keyword,"items":items}))
            }
            GuiEvent::MessageTranslated {
                thread_id,
                msg_id,
                text,
                ..
            } => {
                if let Some(message) = self
                    .thread_mut(&thread_id)
                    .and_then(|t| t.messages.iter_mut().find(|m| m.id == msg_id))
                {
                    message.translation = Some(text);
                    self.publish_changed(&[thread_id])?;
                }
                Ok(())
            }
            GuiEvent::PhoneLookupSuccess(result, vanish) => {
                let user = json!({
                    "user_id": result.user_id,
                    "name": if result.display_name.is_empty() { &result.zalo_name } else { &result.display_name },
                    "phone": result.phone,
                    "friendship": friendship(result.friendship),
                    "has_chat": self.threads.iter().any(|t| t.id == result.user_id),
                });
                self.looked_up = Some((result, vanish));
                emit(json!({"event":"phone_result","user":user}))
            }
            GuiEvent::PhoneLookupFailed(error) => {
                emit(json!({"event":"phone_failed","text":error}))
            }
            GuiEvent::FriendStatusChecked { user_id, status, .. } => {
                emit(json!({"event":"friend_status","thread_id":user_id,"state":friendship(status)}))
            }
            GuiEvent::GroupMembersLoaded { group_id, members } => {
                let list: Vec<_> = members
                    .iter()
                    .map(|m| json!({"id": m.id, "name": m.name, "role": m.role,
                        "has_avatar": m.avatar.as_deref().is_some_and(crate::chat::is_safe_external_image_url)}))
                    .collect();
                if let Some(t) = self.thread_mut(&group_id) {
                    t.presentation.member_count = Some(members.len() as u64);
                    t.presentation.members = members;
                    self.publish_changed(std::slice::from_ref(&group_id))?;
                }
                emit(json!({"event":"members","thread_id":group_id,"members":list}))
            }
            GuiEvent::GroupLeft { group_id, success, error } => {
                if success {
                    self.threads.retain(|t| t.id != group_id);
                    self.publish_known();
                    emit(json!({"event":"threads","chats":[],"removed":[group_id]}))
                } else {
                    emit(json!({"event":"action_failed","text":error}))
                }
            }
            GuiEvent::MessagePinResult {
                thread_id,
                msg_id,
                pin,
                topic_id,
                error,
            } => {
                let failed = error.is_some();
                if let Some(t) = self.thread_mut(&thread_id) {
                    if super::thread_ops::apply_pin_result(t, &msg_id, pin, topic_id, failed) {
                        self.publish_changed(std::slice::from_ref(&thread_id))?;
                    }
                }
                if failed {
                    emit(json!({"event":"action_failed","text":error}))?;
                }
                Ok(())
            }
            GuiEvent::PollDetailLoaded { poll_id, result } => match result {
                Ok(detail) => emit(json!({"event":"poll","poll": poll_json(&detail)})),
                Err(error) => emit(json!({"event":"poll_failed","thread_id":poll_id,"text":error})),
            },
            GuiEvent::PollVoted { poll_id, result } => match result {
                Ok(options) => emit(json!({"event":"poll_voted","thread_id":poll_id,
                    "options": options.iter().map(option_json).collect::<Vec<_>>()})),
                Err(error) => emit(json!({"event":"action_failed","text":error})),
            },
            GuiEvent::SocialProfileLoaded(result) => match result {
                Ok(profile) => {
                    self.profile_images.insert(
                        profile.uid.clone(),
                        (profile.avatar_url.clone(), profile.cover_url.clone()),
                    );
                    emit(json!({"event":"profile","profile":{
                        "id": profile.uid,
                        "name": if profile.display_name.is_empty() { &profile.zalo_name } else { &profile.display_name },
                        "username": profile.username,
                        "status": profile.status,
                        "birthday": profile.sdob,
                        "gender": profile.gender,
                        "is_friend": profile.is_friend,
                        "has_avatar": crate::chat::is_safe_external_image_url(&profile.avatar_url),
                        "has_cover": crate::chat::is_safe_external_image_url(&profile.cover_url),
                    }}))
                }
                Err(error) => emit(json!({"event":"action_failed","text":error})),
            },
            GuiEvent::AccountSwitched {
                uin,
                name,
                threads,
                ..
            } => {
                self.uin = uin;
                crate::account_manager::set_active_uin(&self.uin);
                let removed: Vec<_> = self.threads.drain(..).map(|t| t.id).collect();
                self.media.clear();
                self.limits.clear();
                self.marked_unread.clear();
                self.history_requested.clear();
                self.preloaded = false;
                emit(json!({"event":"threads","chats":[],"removed":removed}))?;
                emit(json!({"event":"signed_in","state":"account_switched","name":name,"video_available":self.video_available}))?;
                self.merge(threads)
            }
            GuiEvent::ProxyUpdated(result) => match result {
                Ok(proxy) => emit(json!({"event":"proxy","text":proxy})),
                Err(error) => emit(json!({"event":"action_failed","text":error})),
            },
            GuiEvent::LocalDataWiped => {
                self.uin.clear();
                self.threads.clear();
                self.publish_known();
                queue(WorkerCmd::RequestQr)?;
                emit(json!({"event":"signed_out"}))
            }
            GuiEvent::VanishSettingChanged {
                thread_id,
                duration_sec,
                started_at_sec,
            } => {
                if let Some(t) = self.thread_mut(&thread_id) {
                    t.vanish = (duration_sec > 0).then_some(crate::chat::VanishSetting {
                        duration_sec,
                        started_at_sec,
                    });
                }
                self.publish_known();
                self.publish_changed(&[thread_id])
            }
            GuiEvent::ComposerStickerSuggestions { keyword, items } => {
                emit(json!({"event":"sticker_suggestions","text":keyword,"items":items}))
            }
            GuiEvent::LinkPreviewReady(meta) => emit(json!({"event":"link_preview","link": {
                "url": meta.url,
                "title": meta.title,
                "description": meta.desc,
                "domain": meta.url.split("://").nth(1).and_then(|rest| rest.split('/').next()),
            }})),
            GuiEvent::ReminderDue(items) => {
                let items: Vec<_> = items.iter().map(|r| self.reminder_json(r)).collect();
                emit(json!({"event":"reminder_due","reminders":items}))
            }
            GuiEvent::SocialTimelineLoaded(result) => match result {
                Ok((_, items)) => {
                    self.feed_images.clear();
                    let posts: Vec<_> = items
                        .iter()
                        .map(|item| {
                            let mut photos = 0;
                            for (index, media) in item.media_list.iter().enumerate() {
                                let url = if media.thumbnail.is_empty() { &media.url } else { &media.thumbnail };
                                self.feed_images.insert(format!("{}:{index}", item.feed_id), url.clone());
                                photos += 1;
                            }
                            json!({
                                "id": item.feed_id,
                                "author": item.author.display_name,
                                "author_id": item.author.uid,
                                "date": item.date_str,
                                "content": item.content,
                                "photos": photos,
                                "likes": item.reaction.like_count,
                                "comments": item.reaction.comment_count,
                            })
                        })
                        .collect();
                    emit(json!({"event":"timeline","posts":posts}))
                }
                Err(error) => emit(json!({"event":"action_failed","text":error})),
            },
            GuiEvent::AttachmentSent { thread_id, msg } => {
                self.ack(thread_id.clone(), msg)?;
                emit(json!({"event":"attachment_sent","thread_id":thread_id}))
            }
            GuiEvent::SendFailed { thread_id, .. } => {
                emit(json!({"event":"send_failed","thread_id":thread_id}))
            }
            GuiEvent::StickerImageReady { key, .. } if self.media.contains_key(&key) => {
                self.media_finished(&key, true)
            }
            GuiEvent::StickerImageFailed { key } if self.media.contains_key(&key) => {
                self.media_finished(&key, false)
            }
            GuiEvent::MediaSaved { url, result } if self.saves.contains(&url) => {
                self.saves.retain(|pending| pending != &url);
                match result {
                    Ok((_, path)) => emit(json!({"event":"downloaded","path":path})),
                    Err(_) => emit(json!({"event":"download_failed"})),
                }
            }
            GuiEvent::VanishExpired {
                thread_id,
                expired_ids,
            } => {
                if let Some(thread) = self.threads.iter_mut().find(|t| t.id == thread_id) {
                    for msg in &mut thread.messages {
                        if expired_ids.contains(&msg.id) {
                            crate::chat::apply_vanish_expiry(msg);
                        }
                    }
                    self.publish_changed(&[thread_id])?;
                }
                Ok(())
            }
            GuiEvent::IncomingCall {
                caller_id,
                caller_name,
                is_video,
                ..
            } if !self.uin.is_empty() => {
                crate::media::set_call_playback_muted(false);
                self.active_call = true;
                let name = self
                    .threads
                    .iter()
                    .find(|t| t.id == caller_id)
                    .map_or(caller_name.as_str(), |t| t.name.as_str());
                emit(json!({"event":"incoming_call","name":name,"video":is_video,"thread_id":caller_id}))
            }
            GuiEvent::CallStateChanged(state) => {
                if state == "free" {
                    self.active_call = false;
                    self.last_frame = None;
                }
                emit(json!({"event":"call_state","state":state}))
            }
            GuiEvent::CallRejected { code, .. } => {
                self.active_call = false;
                self.last_frame = None;
                emit(json!({"event":"call_failed","code":code}))
            }
            GuiEvent::StickerImageReady { key, image }
                if self.active_call && key == "call_remote_video" =>
            {
                if self
                    .last_frame
                    .is_some_and(|last| last.elapsed() < Duration::from_millis(125))
                {
                    return Ok(());
                }
                self.last_frame = Some(Instant::now());
                emit(json!({"event":"call_frame","image":encode_image(&image,true)?}))
            }
            GuiEvent::StickerImageFailed { key } if key == "call_remote_video" => {
                emit(json!({"event":"call_frame"}))
            }
            GuiEvent::DocPreviewReady { msg_id, text }
                if self.preview_request.as_deref() == Some(&msg_id) =>
            {
                self.preview_request = None;
                emit(json!({"event":"preview","text":text}))
            }
            GuiEvent::DocPreviewFailed { msg_id, .. }
                if self.preview_request.as_deref() == Some(&msg_id) =>
            {
                self.preview_request = None;
                emit(json!({"event":"preview_failed"}))
            }
            GuiEvent::FileDownloaded(Ok((_, path))) if !self.uin.is_empty() => {
                if let Some(index) = self
                    .videos
                    .iter()
                    .position(|(dir, _, _)| Path::new(&path).starts_with(dir))
                {
                    let (_, thread_id, message_id) = self.videos.remove(index);
                    return emit(json!({"event":"video_ready","thread_id":thread_id,
                        "message_id":message_id,"path":path}));
                }
                emit(json!({"event":"downloaded","path":path}))
            }
            GuiEvent::FileDownloaded(Err(_)) if !self.uin.is_empty() => {
                // The worker does not say which download failed; a pending video is the
                // likeliest, and Swift clears its spinner on either event.
                if let Some((_, thread_id, message_id)) = self.videos.pop() {
                    return emit(json!({"event":"video_failed","thread_id":thread_id,
                        "message_id":message_id}));
                }
                emit(json!({"event":"download_failed"}))
            }
            GuiEvent::RefreshFinished { .. } if !self.uin.is_empty() => {
                self.preload_recent();
                emit(json!({"event":"refresh_finished"}))
            }
            GuiEvent::SessionUnreachable(_) if !self.uin.is_empty() => {
                emit(json!({"event":"offline"}))
            }
            _ => Ok(()),
        }
    }

    fn command(&mut self, command: Command) -> Result<()> {
        if matches!(command, Command::RequestQr) && self.uin.is_empty() {
            return queue(WorkerCmd::RequestQr);
        }
        // The lock screen and sign-in work before and after sign-in.
        match command {
            Command::LoginPassword { phone, password } if self.uin.is_empty() => {
                let phone = phone.trim().to_owned();
                if phone.is_empty() || password.is_empty() {
                    return emit(json!({"event":"login_failed"}));
                }
                return queue(WorkerCmd::LoginPassword { phone, pass: password });
            }
            Command::CancelAddAccount => {
                return match self.adding_from.take() {
                    Some(previous) => queue(WorkerCmd::SwitchAccount { target_uin: previous }),
                    None => Ok(()),
                };
            }
            Command::LockStatus => return emit_lock_status(),
            Command::LockVerify { passcode } => return emit(lock_result(verify_lock(&passcode)?)),
            _ => {}
        }
        if self.uin.is_empty() {
            return emit(json!({"event":"signed_out"}));
        }
        match command {
            Command::RequestQr => Ok(()),
            Command::Refresh => queue(WorkerCmd::RefreshThreads),
            Command::Logout => {
                if self.active_call {
                    queue(WorkerCmd::EndCall)?;
                }
                queue(WorkerCmd::Logout)
            }
            Command::Send { thread_id, text } => {
                let text = text.trim().to_owned();
                let thread = self
                    .threads
                    .iter()
                    .find(|t| t.id == thread_id && !t.presentation.hidden);
                if text.is_empty()
                    || text.len() > 64 * 1024
                    || thread.is_none_or(|t| t.presentation.posting_restricted == Some(true))
                {
                    return emit(json!({"event":"send_failed","thread_id":thread_id}));
                }
                queue(WorkerCmd::SendMessage {
                    to_id: thread_id,
                    text,
                    is_group: thread.is_some_and(|t| t.is_group),
                })
            }
            Command::Call { thread_id, video } => {
                let Some(t) = self
                    .threads
                    .iter()
                    .find(|t| t.id == thread_id && !t.presentation.hidden)
                else {
                    return emit(json!({"event":"call_failed"}));
                };
                if self.active_call || (video && !self.video_available) {
                    return emit(json!({"event":"call_failed"}));
                }
                crate::media::set_call_playback_muted(false);
                self.active_call = true;
                queue(WorkerCmd::StartCall {
                    partner_id: t.id.clone(),
                    partner_name: t.name.clone(),
                    partner_avatar: t.avatar.clone(),
                    is_video: video,
                    is_group: t.is_group,
                })
            }
            Command::Answer { accept } if self.active_call => queue(WorkerCmd::AnswerCall {
                accept,
                cam_start_off: true,
            }),
            Command::EndCall if self.active_call => queue(WorkerCmd::EndCall),
            Command::Media { microphone, camera } if self.active_call => {
                queue(WorkerCmd::SetCallMediaState {
                    is_on_mic: microphone,
                    is_on_cam: camera && self.video_available,
                })
            }
            Command::CallPlayback { enabled } if self.active_call => {
                crate::media::set_call_playback_muted(!enabled);
                Ok(())
            }
            Command::Download {
                thread_id,
                message_id,
            } => {
                let Some((url, file_name)) = self.find_attachment(&thread_id, &message_id) else {
                    return emit(json!({"event":"download_failed"}));
                };
                queue(WorkerCmd::DownloadFile {
                    url: url.to_owned(),
                    file_name,
                    download_dir: String::new(),
                })
            }
            Command::Preview {
                thread_id,
                message_id,
            } if self.preview_request.is_none() => {
                let Some((url, file_name)) = self.find_attachment(&thread_id, &message_id) else {
                    return emit(json!({"event":"preview_failed"}));
                };
                if !messages::previewable_ext(&file_name) {
                    return emit(json!({"event":"preview_failed"}));
                }
                let url = url.to_owned();
                self.preview_sequence += 1;
                let request = self.preview_sequence.to_string();
                queue(WorkerCmd::FetchDocPreview {
                    msg_id: request.clone(),
                    url,
                    file_name,
                })?;
                self.preview_request = Some(request);
                Ok(())
            }
            Command::FetchMedia {
                thread_id,
                message_id,
                variant,
            } => self.request_media(thread_id, message_id, variant),
            Command::SaveMedia {
                thread_id,
                message_id,
            } => {
                let Some(message) = self.find_message(&thread_id, &message_id) else {
                    return emit(json!({"event":"download_failed"}));
                };
                let (url, file_name) = match MediaKind::of(message) {
                    Some(MediaKind::Photo) => {
                        let Some(url) = media_url(message, Variant::Full) else {
                            return emit(json!({"event":"download_failed"}));
                        };
                        let name = crate::chat::resolve_attachment_file_name(None, "", &url);
                        (url, name)
                    }
                    Some(MediaKind::Video) => {
                        let Some((url, name)) = attachment(message) else {
                            return emit(json!({"event":"download_failed"}));
                        };
                        (url.to_owned(), name)
                    }
                    _ => return emit(json!({"event":"download_failed"})),
                };
                if !self.saves.contains(&url) {
                    self.saves.push(url.clone());
                    queue(WorkerCmd::SaveMedia { url, file_name })?;
                }
                Ok(())
            }
            Command::OpenVideo {
                thread_id,
                message_id,
            } => {
                let Some((url, file_name)) = self
                    .find_message(&thread_id, &message_id)
                    .filter(|message| {
                        matches!(MediaKind::of(message), Some(MediaKind::Video | MediaKind::Voice))
                    })
                    .and_then(attachment)
                    .map(|(url, name)| (url.to_owned(), name))
                else {
                    return emit(json!({"event":"video_failed","thread_id":thread_id,
                        "message_id":message_id}));
                };
                // One folder per video, so a second open plays the copy already there.
                let dir = crate::account_manager::ensure_media_cache_dir()
                    .join("swift_video")
                    .join(crate::crypto::md5_hex(&url));
                if let Some(existing) = std::fs::read_dir(&dir)
                    .ok()
                    .and_then(|mut entries| entries.find_map(|entry| entry.ok()))
                    .map(|entry| entry.path())
                    .filter(|path| path.is_file())
                {
                    return emit(json!({"event":"video_ready","thread_id":thread_id,
                        "message_id":message_id,"path":existing}));
                }
                if self.videos.iter().any(|(pending, _, _)| pending == &dir) {
                    return Ok(());
                }
                std::fs::create_dir_all(&dir)?;
                self.videos.push((dir.clone(), thread_id, message_id));
                queue(WorkerCmd::DownloadFile {
                    url,
                    file_name,
                    download_dir: dir.to_string_lossy().into_owned(),
                })
            }
            Command::Reply {
                thread_id,
                message_id,
                text,
            } => {
                let text = text.trim().to_owned();
                let (Some(quoted), Some(is_group)) = (
                    self.find_message(&thread_id, &message_id).cloned(),
                    self.group_flag(&thread_id),
                ) else {
                    return emit(json!({"event":"send_failed","thread_id":thread_id}));
                };
                if text.is_empty() || text.len() > 64 * 1024 {
                    return emit(json!({"event":"send_failed","thread_id":thread_id}));
                }
                queue(WorkerCmd::SendQuote {
                    to_id: thread_id,
                    text,
                    quoted,
                    is_group,
                })
            }
            Command::React {
                thread_id,
                message_id,
                reaction,
            } => {
                let (Some(msg), Some(is_group)) = (
                    self.find_message(&thread_id, &message_id).cloned(),
                    self.group_flag(&thread_id),
                ) else {
                    return Ok(());
                };
                queue(WorkerCmd::React {
                    to_id: thread_id,
                    is_group,
                    msg,
                    reaction: if reaction.is_empty() {
                        crate::chat::CLEAR_REACTION_CODE.to_owned()
                    } else {
                        reaction
                    },
                })
            }
            Command::Recall {
                thread_id,
                message_id,
            } => {
                let (Some(msg), Some(is_group)) = (
                    self.find_message(&thread_id, &message_id)
                        .filter(|m| m.is_outgoing)
                        .cloned(),
                    self.group_flag(&thread_id),
                ) else {
                    return emit(json!({"event":"action_failed"}));
                };
                queue(WorkerCmd::RecallMessage {
                    to_id: thread_id,
                    is_group,
                    msg,
                })
            }
            Command::DeleteMessage {
                thread_id,
                message_id,
            } => {
                let (Some(msg), Some(is_group)) = (
                    self.find_message(&thread_id, &message_id).cloned(),
                    self.group_flag(&thread_id),
                ) else {
                    return emit(json!({"event":"action_failed"}));
                };
                queue(WorkerCmd::DeleteForMe {
                    to_id: thread_id,
                    is_group,
                    msg,
                })
            }
            Command::Edit {
                thread_id,
                message_id,
                text,
            } => {
                let text = text.trim().to_owned();
                let (Some(old_msg), Some(is_group)) = (
                    self.find_message(&thread_id, &message_id)
                        .filter(|m| m.is_outgoing)
                        .cloned(),
                    self.group_flag(&thread_id),
                ) else {
                    return emit(json!({"event":"action_failed"}));
                };
                if text.is_empty() || text == old_msg.text {
                    return Ok(());
                }
                queue(WorkerCmd::EditMessageCommit {
                    to_id: thread_id,
                    is_group,
                    old_msg,
                    new_text: text,
                })
            }
            Command::Forward {
                thread_id,
                message_id,
                target_id,
            } => {
                let msg = self.find_message(&thread_id, &message_id).cloned();
                let target = self
                    .threads
                    .iter()
                    .find(|t| t.id == target_id && !t.presentation.hidden);
                let (Some(msg), Some(target)) = (msg, target) else {
                    return emit(json!({"event":"forward_failed"}));
                };
                queue(WorkerCmd::Forward {
                    target_id,
                    target_is_group: target.is_group,
                    msg,
                    target_name: target.name.clone(),
                })
            }
            Command::MarkRead { thread_id } => {
                let had = self.unread.remove(&thread_id).is_some()
                    | self.marked_unread.remove(&thread_id);
                let Some(t) = self.thread_mut(&thread_id) else {
                    return Ok(());
                };
                let is_group = t.is_group;
                let Some(last_seen) = super::advance_thread_read_point(t) else {
                    return Ok(());
                };
                let db = crate::store::db_path_for_account(&self.uin);
                let (tid, mid) = (thread_id.clone(), last_seen.clone());
                std::thread::spawn(move || {
                    if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                        let _ = store.set_thread_read(&tid, &mid);
                    }
                });
                if had {
                    queue(WorkerCmd::SendSeen {
                        thread_id: thread_id.clone(),
                        is_group,
                        last_msg_id: last_seen,
                    })?;
                    self.publish_changed(&[thread_id])?;
                }
                Ok(())
            }
            Command::Typing { thread_id } => match self.group_flag(&thread_id) {
                Some(is_group) => queue(WorkerCmd::SendTyping { thread_id, is_group }),
                None => Ok(()),
            },
            Command::PinThread { thread_id, pin } => {
                let Some(is_group) = self.group_flag(&thread_id) else {
                    return Ok(());
                };
                if let Some(t) = self.thread_mut(&thread_id) {
                    t.presentation.pinned = pin;
                }
                queue(WorkerCmd::PinThread {
                    thread_id: thread_id.clone(),
                    is_group,
                    pin,
                })?;
                self.publish_changed(&[thread_id])
            }
            Command::MuteThread { thread_id, mute } => {
                let Some(is_group) = self.group_flag(&thread_id) else {
                    return Ok(());
                };
                if let Some(t) = self.thread_mut(&thread_id) {
                    t.presentation.muted = mute;
                    t.unread.muted = mute;
                    t.unread.muted_until = None;
                }
                queue(WorkerCmd::MuteThread {
                    thread_id: thread_id.clone(),
                    is_group,
                    // Until turned back on.
                    duration_sec: -1,
                    mute,
                })?;
                self.publish_changed(&[thread_id])
            }
            Command::MarkUnread { thread_id, unread } => {
                let Some(is_group) = self.group_flag(&thread_id) else {
                    return Ok(());
                };
                if unread {
                    self.marked_unread.insert(thread_id.clone());
                } else {
                    self.marked_unread.remove(&thread_id);
                    self.unread.remove(&thread_id);
                }
                queue(WorkerCmd::MarkThreadUnread {
                    thread_id: thread_id.clone(),
                    is_group,
                    unread,
                })?;
                self.publish_changed(&[thread_id])
            }
            Command::HideThread { thread_id } => {
                let Some(is_group) = self.group_flag(&thread_id) else {
                    return Ok(());
                };
                if let Some(t) = self.thread_mut(&thread_id) {
                    t.presentation.hidden = true;
                }
                queue(WorkerCmd::HideThread {
                    thread_id: thread_id.clone(),
                    is_group,
                    hide: true,
                })?;
                self.publish_changed(&[thread_id])
            }
            Command::OpenThread { thread_id } => {
                self.request_history(&thread_id);
                Ok(())
            }
            Command::LoadOlder { thread_id } => {
                let Some(t) = self.threads.iter().find(|t| t.id == thread_id) else {
                    return Ok(());
                };
                let (is_group, have) = (t.is_group, t.messages.len());
                let limit = self.limits.get(&thread_id).copied().unwrap_or(VIEW_PAGE);
                self.limits.insert(thread_id.clone(), limit + PAGE_STEP);
                if have > limit {
                    // More history is already here; show it.
                    self.publish_changed(std::slice::from_ref(&thread_id))?;
                    return emit(json!({"event":"history_loaded","thread_id":thread_id,"code":PAGE_STEP}));
                }
                queue(WorkerCmd::LoadGroupHistory {
                    group_id: thread_id,
                    is_group,
                    have,
                })
            }
            Command::StickerStore => queue(WorkerCmd::FetchStickerStore),
            Command::StickerPack { cate_id, name } => {
                queue(WorkerCmd::FetchStickerPack { cate_id, name })
            }
            Command::SearchStickers { keyword } => {
                let keyword = keyword.trim().to_owned();
                if keyword.is_empty() {
                    return Ok(());
                }
                queue(WorkerCmd::SearchStickers { keyword })
            }
            Command::SendSticker {
                thread_id,
                sticker_id,
                cate_id,
                sticker_type,
            } => {
                let Some(is_group) = self.group_flag(&thread_id) else {
                    return emit(json!({"event":"send_failed","thread_id":thread_id}));
                };
                queue(WorkerCmd::SendSticker {
                    to_id: thread_id,
                    sticker_id,
                    cate_id,
                    sticker_type,
                    is_group,
                })
            }
            Command::SendVoice {
                thread_id,
                path,
                duration,
            } => {
                let path = PathBuf::from(path);
                let Some(is_group) = self.group_flag(&thread_id) else {
                    return emit(json!({"event":"send_failed","thread_id":thread_id}));
                };
                if !path.is_absolute() || !path.is_file() || duration == 0 {
                    return emit(json!({"event":"send_failed","thread_id":thread_id}));
                }
                queue(WorkerCmd::SendVoice {
                    to_id: thread_id,
                    is_group,
                    voice_path: path,
                    voice_dir: None,
                    mime: "audio/aac".into(),
                    duration_secs: duration,
                })
            }
            Command::Translate {
                thread_id,
                message_id,
            } => {
                let Some(text) = self
                    .find_message(&thread_id, &message_id)
                    .map(|m| m.text.clone())
                    .filter(|text| !text.trim().is_empty())
                else {
                    return Ok(());
                };
                self.translations += 1;
                queue(WorkerCmd::TranslateMessage {
                    thread_id,
                    msg_id: message_id,
                    text,
                    target_lang: "vi".into(),
                    source_lang: "auto".into(),
                    generation: self.translations,
                })
            }
            Command::LookupPhone { phone } => {
                let phone = phone.trim().to_owned();
                if phone.is_empty() || phone.len() > 32 {
                    return emit(json!({"event":"phone_failed"}));
                }
                queue(WorkerCmd::LookupPhone { phone })
            }
            Command::OpenUser { user_id } => {
                if !self.threads.iter().any(|t| t.id == user_id) {
                    let Some((user, vanish)) = self.looked_up.clone().filter(|(u, _)| u.user_id == user_id)
                    else {
                        return Ok(());
                    };
                    let name = if user.display_name.is_empty() { user.zalo_name.clone() } else { user.display_name.clone() };
                    self.threads.push(Thread {
                        id: user.user_id.clone(),
                        name,
                        preview: format!("SĐT: {}", user.phone),
                        time: crate::ui::clock(),
                        avatar: (!user.avatar.is_empty()).then(|| user.avatar.clone()),
                        vanish,
                        ..Default::default()
                    });
                    self.publish_known();
                }
                if let Some(t) = self.thread_mut(&user_id) {
                    t.presentation.hidden = false;
                }
                self.publish_changed(std::slice::from_ref(&user_id))?;
                emit(json!({"event":"opened","thread_id":user_id}))
            }
            Command::AddFriend { user_id } => {
                let user_name = self.user_name(&user_id);
                queue(WorkerCmd::AddFriend { user_id, user_name })
            }
            Command::AcceptFriend { user_id } => {
                let user_name = self.user_name(&user_id);
                queue(WorkerCmd::AcceptFriend { user_id, user_name })
            }
            Command::Members { thread_id } => match self.group_flag(&thread_id) {
                Some(true) => queue(WorkerCmd::FetchGroupMembers { group_id: thread_id }),
                _ => Ok(()),
            },
            Command::LeaveGroup { thread_id } => match self.group_flag(&thread_id) {
                Some(true) => queue(WorkerCmd::LeaveGroup {
                    group_id: thread_id,
                    silent: false,
                }),
                _ => emit(json!({"event":"action_failed"})),
            },
            Command::PinMessage {
                thread_id,
                message_id,
                pin,
            } => {
                let Some(is_group) = self.group_flag(&thread_id) else {
                    return emit(json!({"event":"action_failed"}));
                };
                let Some((msg, topic_id)) = self
                    .thread_mut(&thread_id)
                    .and_then(|t| super::thread_ops::pin_optimistically(t, &message_id, pin))
                else {
                    return emit(json!({"event":"action_failed"}));
                };
                queue(WorkerCmd::PinMessage {
                    thread_id: thread_id.clone(),
                    is_group,
                    msg,
                    pin,
                    topic_id,
                })?;
                self.publish_changed(&[thread_id])
            }
            Command::Poll {
                thread_id,
                message_id,
            } => match self.find_message(&thread_id, &message_id).and_then(crate::poll::poll_ref) {
                Some(poll) => queue(WorkerCmd::FetchPoll { poll_id: poll.poll_id }),
                None => Ok(()),
            },
            Command::Vote { poll_id, option_ids } => {
                if poll_id.is_empty() {
                    return Ok(());
                }
                queue(WorkerCmd::VotePoll { poll_id, option_ids })
            }
            Command::Profile { user_id } => {
                if user_id.is_empty() {
                    return Ok(());
                }
                queue(WorkerCmd::FetchSocialProfile { target_uid: user_id })
            }
            Command::SyncPhone => queue(WorkerCmd::SyncPhoneOnly {
                threads: self.threads.clone(),
            }),
            Command::SyncHistory => {
                // The same set egui syncs: groups and "Cloud của tôi".
                let threads: Vec<_> = self
                    .threads
                    .iter()
                    .filter(|t| t.is_group || t.name.contains("Cloud của tôi"))
                    .map(|t| (t.id.clone(), t.name.clone(), t.is_group))
                    .collect();
                if threads.is_empty() {
                    return emit(json!({"event":"sync_finished","state":"history",
                        "text":"Chưa có nhóm hoặc Cloud của tôi để đồng bộ."}));
                }
                queue(WorkerCmd::SyncHistory { threads })
            }
            Command::Accounts => {
                let accounts: Vec<_> = crate::account_manager::list_saved_accounts(&self.uin)
                    .into_iter()
                    .map(|a| json!({"user_id": a.uin, "name": a.display_name, "phone": a.phone,
                        "is_current": a.is_current}))
                    .collect();
                emit(json!({"event":"accounts","accounts":accounts}))
            }
            Command::SwitchAccount { user_id } => {
                if user_id == self.uin || !crate::account_manager::is_safe_uin(&user_id) {
                    return Ok(());
                }
                queue(WorkerCmd::SwitchAccount { target_uin: user_id })
            }
            Command::RemoveAccount { user_id } => {
                if user_id == self.uin || !crate::account_manager::is_safe_uin(&user_id) {
                    return emit(json!({"event":"action_failed"}));
                }
                if crate::account_manager::delete_saved_account(&user_id).is_err() {
                    return emit(json!({"event":"action_failed"}));
                }
                self.command(Command::Accounts)
            }
            Command::LockStatus => emit_lock_status(),
            Command::LockEnable { passcode, custom } => {
                let mode = if custom {
                    crate::app_lock::PasscodeMode::Custom
                } else {
                    crate::app_lock::PasscodeMode::Pin4
                };
                let previous = crate::app_lock::AppLockConfig::load_default().ok().flatten();
                match crate::app_lock::AppLockConfig::create_enabled(mode, &passcode) {
                    Ok(mut config) => {
                        // Keep the preferences of an earlier lock.
                        if let Some(previous) = previous {
                            config.lock_on_sleep = previous.lock_on_sleep;
                            config.idle_timeout_secs = previous.idle_timeout_secs;
                            config.hide_notifications_when_locked = previous.hide_notifications_when_locked;
                        }
                        config.save_default()?;
                        emit_lock_status()
                    }
                    Err(error) => emit(json!({"event":"action_failed","text":error.to_string()})),
                }
            }
            Command::LockVerify { passcode } => {
                let outcome = verify_lock(&passcode)?;
                emit(lock_result(outcome))
            }
            Command::LockDisable { passcode } => {
                let outcome = verify_lock(&passcode)?;
                if outcome == crate::app_lock::VerifyOutcome::Unlocked {
                    crate::app_lock::AppLockConfig::remove_default()?;
                    emit_lock_status()
                } else {
                    emit(lock_result(outcome))
                }
            }
            Command::LockPreferences {
                idle_secs,
                lock_on_sleep,
                hide_notifications,
            } => {
                let Some(mut config) = crate::app_lock::AppLockConfig::load_default().ok().flatten() else {
                    return Ok(());
                };
                config.idle_timeout_secs = idle_secs;
                config.lock_on_sleep = lock_on_sleep;
                config.hide_notifications_when_locked = hide_notifications;
                config.save_default()?;
                emit_lock_status()
            }
            Command::SetProxy { url } => queue(WorkerCmd::SetProxy {
                proxy_url: url.trim().to_owned(),
            }),
            Command::WipeData => {
                if self.active_call {
                    queue(WorkerCmd::EndCall)?;
                }
                queue(WorkerCmd::WipeLocalData)
            }
            Command::SetVanish { thread_id, duration } => {
                if self.group_flag(&thread_id).is_none() {
                    return Ok(());
                }
                queue(WorkerCmd::SetThreadVanish {
                    thread_id,
                    duration_sec: duration.max(0),
                })
            }
            Command::DeleteThread { thread_id } => {
                let Some(position) = self.threads.iter().position(|t| t.id == thread_id) else {
                    return Ok(());
                };
                let thread = self.threads.remove(position);
                let last_cli_msg_id = thread.messages.last().map(|m| m.id.clone()).unwrap_or_default();
                let db = crate::store::db_path_for_account(&self.uin);
                let tid = thread_id.clone();
                std::thread::spawn(move || {
                    if let Ok(mut store) = crate::store::MessageStore::open(&db) {
                        let _ = store.delete_thread(&tid);
                    }
                });
                self.publish_known();
                queue(WorkerCmd::DeleteThread {
                    thread_id: thread_id.clone(),
                    is_group: thread.is_group,
                    last_cli_msg_id,
                })?;
                queue(WorkerCmd::PersistThreads {
                    uin: self.uin.clone(),
                    threads: self.threads.clone(),
                })?;
                emit(json!({"event":"threads","chats":[],"removed":[thread_id]}))
            }
            Command::AddAccount => {
                if let Err(error) = crate::account_manager::save_current_account_snapshot(&self.uin) {
                    return emit(json!({"event":"action_failed","text":error.to_string()}));
                }
                self.adding_from = Some(std::mem::take(&mut self.uin));
                crate::account_manager::set_active_uin("");
                self.threads.clear();
                self.publish_known();
                emit(json!({"event":"signed_out","state":"adding"}))?;
                queue(WorkerCmd::RequestQr)
            }
            Command::CancelAddAccount => Ok(()),
            Command::LoginPassword { .. } => Ok(()),
            Command::RejectFriend { user_id } => {
                let user_name = self.user_name(&user_id);
                queue(WorkerCmd::RejectFriend { user_id, user_name })
            }
            Command::UndoFriend { user_id } => {
                let user_name = self.user_name(&user_id);
                queue(WorkerCmd::UndoFriend { user_id, user_name })
            }
            Command::SuggestStickers { keyword } => {
                let keyword = keyword.trim().to_owned();
                if keyword.is_empty() || keyword.chars().count() > 24 {
                    return Ok(());
                }
                queue(WorkerCmd::SuggestComposerStickers { keyword })
            }
            Command::ParseLink { url } => {
                if !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 2048 {
                    return Ok(());
                }
                queue(WorkerCmd::ParseLinkPreview { url })
            }
            Command::SaveMessage {
                thread_id,
                message_id,
                saved,
            } => {
                let Some(message) = self
                    .thread_mut(&thread_id)
                    .and_then(|t| t.messages.iter_mut().find(|m| m.id == message_id))
                else {
                    return emit(json!({"event":"action_failed"}));
                };
                message.is_starred = saved;
                let mut store = crate::store::MessageStore::open(&crate::store::db_path_for_account(&self.uin))?;
                if saved {
                    store.save_message_item(&message_id, &thread_id, chrono::Utc::now().timestamp())?;
                } else {
                    store.unsave_message_item(&message_id)?;
                }
                self.publish_changed(&[thread_id])
            }
            Command::ListSaved => {
                let store = crate::store::MessageStore::open(&crate::store::db_path_for_account(&self.uin))?;
                let items: Vec<_> = store
                    .list_saved_items()
                    .into_iter()
                    .map(|item| json!({
                        "thread_id": item.thread_id, "message_id": item.msg_id,
                        "text": item.text, "sender": item.sender_name,
                        "thread_name": item.thread_name, "ts": item.ts,
                    }))
                    .collect();
                emit(json!({"event":"saved","saved_items":items}))
            }
            Command::Remind {
                thread_id,
                message_id,
                at,
            } => {
                let preview = self
                    .find_message(&thread_id, &message_id)
                    .map(|m| m.text.chars().take(120).collect::<String>())
                    .unwrap_or_default();
                let mut store = crate::store::MessageStore::open(&crate::store::db_path_for_account(&self.uin))?;
                match store.add_reminder(&thread_id, &message_id, at, &preview, chrono::Utc::now().timestamp()) {
                    Ok(_) => self.command(Command::ListReminders),
                    Err(error) => emit(json!({"event":"action_failed","text":error.to_string()})),
                }
            }
            Command::ListReminders => {
                let store = crate::store::MessageStore::open(&crate::store::db_path_for_account(&self.uin))?;
                let items: Vec<_> = store.list_reminders().iter().map(|r| self.reminder_json(r)).collect();
                emit(json!({"event":"reminders","reminders":items}))
            }
            Command::GroupNote { thread_id } => {
                let store = crate::store::MessageStore::open(&crate::store::db_path_for_account(&self.uin))?;
                emit(json!({"event":"note","thread_id":thread_id,"text":store.get_group_note(&thread_id)}))
            }
            Command::SetGroupNote { thread_id, text } => {
                let mut store = crate::store::MessageStore::open(&crate::store::db_path_for_account(&self.uin))?;
                store.set_group_note(&thread_id, &text, chrono::Utc::now().timestamp())?;
                emit(json!({"event":"note_saved","thread_id":thread_id}))
            }
            Command::Stats { thread_id } => {
                let store = crate::store::MessageStore::open(&crate::store::db_path_for_account(&self.uin))?;
                let thread = self.threads.iter().find(|t| t.id == thread_id);
                let stats = crate::group_stats::compute_group_stats(Some(&store), thread);
                let summary = crate::group_stats::summarize_thread(thread, &store);
                emit(json!({"event":"stats","thread_id":thread_id,"stats":{
                    "total": stats.total, "last_7d": stats.last_7d, "daily": stats.daily,
                    "top": stats.top_senders.iter().map(|(name, count)| json!({"name": name, "count": count})).collect::<Vec<_>>(),
                    "photos": stats.photos, "files": stats.files, "links": stats.links, "voices": stats.voices,
                    "summary": summary,
                }}))
            }
            Command::Devices => {
                let (microphones, cameras) = crate::media::list_media_devices(true);
                emit(json!({"event":"devices","devices":{
                    "microphones": microphones, "cameras": cameras,
                    "microphone": crate::media::selected_mic_device(),
                    "camera": crate::media::selected_camera_device(),
                }}))
            }
            Command::SetDevices {
                mic_device,
                camera_device,
            } => {
                crate::media::set_selected_mic_device(&mic_device);
                crate::media::set_selected_camera_device(&camera_device);
                self.command(Command::Devices)
            }
            Command::InviteToCall { user_ids } => {
                if !self.active_call || user_ids.is_empty() {
                    return Ok(());
                }
                queue(WorkerCmd::InviteGroupCallMembers { user_ids })
            }
            Command::Timeline => {
                let friend_uids = self
                    .threads
                    .iter()
                    .filter(|t| !t.is_group && !t.presentation.hidden)
                    .map(|t| t.id.clone())
                    .take(60)
                    .collect();
                queue(WorkerCmd::FetchTimelineFeed {
                    friend_uids,
                    shared_media_by_uid: HashMap::new(),
                })
            }
            Command::SendFiles {
                thread_id,
                paths,
                caption,
            } => {
                let thread = self
                    .threads
                    .iter()
                    .find(|t| t.id == thread_id && !t.presentation.hidden);
                let paths: Vec<PathBuf> = paths
                    .into_iter()
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute() && path.is_file())
                    .collect();
                if paths.is_empty()
                    || paths.len() > MAX_SEND_FILES
                    || thread.is_none_or(|t| t.presentation.posting_restricted == Some(true))
                {
                    return emit(json!({"event":"send_failed","thread_id":thread_id}));
                }
                queue(WorkerCmd::SendAttachments {
                    to_id: thread_id,
                    is_group: thread.is_some_and(|t| t.is_group),
                    paths,
                    caption: caption.trim().to_owned(),
                    original_hd: false,
                })
            }
            _ => Ok(()),
        }
    }

    fn user_name(&self, user_id: &str) -> String {
        self.looked_up
            .as_ref()
            .filter(|(u, _)| u.user_id == user_id)
            .map(|(u, _)| if u.display_name.is_empty() { u.zalo_name.clone() } else { u.display_name.clone() })
            .or_else(|| self.threads.iter().find(|t| t.id == user_id).map(|t| t.name.clone()))
            .unwrap_or_default()
    }

    fn reminder_json(&self, reminder: &crate::store::ReminderItem) -> Value {
        json!({
            "id": reminder.id,
            "thread_id": reminder.thread_id,
            "message_id": reminder.msg_id,
            "at": reminder.due_at,
            "text": reminder.text_preview,
            "thread_name": self.threads.iter().find(|t| t.id == reminder.thread_id).map(|t| &t.name),
        })
    }

    /// Whether the visible conversation `thread_id` is a group; `None` when there is none.
    fn group_flag(&self, thread_id: &str) -> Option<bool> {
        self.threads
            .iter()
            .find(|t| t.id == thread_id && !t.presentation.hidden)
            .map(|t| t.is_group)
    }

    fn find_message(&self, thread_id: &str, message_id: &str) -> Option<&ChatMessage> {
        self.threads
            .iter()
            .find(|t| t.id == thread_id && !t.presentation.hidden)?
            .messages
            .iter()
            .find(|m| !m.id.is_empty() && m.id == message_id)
    }

    fn request_media(&mut self, thread_id: String, message_id: String, variant: Variant) -> Result<()> {
        let url = if thread_id == "sticker" {
            // `message_id` is "<cate id>:<sticker id>" for a picker sticker.
            message_id
                .split_once(':')
                .and_then(|(cid, sid)| Some((cid.parse::<u64>().ok()?, sid.parse::<u64>().ok()?)))
                .map(|(cid, sid)| messages::sticker_url(sid, cid))
        } else if thread_id == "pack" {
            message_id
                .parse::<u64>()
                .ok()
                .and_then(|id| self.pack_icons.get(&id).cloned())
                .filter(|url| crate::chat::is_safe_external_image_url(url))
        } else if thread_id == "user" {
            // `message_id` is a user id: a group member's or a 1-1 contact's avatar.
            self.threads
                .iter()
                .flat_map(|t| t.presentation.members.iter())
                .find(|m| m.id == message_id)
                .and_then(|m| m.avatar.clone())
                .or_else(|| {
                    self.threads
                        .iter()
                        .find(|t| t.id == message_id && !t.is_group)
                        .and_then(|t| t.avatar.clone())
                })
                .or_else(|| self.profile_images.get(&message_id).map(|(avatar, _)| avatar.clone()))
                .filter(|url| crate::chat::is_safe_external_image_url(url))
        } else if thread_id == "feed" {
            self.feed_images
                .get(&message_id)
                .cloned()
                .filter(|url| crate::chat::is_safe_external_image_url(url))
        } else if thread_id == "cover" {
            self.profile_images
                .get(&message_id)
                .map(|(_, cover)| cover.clone())
                .filter(|url| crate::chat::is_safe_external_image_url(url))
        } else if variant == Variant::Avatar {
            self.threads
                .iter()
                .find(|t| t.id == thread_id)
                .and_then(|t| t.avatar.as_deref())
                .and_then(|avatar| conversation_avatar_url(avatar, &message_id))
        } else {
            self.find_message(&thread_id, &message_id)
                .and_then(|message| media_url(message, variant))
        };
        let waiter = MediaWaiter {
            thread_id,
            message_id,
            variant,
        };
        let Some(url) = url else {
            return emit_media(&waiter, None);
        };
        let key = media_key(variant, &url);
        let cached = media_cache_path(&key);
        if cached.is_file() {
            return emit_media(&waiter, Some(&cached));
        }
        if let Some(waiting) = self.media.get_mut(&key) {
            waiting.push(waiter);
            return Ok(());
        }
        self.media.insert(key.clone(), vec![waiter]);
        queue(WorkerCmd::FetchStickerImage { key, url })
    }

    fn media_finished(&mut self, key: &str, ok: bool) -> Result<()> {
        let path = media_cache_path(key);
        let path = (ok && path.is_file()).then_some(path);
        for waiter in self.media.remove(key).unwrap_or_default() {
            emit_media(&waiter, path.as_deref())?;
        }
        Ok(())
    }

    fn find_attachment(&self, thread_id: &str, message_id: &str) -> Option<(&str, String)> {
        let t = self
            .threads
            .iter()
            .find(|t| t.id == thread_id && !t.presentation.hidden)?;
        attachment(t.messages.iter().find(|m| m.id == message_id)?)
    }
}

/// Serve one SwiftUI application over stdin/stdout in its isolated data directory.
///
/// # Errors
/// Returns an error when the instance lock, session worker, or the IPC pipe fails.
pub fn run() -> Result<()> {
    use crate::single_instance::Acquired;
    let Acquired::Primary(_profile) = crate::single_instance::acquire(&std::env::current_dir()?)?
    else {
        emit(json!({"event":"profile_busy"}))?;
        return Ok(());
    };
    let mut bridge = Bridge {
        video_available: crate::media::is_ffmpeg_available(),
        ..Default::default()
    };
    let mut session = Session::new(false, false, false)?;
    if session.load_from_file("session.json").is_err() || session.is_expired_marked() {
        session = Session::new(false, false, false)?;
    }
    let (incoming, rx) = mpsc::sync_channel(64);
    let input = incoming.clone();
    std::thread::spawn(move || {
        let mut reader = io::stdin().lock();
        loop {
            let mut line = Vec::new();
            match (&mut reader)
                .take(MAX_COMMAND + 1)
                .read_until(b'\n', &mut line)
            {
                Ok(0) | Err(_) => break,
                Ok(size) if size as u64 <= MAX_COMMAND => {
                    let event = serde_json::from_slice(&line)
                        .map(Input::Command)
                        .unwrap_or(Input::Invalid);
                    if input.send(event).is_err() {
                        return;
                    }
                }
                Ok(_) => break,
            }
        }
        let _ = input.send(Input::Closed);
    });
    let (tx, worker_events) = mpsc::channel();
    std::thread::spawn(move || {
        for event in worker_events {
            if incoming.send(Input::Worker(Box::new(event))).is_err() {
                break;
            }
        }
    });
    let cached_login = session.login.clone();
    let ctx = egui::Context::default();
    super::spawn_session_worker(session, GuiTx::new(tx, ctx.clone()), ctx);
    if let Some(login) = cached_login.filter(|login| !login.uin.is_empty()) {
        crate::account_manager::set_active_uin(&login.uin);
        bridge.uin = login.uin;
        emit(
            json!({"event":"signed_in","name":login.display_name,"video_available":bridge.video_available}),
        )?;
        let db = crate::store::db_path_for_account(&bridge.uin);
        let mut threads = crate::chat::load_threads_cache_for(&bridge.uin);
        crate::store::load_history_into_threads(&db, &mut threads, PAGE);
        bridge.merge(threads)?;
        queue(WorkerCmd::RefreshThreads)?;
    } else {
        queue(WorkerCmd::RequestQr)?;
    }
    for event in rx {
        match event {
            Input::Command(command) => bridge.command(command)?,
            Input::Worker(event) => bridge.worker(*event)?,
            Input::Invalid => emit(json!({"event":"invalid_command"}))?,
            Input::Closed => {
                if bridge.active_call && queue(WorkerCmd::EndCall).is_ok() {
                    std::thread::sleep(Duration::from_millis(350));
                }
                return Ok(());
            }
        }
    }
    bail!("Worker event stream stopped")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_route_conversations_by_id_and_reject_unknown_actions() {
        let encoded = r#"{"action":"call","thread_id":"chat-42","video":false}"#;
        assert!(matches!(
            serde_json::from_str::<Command>(encoded).unwrap(),
            Command::Call { thread_id, video: false } if thread_id == "chat-42"
        ));
        assert!(
            serde_json::from_str::<Command>(r#"{"action":"run_script","source":"invalid"}"#).is_err()
        );
        assert!(matches!(
            serde_json::from_str::<Command>(r#"{"action":"call_playback","enabled":false}"#).unwrap(),
            Command::CallPlayback { enabled: false }
        ));
    }

    #[test]
    fn snapshot_exposes_only_recent_messages_and_resolves_file_actions_by_id() {
        let mut thread = Thread {
            id: "chat-42".into(),
            messages: (0..PAGE + 1)
                .map(|i| ChatMessage {
                    id: format!("msg-{i}"),
                    text: "Tin nhắn".into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let document = &mut thread.messages[PAGE];
        document.kind = crate::message_model::MessageKind::File;
        document.link_title = Some("sample.txt".into());
        document.link_url = Some("https://example.com/attachment?opaque=secret".into());
        let snapshot = chat_dto(&thread);
        let messages = snapshot["messages"].as_array().unwrap();
        assert_eq!(messages.len(), PAGE);
        assert_eq!(messages[0]["id"], "msg-1");
        assert_eq!(messages[PAGE - 1]["link_title"], "sample.txt");
        assert_eq!(messages[PAGE - 1]["can_preview"], true);
        assert!(!snapshot.to_string().contains("opaque"));
    }

    #[test]
    fn chat_avatar_dto_matches_a_single_photo_to_its_opaque_key() {
        let url = "https://example.com/portrait.jpg?ticket=private";
        let thread = Thread { id: "t".into(), avatar: Some(url.into()), ..Default::default() };
        let snapshot = chat_dto(&thread);
        let key = snapshot["avatar_key"].as_str().unwrap();
        assert_eq!(snapshot["has_avatar"], true);
        assert!(snapshot["avatar_tiles"].is_null());
        assert_eq!(conversation_avatar_url(url, key).as_deref(), Some(url));
        assert_eq!(conversation_avatar_url(url, "previous-key"), None);
        assert!(!snapshot.to_string().contains("ticket"));
    }

    #[test]
    fn group_avatar_exposes_only_fetchable_tile_keys() {
        let photo = "https://example.com/member.jpg";
        let composite = format!("multi:7;An|{photo};Bình|;Chi|https://example.com/default?size=160;Dung|http://127.0.0.1/photo");
        let thread = Thread { id: "g".into(), is_group: true, avatar: Some(composite.clone()), ..Default::default() };
        let snapshot = chat_dto(&thread);
        let tiles = snapshot["avatar_tiles"].as_array().unwrap();
        assert_eq!(snapshot["has_avatar"], false);
        assert_eq!(tiles.len(), 4);
        assert_eq!(tiles[0]["name"], "An");
        let key = tiles[0]["key"].as_str().unwrap();
        assert_eq!(conversation_avatar_url(&composite, key).as_deref(), Some(photo));
        assert!(tiles[1..].iter().all(|tile| tile["key"].is_null()));
        assert!(!snapshot.to_string().contains("https://"));
    }

    #[test]
    fn media_commands_parse_by_message_id() {
        let fetch = r#"{"action":"fetch_media","thread_id":"t","message_id":"m","variant":"full"}"#;
        assert!(matches!(
            serde_json::from_str::<Command>(fetch).unwrap(),
            Command::FetchMedia { variant: Variant::Full, .. }
        ));
        let avatar = r#"{"action":"fetch_media","thread_id":"t","variant":"avatar"}"#;
        assert!(matches!(
            serde_json::from_str::<Command>(avatar).unwrap(),
            Command::FetchMedia { variant: Variant::Avatar, message_id, .. } if message_id.is_empty()
        ));
        let send = r#"{"action":"send_files","thread_id":"t","paths":["/tmp/a.png"]}"#;
        assert!(matches!(
            serde_json::from_str::<Command>(send).unwrap(),
            Command::SendFiles { paths, caption, .. } if paths.len() == 1 && caption.is_empty()
        ));
    }

    #[test]
    fn media_is_described_without_its_urls() {
        let photo = ChatMessage {
            id: "photo-1".into(),
            text: "[Hình ảnh]".into(),
            link_src: Some("Hình ảnh Zalo".into()),
            link_thumb: Some("https://photo-stal.zdn.vn/opaque-thumb.jpg".into()),
            link_url: Some("https://photo-stal.zdn.vn/opaque-full.jpg".into()),
            media_group: Some(crate::chat::MediaGroupLayout::new("album-1", 0, 2)),
            ..Default::default()
        };
        let sticker = ChatMessage {
            id: "sticker-1".into(),
            sticker_id: Some(7),
            sticker_cate_id: Some(0),
            ..Default::default()
        };
        let text = ChatMessage {
            id: "text-1".into(),
            text: "Xin chào".into(),
            ..Default::default()
        };
        assert_eq!(MediaKind::of(&photo), Some(MediaKind::Photo));
        assert_eq!(MediaKind::of(&sticker), Some(MediaKind::Sticker));
        assert_eq!(MediaKind::of(&text), None);
        assert_eq!(
            media_url(&photo, Variant::Full).as_deref(),
            Some("https://photo-stal.zdn.vn/opaque-full.jpg")
        );
        assert!(media_url(&sticker, Variant::Thumb).is_some());

        let thread = Thread {
            id: "chat-42".into(),
            messages: vec![photo, sticker, text],
            ..Default::default()
        };
        let snapshot = chat_dto(&thread);
        let rows = snapshot["messages"].as_array().unwrap();
        assert_eq!(rows[0]["media"]["kind"], "photo");
        assert_eq!(rows[0]["media"]["album"], "album-1");
        assert_eq!(rows[1]["media"]["kind"], "sticker");
        assert!(rows[2]["media"].is_null());
        assert!(!snapshot.to_string().contains("opaque"));
    }

    #[test]
    fn voice_notes_and_links_get_their_own_media_kinds() {
        let voice = ChatMessage {
            id: "voice-1".into(),
            kind: crate::message_model::MessageKind::Voice,
            text: "[Tin nhắn thoại]".into(),
            link_url: Some("https://voice-stal.zdn.vn/a.aac".into()),
            ..Default::default()
        };
        let link = ChatMessage {
            id: "link-1".into(),
            text: "https://example.com/bai-viet".into(),
            link_url: Some("https://example.com/bai-viet".into()),
            link_title: Some("Bài viết".into()),
            ..Default::default()
        };
        let untitled = ChatMessage {
            link_title: None,
            ..link.clone()
        };
        assert_eq!(MediaKind::of(&voice), Some(MediaKind::Voice));
        assert_eq!(MediaKind::of(&link), Some(MediaKind::Link));
        assert_eq!(MediaKind::of(&untitled), None);
        assert_eq!(media_dto(&link).unwrap()["link"]["domain"], "example.com");
    }

    #[test]
    fn settings_commands_parse_with_their_defaults() {
        assert!(matches!(
            serde_json::from_str::<Command>(r#"{"action":"lock_enable","passcode":"1234"}"#).unwrap(),
            Command::LockEnable { custom: false, .. }
        ));
        assert!(matches!(
            serde_json::from_str::<Command>(r#"{"action":"set_proxy"}"#).unwrap(),
            Command::SetProxy { url } if url.is_empty()
        ));
        assert!(matches!(
            serde_json::from_str::<Command>(r#"{"action":"set_vanish","thread_id":"t","duration":3600}"#).unwrap(),
            Command::SetVanish { duration: 3600, .. }
        ));
        assert!(matches!(
            serde_json::from_str::<Command>(r#"{"action":"wipe_data"}"#).unwrap(),
            Command::WipeData
        ));
    }

    #[test]
    fn opening_a_thread_requests_its_history_once() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        // The worker channel is process-wide; another test may have installed it first.
        let ours = WORKER_TX.set(tx).is_ok();
        let mut bridge = Bridge {
            threads: vec![Thread {
                id: "t".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert!(bridge.request_history("t"));
        assert!(!bridge.request_history("t"), "a second open must not refetch");
        assert!(!bridge.request_history("missing"));
        if ours {
            assert!(matches!(rx.try_recv(), Ok(WorkerCmd::LoadGroupHistory { have: 0, .. })));
        }
    }

    #[test]
    fn tool_commands_parse() {
        let cases = [
            r#"{"action":"remind","thread_id":"t","message_id":"m","at":1900000000}"#,
            r#"{"action":"save_message","thread_id":"t","message_id":"m","saved":true}"#,
            r#"{"action":"set_devices","mic_device":"MacBook Pro Microphone"}"#,
            r#"{"action":"invite_to_call","user_ids":["1","2"]}"#,
            r#"{"action":"login_password","phone":"0900000000","password":"x"}"#,
            r#"{"action":"add_account"}"#,
        ];
        for case in cases {
            assert!(serde_json::from_str::<Command>(case).is_ok(), "{case}");
        }
    }

    #[test]
    fn call_records_describe_direction_kind_and_outcome() {
        let call = |text: &str, outgoing: bool| ChatMessage {
            id: "call_1".into(),
            text: text.into(),
            is_outgoing: outgoing,
            ..Default::default()
        };
        let missed = call_dto(&call("Bạn bị nhỡ", false)).unwrap();
        assert_eq!((missed["missed"].as_bool(), missed["incoming"].as_bool()), (Some(true), Some(true)));
        let video = call_dto(&call("Cuộc gọi video đi (125s)", true)).unwrap();
        assert_eq!(video["video"], true);
        assert_eq!(video["incoming"], false);
        assert_eq!(video["detail"], "2 phút 5 giây");
        assert_eq!(MediaKind::of(&call("Cuộc gọi thoại đến (30s)", false)), Some(MediaKind::Call));
        assert!(call_dto(&ChatMessage { id: "m".into(), text: "Xin chào".into(), ..Default::default() }).is_none());
    }

    #[test]
    fn recalled_media_shows_as_text() {
        let message = ChatMessage {
            id: "photo-1".into(),
            kind: crate::message_model::MessageKind::Recall,
            link_src: Some("Hình ảnh Zalo".into()),
            link_thumb: Some("https://photo-stal.zdn.vn/a.jpg".into()),
            ..Default::default()
        };
        assert_eq!(MediaKind::of(&message), None);
    }

    #[test]
    fn rejects_local_and_expired_file_targets() {
        let mut message = ChatMessage {
            id: "file-1".into(),
            kind: crate::message_model::MessageKind::File,
            link_title: Some("sample.txt".into()),
            link_url: Some("http://127.0.0.1/file.txt".into()),
            ..Default::default()
        };
        assert!(attachment(&message).is_none());
        message.link_url = Some("https://example.com/file.txt".into());
        assert!(attachment(&message).is_some());
        crate::chat::apply_vanish_expiry(&mut message);
        assert!(attachment(&message).is_none());
    }
}

# SwiftUI ↔ egui feature parity

The SwiftUI app talks to the same Rust worker as egui through `src/gui/swift_bridge.rs`.
Logic both frontends need lives in Rust (`src/gui/thread_ops.rs`, `chat.rs`, `reactions.rs`),
so a feature is ported by exposing it in the bridge, not by re-implementing it in Swift.

## Done

- **Sign-in and basics:** QR login, saved session, conversation list, search by name, text send, refresh, logout.
- **Calls:** voice and video, incoming and outgoing, mic and camera toggles.
- **Files:** preview (text) and download.
- **Media:** photos, albums, stickers, videos (Quick Look playback), avatars.
- **Photo viewer:** gallery, zoom and pan, keyboard navigation, copy, save.
- **Sending:** photos and files via the picker, drag and drop, or paste.
- **Messages:** reply with a quoted block, reactions (quick set; click your own to take it back), edit, recall, delete for me, copy, forward.
- **Read state:** unread dot and count, read receipts on open, delivery state on the newest outgoing message, typing indicator (both ways).
- **Conversations:** pin, mute, mark read or unread, hide (sidebar and header menus), older history, group sender names.
- **Settings:** appearance (theme).

## Batch 2: composing and discovery (done)

- **Stickers:** picker with recent stickers, the store's packs and search; sending (`FetchStickerStore`, `FetchStickerPack`, `SearchStickers`, `SendSticker`). The emoji palette opens from the picker.
- **Voice:** playback (downloaded once, then played inline), and recording as 16 kHz AAC (`SendVoice`).
- **Links:** link cards with title, description, site and image, opening in the browser.
- **New chats:** by phone number, with friend requests (`LookupPhone`, `AddFriend`, `AcceptFriend`).
- **macOS notifications:** for new messages (posted by the Swift app itself) and an unread dock badge.
- **Translation:** into Vietnamese (`TranslateMessage`).
- **Not yet:** composer sticker suggestions while typing (`SuggestComposerStickers`), declining or cancelling friend requests (`RejectFriend`, `UndoFriend`), and link previews while composing (`ParseLinkPreview`).

## Batch 3: groups, profiles and sync (done)

- **Info panel:** the "Thông tin hội thoại" item in the conversation menus opens a panel with the avatar, pinned messages, recent photos, members (with roles), pin and mute, hide, and leave group (`FetchGroupMembers`, `LeaveGroup`).
- **Pinned messages:** pin and unpin from the message menu, a banner under the header that jumps to the pinned message (`PinMessage`). Egui's server read-back of pins is disabled there too, so pins come from local state.
- **Polls:** results, single and multiple choice voting (`FetchPoll`, `VotePoll`).
- **Profiles:** cover, avatar, status, birthday, friend state, from member rows and 1-1 info (`FetchSocialProfile`).
- **Sync with other devices:**
  - Phone message sync and group/Cloud history sync in Settings → Tài khoản, with progress in the sidebar (`SyncPhoneMessages`, `SyncHistory`).
  - Messages sent from other devices arrive live.
  - A conversation you answered from another device stops counting as unread.
- **Not yet:**
  - **Group calls:** invite members (`InviteGroupCallMembers`).
  - **Social:** timeline and photo albums (`FetchTimelineFeed`, `FetchMySocialAvatars`).
  - **Local group tools:** notes, stats and summaries.

## Batch 4: settings and account (done)

- **Settings window:** pages for Giao diện, Tài khoản, Thông báo, Quyền riêng tư, and Kết nối và dữ liệu.
- **Accounts:** saved accounts with switching and removal (`SwitchAccount`; `account_manager`).
- **App lock:** shares egui's `app_lock.json`, PBKDF2 and lockout rules.
  - PIN or custom passcode.
  - Lock on launch, after idle time, and on sleep.
  - "Khoá ngay", and masked notifications while locked.
- **Notifications:** on/off, message preview, sound.
- **Connection and data:** proxy, applied again on launch (`SetProxy`); wipe local data and sign out (`WipeLocalData`).
- **Conversations:** disappearing messages for 1 h, 1 day, 7 days or 14 days (`SetThreadVanish`); delete conversation (`DeleteThread`).
- **Composer:** drafts that survive a restart.

## Leftovers (done)

- **Accounts and sign-in:** add an account without signing out, with "Huỷ thêm tài khoản" to go back; password login (`LoginPassword`).
- **Friend requests:** decline or cancel them (`RejectFriend`, `UndoFriend`).
- **Composer:** sticker suggestions while typing a word (`SuggestComposerStickers`) and a preview of a typed link (`ParseLinkPreview`).
- **Tools window** (tray button in the sidebar):
  - Saved messages (`save_message_item`).
  - Reminders (`add_reminder`): "Nhắc tôi" on any message, with notifications when they're due (`ReminderDue`).
  - Friends' timeline (`FetchTimelineFeed`).
- **Info panel:** a private group note (`get_group_note` / `set_group_note`) and statistics with a summary (`group_stats`).
- **Calls:** microphone and camera selection (`media::set_selected_*_device`); inviting members into a group call (`InviteGroupCallMembers`).
- **Desktop:** menu bar item with unread conversations, Mở Zalo, Khoá ngay, Thoát; motion toggle and speed.

## Still egui-only

- **Removed from this app on purpose:** screenshots and scheduled messages (`TriggerScreenshot`, `scheduler`).

- **Thread scripts** (`thread_script`): per-conversation automations with their own editor and run log.


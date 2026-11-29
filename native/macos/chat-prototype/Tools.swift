import AppKit
import SwiftUI

// The rest of the egui port: saved messages, reminders, the friends' timeline, group notes and statistics, call devices and invites, password login, adding
// accounts, sticker suggestions and link previews while typing.

nonisolated struct SavedEntry: Decodable, Sendable, Identifiable, Equatable {
    let threadId: String
    let messageId: String
    let text: String
    let sender: String?
    let threadName: String?
    let ts: Int64
    var id: String { messageId }
}

nonisolated struct ReminderEntry: Decodable, Sendable, Identifiable, Equatable {
    let id: Int64
    let threadId: String
    let messageId: String
    let at: Int64
    let text: String
    let threadName: String?
}

nonisolated struct TimelinePost: Decodable, Sendable, Identifiable, Equatable {
    let id: String
    let author: String
    let authorId: String
    let date: String
    let content: String
    let photos: Int
    let likes: Int
    let comments: Int
}

nonisolated struct ChatStats: Decodable, Sendable, Equatable {
    struct Sender: Decodable, Sendable, Equatable { let name: String; let count: Int }
    let total: Int
    let last7d: Int
    let daily: [Int]
    let top: [Sender]
    let photos: Int
    let files: Int
    let links: Int
    let voices: Int
    let summary: String
}

nonisolated struct Devices: Decodable, Sendable, Equatable {
    let microphones: [String]
    let cameras: [String]
    let microphone: String
    let camera: String
}

enum ToolsTab: String, CaseIterable, Identifiable {
    case saved = "Tin đã lưu", reminders = "Lời nhắc", timeline = "Nhật ký"
    var id: String { rawValue }
}

/// egui's "remind me" choices, as seconds from now (0 = tomorrow at 9:00).
let reminderChoices: [(title: String, seconds: Int)] = [
    ("Sau 30 phút", 1800), ("Sau 1 giờ", 3600), ("Sau 3 giờ", 10_800), ("Sáng mai 9:00", 0),
]

extension ChatModel {
    private func live() -> Bool {
        if demo { error = "Bản thử nghiệm chưa hỗ trợ thao tác này." }
        return !demo
    }

    private func send(_ action: String, _ configure: (inout LiveCommand) -> Void = { _ in }) {
        var command = LiveCommand(action: action)
        configure(&command)
        sendCommand(command)
    }

    // MARK: Accounts and sign-in

    func addAccount() {
        guard live() else { return }
        settingsRequestedClose = true
        send("add_account")
    }

    func cancelAddAccount() {
        addingAccount = false
        send("cancel_add_account")
    }

    func loginWithPassword(phone: String, password: String) {
        loginStatus = "Đang đăng nhập…"
        send("login_password") { $0.phone = phone; $0.password = password }
    }

    func rejectFriend(_ user: FoundUser) {
        send("reject_friend") { $0.userId = user.userId }
        finder.user?.friendship = "stranger"
    }

    func undoFriend(_ user: FoundUser) {
        send("undo_friend") { $0.userId = user.userId }
        finder.user?.friendship = "stranger"
    }

    // MARK: Composer helpers

    /// Asks for stickers matching a short single word, and a preview of a typed link.
    func draftChanged(_ text: String) {
        guard !demo else { return }
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if !trimmed.isEmpty, !trimmed.contains(" "), trimmed.count <= 12, !trimmed.contains("://") {
            send("suggest_stickers") { $0.keyword = trimmed }
        } else {
            stickerSuggestions = []
        }
        let url = trimmed.split(whereSeparator: \.isWhitespace)
            .first { $0.hasPrefix("https://") || $0.hasPrefix("http://") }.map(String.init)
        if url != composingLink?.url && url != requestedLink {
            requestedLink = url
            composingLink = nil
            if let url { send("parse_link") { $0.url = url } }
        }
    }

    // MARK: Saved and reminders

    func setSaved(thread: String, message: Message, saved: Bool) {
        guard live() else { return }
        send("save_message") { $0.threadId = thread; $0.messageId = message.id; $0.saved = saved }
        toast = saved ? "Đã lưu tin nhắn." : "Đã bỏ lưu tin nhắn."
    }

    func loadTools(_ tab: ToolsTab) {
        guard !demo else { return }
        switch tab {
        case .saved: send("list_saved")
        case .reminders: send("list_reminders")
        case .timeline: send("timeline")
        }
    }

    func remind(thread: String, message: Message, seconds: Int) {
        guard live() else { return }
        let at: Date
        if seconds == 0 {
            let tomorrow = Calendar.current.date(byAdding: .day, value: 1, to: .now) ?? .now
            at = Calendar.current.date(bySettingHour: 9, minute: 0, second: 0, of: tomorrow) ?? tomorrow
        } else {
            at = Date().addingTimeInterval(Double(seconds))
        }
        send("remind") { $0.threadId = thread; $0.messageId = message.id; $0.at = Int64(at.timeIntervalSince1970) }
        toast = "Sẽ nhắc bạn lúc \(at.formatted(date: .omitted, time: .shortened))."
    }

    func open(thread: String, message: String) {
        toolsOpen = false
        selectedID = thread
        Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(300))
            jumpTarget = message
        }
    }

    // MARK: Groups and calls

    func loadNote(_ chat: Chat) {
        guard !demo else { return }
        send("group_note") { $0.threadId = chat.id }
    }

    func saveNote(_ chat: Chat, text: String) {
        guard live() else { return }
        send("set_group_note") { $0.threadId = chat.id; $0.text = text }
    }

    func loadStats(_ chat: Chat) {
        guard !demo else { return }
        send("stats") { $0.threadId = chat.id }
    }

    func loadDevices() {
        guard !demo else { return }
        send("devices")
    }

    func setDevices(microphone: String, camera: String) {
        guard live() else { return }
        send("set_devices") { $0.micDevice = microphone; $0.cameraDevice = camera }
    }

    func invite(_ members: Set<String>) {
        guard live(), !members.isEmpty else { return }
        send("invite_to_call") { $0.userIds = Array(members) }
        toast = "Đã mời \(members.count) thành viên."
    }
}

// MARK: - Tools sheet

struct ToolsSheet: View {
    let model: ChatModel
    @State private var tab: ToolsTab = .saved
    @Environment(\.tokens) private var tokens
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Picker("", selection: $tab) {
                    ForEach(ToolsTab.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented).labelsHidden()
                IconButton(icon: .crossSmall, title: "Đóng", glyph: 24) { dismiss() }
                    .keyboardShortcut(.cancelAction)
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 8) {
                    switch tab {
                    case .saved: saved
                    case .reminders: reminders
                    case .timeline: timeline
                    }
                }
            }
        }
        .padding(20)
        .frame(width: 520, height: 560)
        .background(tokens.elevated)
        .onAppear { model.loadTools(tab) }
        .onChange(of: tab) { model.loadTools(tab) }
    }

    @ViewBuilder private var saved: some View {
        if model.savedItems.isEmpty { empty("Chưa có tin nhắn nào được lưu. Nhấp phải vào tin nhắn để lưu.") }
        ForEach(model.savedItems) { item in
            row(title: item.threadName ?? "", detail: item.text, trailing: Date(timeIntervalSince1970: Double(item.ts) / (item.ts > 100_000_000_000 ? 1000 : 1))
                .formatted(date: .abbreviated, time: .shortened)) {
                model.open(thread: item.threadId, message: item.messageId)
            }
        }
    }

    @ViewBuilder private var reminders: some View {
        if model.reminders.isEmpty { empty("Không có lời nhắc. Nhấp phải vào tin nhắn và chọn \"Nhắc tôi\".") }
        ForEach(model.reminders) { entry in
            row(title: entry.threadName ?? "", detail: entry.text,
                trailing: Date(timeIntervalSince1970: Double(entry.at)).formatted(date: .abbreviated, time: .shortened)) {
                model.open(thread: entry.threadId, message: entry.messageId)
            }
        }
    }

    @ViewBuilder private var timeline: some View {
        if model.timeline.isEmpty { empty("Đang tải nhật ký của bạn bè…") }
        ForEach(model.timeline) { post in
            VStack(alignment: .leading, spacing: 8) {
                HStack(spacing: 10) {
                    UserAvatar(id: post.authorId, name: post.author, hasAvatar: true, model: model, size: 32)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(post.author).textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.text)
                        Text(post.date).textStyle(.caption).foregroundStyle(tokens.muted)
                    }
                }
                if !post.content.isEmpty {
                    Text(post.content).textStyle(.message).foregroundStyle(tokens.text).textSelection(.enabled)
                }
                if post.photos > 0 {
                    LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 4), count: min(post.photos, 3)), spacing: 4) {
                        ForEach(0..<min(post.photos, 6), id: \.self) { index in
                            MediaImage(key: MediaKey(thread: "feed", message: "\(post.id):\(index)", variant: .thumb),
                                       model: model, maxPixel: 480) { Rectangle().fill(tokens.border) }
                                .aspectRatio(contentMode: .fill)
                                .frame(minWidth: 0, maxWidth: .infinity).aspectRatio(1, contentMode: .fit)
                                .clipShape(RoundedRectangle(cornerRadius: 8))
                        }
                    }
                }
                Text("\(post.likes) lượt thích · \(post.comments) bình luận").textStyle(.caption).foregroundStyle(tokens.muted)
            }
            .padding(12).background(tokens.bubbleIn, in: RoundedRectangle(cornerRadius: 14))
        }
    }

    private func row(title: String, detail: String, trailing: String, open: @escaping () -> Void) -> some View {
        Button(action: open) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.text)
                    Text(detail).textStyle(.message).foregroundStyle(tokens.secondary).lineLimit(3)
                }
                Spacer()
                Text(trailing).textStyle(.caption).foregroundStyle(tokens.muted)
            }
            .padding(10).background(tokens.bubbleIn, in: RoundedRectangle(cornerRadius: 12))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain).interactivePointer()
    }

    private func empty(_ text: String) -> some View {
        Text(text).textStyle(.list).foregroundStyle(tokens.muted).padding(.top, 24).frame(maxWidth: .infinity)
    }
}

// MARK: - Group note and stats

struct NoteAndStats: View {
    let chat: Chat
    let model: ChatModel
    @State private var note = ""
    @State private var loadedNote = false
    @Environment(\.tokens) private var tokens

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Rectangle().fill(tokens.border).frame(height: 1).padding(.bottom, 8)
            Text("Ghi chú riêng").textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.settingsText)
            TextEditor(text: $note)
                .font(TextStyle.message.font)
                .scrollContentBackground(.hidden)
                .padding(6).frame(height: 90)
                .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 8))
            HStack {
                Text("Chỉ lưu trên máy này.").textStyle(.caption).foregroundStyle(tokens.muted)
                Spacer()
                SettingsButton(title: "Lưu ghi chú") { model.saveNote(chat, text: note) }
            }
            if let stats = model.stats[chat.id] {
                Rectangle().fill(tokens.border).frame(height: 1).padding(.vertical, 8)
                Text("Thống kê").textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.settingsText)
                Text("\(stats.total) tin nhắn · \(stats.last7d) trong 7 ngày qua").textStyle(.caption)
                    .foregroundStyle(tokens.secondary)
                HStack(alignment: .bottom, spacing: 4) {
                    let peak = max(stats.daily.max() ?? 1, 1)
                    ForEach(Array(stats.daily.enumerated()), id: \.offset) { _, count in
                        RoundedRectangle(cornerRadius: 2).fill(tokens.primary.opacity(0.8))
                            .frame(height: max(2, 40 * CGFloat(count) / CGFloat(peak)))
                            .frame(maxWidth: .infinity)
                    }
                }
                .frame(height: 40)
                .accessibilityLabel("Số tin nhắn mỗi ngày trong 7 ngày qua")
                Text("\(stats.photos) ảnh · \(stats.files) tập tin · \(stats.links) liên kết · \(stats.voices) tin thoại")
                    .textStyle(.caption).foregroundStyle(tokens.muted)
                ForEach(stats.top.prefix(5), id: \.name) { sender in
                    HStack {
                        Text(sender.name).textStyle(.caption).foregroundStyle(tokens.text).lineLimit(1)
                        Spacer()
                        Text("\(sender.count)").textStyle(.caption).foregroundStyle(tokens.muted)
                    }
                }
                if !stats.summary.isEmpty {
                    Text(stats.summary).textStyle(.caption).foregroundStyle(tokens.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .padding(.bottom, 20)
        .onAppear { model.loadNote(chat); model.loadStats(chat) }
        .onChange(of: model.notes[chat.id]) { _, text in
            if !loadedNote, let text { note = text; loadedNote = true }
        }
    }
}

// MARK: - Call devices and invites

struct CallDeviceSettings: View {
    let model: ChatModel
    @Environment(\.tokens) private var tokens

    var body: some View {
        SectionHeading(title: "Thiết bị gọi").padding(.bottom, -SettingsLayout.rowGap)
        if let devices = model.devices {
            SelectRow(label: "Micrô", options: [(id: "", title: "Mặc định")] + devices.microphones.map { ($0, $0) },
                      selection: Binding(get: { devices.microphone },
                                         set: { model.setDevices(microphone: $0, camera: devices.camera) }))
            SelectRow(label: "Camera", options: [(id: "", title: "Mặc định")] + devices.cameras.map { ($0, $0) },
                      selection: Binding(get: { devices.camera },
                                         set: { model.setDevices(microphone: devices.microphone, camera: $0) }))
        } else {
            Text(model.demo ? "Bản thử nghiệm không có thiết bị gọi." : "Đang tìm thiết bị…")
                .textStyle(.list).foregroundStyle(tokens.muted)
        }
    }
}

struct InviteSheet: View {
    let chat: Chat
    let model: ChatModel
    @State private var chosen: Set<String> = []
    @Environment(\.tokens) private var tokens
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Mời vào cuộc gọi").textStyle(TextStyle.list.weight(.semibold)).foregroundStyle(tokens.text)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 4) {
                    ForEach(model.members[chat.id] ?? []) { member in
                        Toggle(isOn: Binding(get: { chosen.contains(member.id) },
                                             set: { if $0 { chosen.insert(member.id) } else { chosen.remove(member.id) } })) {
                            Text(member.name).textStyle(.list)
                        }
                        .toggleStyle(.checkbox)
                    }
                }
            }
            HStack {
                SettingsButton(title: "Huỷ") { dismiss() }.keyboardShortcut(.cancelAction)
                Spacer()
                PillButton(title: "Mời \(chosen.count)", prominent: true) {
                    model.invite(chosen)
                    dismiss()
                }
                .disabled(chosen.isEmpty)
            }
        }
        .padding(20).frame(width: 340, height: 420).background(tokens.elevated)
        .onAppear { model.loadMembers(chat) }
    }
}

// MARK: - Composer extras

/// Stickers matching the word being typed; one click sends.
struct StickerSuggestions: View {
    let model: ChatModel

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                ForEach(model.stickerSuggestions.prefix(10), id: \.self) { item in
                    Button {
                        model.sendSticker(item)
                        if let id = model.selectedID { model.drafts[id] = "" }
                        model.stickerSuggestions = []
                    } label: {
                        MediaImage(key: item.mediaKey, model: model, maxPixel: 120) { Color.clear }
                            .aspectRatio(contentMode: .fit).frame(width: 52, height: 52)
                    }
                    .buttonStyle(.plain).interactivePointer()
                    .accessibilityLabel(item.label ?? "Nhãn dán")
                }
            }
        }
        .scrollIndicators(.never)
    }
}

/// The link being typed, previewed above the composer.
struct ComposingLink: View {
    let link: LinkInfo
    let dismiss: () -> Void
    @Environment(\.tokens) private var tokens

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "link").foregroundStyle(tokens.muted)
            VStack(alignment: .leading, spacing: 0) {
                Text(link.title ?? link.url).textStyle(TextStyle.caption.weight(.medium)).foregroundStyle(tokens.text)
                    .lineLimit(1)
                if let domain = link.domain { Text(domain).textStyle(.caption).foregroundStyle(tokens.muted) }
            }
            Spacer()
            IconButton(icon: .crossSmall, title: "Bỏ xem trước", size: 24, glyph: 20, action: dismiss)
        }
        .padding(.leading, 4)
    }
}

// MARK: - Password login

struct PasswordLogin: View {
    let model: ChatModel
    @State private var phone = ""
    @State private var password = ""
    @Environment(\.tokens) private var tokens

    var body: some View {
        VStack(spacing: 10) {
            field(TextField("", text: $phone, prompt: Text("Số điện thoại").foregroundStyle(tokens.muted)))
            field(SecureField("", text: $password, prompt: Text("Mật khẩu").foregroundStyle(tokens.muted))
                .onSubmit(login))
            PillButton(title: "Đăng nhập", prominent: true, action: login)
                .disabled(phone.isEmpty || password.isEmpty)
        }
        .frame(width: 260)
    }

    private func field(_ content: some View) -> some View {
        content.textFieldStyle(.plain).textStyle(.list)
            .padding(.horizontal, 12).frame(height: 40)
            .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 10))
            .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(tokens.border, lineWidth: 1) }
    }

    private func login() {
        guard !phone.isEmpty, !password.isEmpty else { return }
        model.loginWithPassword(phone: phone, password: password)
        password = ""
    }
}

// MARK: - Menu bar

/// The menu bar item: unread conversations, open, and quit (egui's tray).
struct TrayMenu: View {
    let model: ChatModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        let unread = model.chats.filter { ($0.unread ?? 0) > 0 && $0.muted != true }
        if unread.isEmpty {
            Text("Không có tin nhắn chưa đọc")
        } else {
            ForEach(unread.prefix(8)) { chat in
                Button("\(chat.name) (\(chat.unread ?? 0))") { show(chat.id) }
            }
        }
        Divider()
        Button("Mở Zalo") { show(nil) }
        if model.lock?.enabled == true {
            Button("Khoá ngay") { model.lockNow() }
        }
        Divider()
        Button("Thoát Zalo") { NSApp.terminate(nil) }.keyboardShortcut("q")
    }

    private func show(_ thread: String?) {
        openWindow(id: "chat")
        NSApp.activate()
        if let thread { model.selectedID = thread }
    }
}

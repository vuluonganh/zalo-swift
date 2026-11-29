import AppKit
import SwiftUI

// Batch 3 of the egui port: the conversation info panel, group members, pinned messages,
// polls, profiles, and syncing with the phone.

nonisolated struct Member: Decodable, Sendable, Identifiable, Equatable {
    let id: String
    let name: String
    let role: String?
    let hasAvatar: Bool?

    var roleLabel: String? {
        switch role {
        case "owner", "creator", "1": "Trưởng nhóm"
        case "admin", "2": "Phó nhóm"
        default: nil
        }
    }
}

nonisolated struct Profile: Decodable, Sendable, Equatable {
    let id: String
    let name: String
    let username: String?
    let status: String?
    let birthday: String?
    let gender: Int?
    let isFriend: Bool?
    let hasAvatar: Bool?
    let hasCover: Bool?
}

nonisolated struct PollRef: Decodable, Sendable, Equatable {
    let id: String
    let question: String
}

nonisolated struct PollChoice: Decodable, Sendable, Equatable, Identifiable {
    let id: Int64
    let content: String
    let votes: Int64
    let voted: Bool
}

nonisolated struct PollDetail: Decodable, Sendable, Equatable {
    let id: String
    let question: String
    var options: [PollChoice]
    let closed: Bool
    let multiple: Bool
    let anonymous: Bool
    let voters: Int64?
}

extension ChatModel {
    private func liveAction() -> Bool {
        if demo { error = "Bản thử nghiệm chưa hỗ trợ thao tác này." }
        return !demo
    }

    func loadMembers(_ chat: Chat) {
        guard !demo, chat.isGroup == true else { return }
        sendCommand(LiveCommand(action: "members", threadId: chat.id))
    }

    func leaveGroup(_ chat: Chat) {
        guard liveAction() else { return }
        infoOpen = false
        sendCommand(LiveCommand(action: "leave_group", threadId: chat.id))
    }

    func setMessagePinned(thread: String, message: Message, pin: Bool) {
        guard liveAction() else { return }
        var command = LiveCommand(action: "pin_message", threadId: thread, messageId: message.id)
        command.pin = pin
        sendCommand(command)
    }

    func loadPoll(thread: String, message: Message) {
        guard !demo, let poll = message.poll, polls[poll.id] == nil else { return }
        sendCommand(LiveCommand(action: "poll", threadId: thread, messageId: message.id))
    }

    func vote(_ poll: PollDetail, options: [Int64]) {
        guard liveAction(), !poll.closed, !options.isEmpty else { return }
        var command = LiveCommand(action: "vote")
        command.pollId = poll.id
        command.optionIds = options
        sendCommand(command)
    }

    func openProfile(_ userId: String) {
        guard liveAction() else { return }
        var command = LiveCommand(action: "profile")
        command.userId = userId
        sendCommand(command)
    }

    func syncPhone() {
        startSync(.phone, status: "Đang gửi yêu cầu đồng bộ tới điện thoại…")
    }

    func syncHistory() {
        startSync(.history, status: "Đang đồng bộ lịch sử nhóm và Cloud của tôi…")
    }

    private func startSync(_ kind: SyncKind, status: String) {
        guard liveAction(), sync == nil else { return }
        let action = kind == .phone ? "sync_phone" : "sync_history"
        if sendCommand(LiveCommand(action: action)) {
            sync = (kind, 0.05, status)
        }
    }

}

// MARK: - Info panel

/// The right-hand panel: who the conversation is with, its pinned messages, its photos,
/// and its settings.
struct InfoPanel: View {
    let chat: Chat
    let model: ChatModel
    let jump: (String) -> Void
    @State private var confirmLeave = false
    @Environment(\.tokens) private var tokens

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                VStack(spacing: 8) {
                    ChatAvatar(chat: chat, model: model, size: 72)
                    Text(chat.name).textStyle(TextStyle.list.weight(.semibold)).foregroundStyle(tokens.text)
                        .multilineTextAlignment(.center)
                    if chat.isGroup == true, let count = chat.memberCount ?? model.members[chat.id].map({ $0.count }) {
                        Text("\(count) thành viên").textStyle(.caption).foregroundStyle(tokens.muted)
                    }
                    if chat.isGroup != true {
                        PillButton(title: "Trang cá nhân") { model.openProfile(chat.id) }
                    }
                }
                .frame(maxWidth: .infinity)
                .padding(.top, 72)
                .padding(.bottom, 20)

                section("Tin nhắn đã ghim") {
                    let pinned = chat.messages.filter { $0.pinned == true }
                    if pinned.isEmpty {
                        note("Chưa có tin nhắn nào được ghim.")
                    }
                    ForEach(pinned.reversed()) { message in
                        Button { jump(message.displayId) } label: {
                            HStack(spacing: 8) {
                                Image(systemName: "pin.fill").font(.system(size: 11)).foregroundStyle(tokens.muted)
                                Text(Notifier.summary(message)).textStyle(.message).foregroundStyle(tokens.text)
                                    .lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
                            }
                            .padding(.vertical, 6).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).interactivePointer()
                    }
                }

                let photos = chat.messages.filter { $0.media?.isPhoto == true }
                if !photos.isEmpty {
                    section("Ảnh") {
                        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 4), count: 3), spacing: 4) {
                            ForEach(photos.suffix(12).reversed()) { photo in
                                Button { model.openViewer(thread: chat.id, message: photo.id) } label: {
                                    MediaImage(key: MediaKey(thread: chat.id, message: photo.id, variant: .thumb),
                                               model: model, maxPixel: 240) { Rectangle().fill(tokens.bubbleIn) }
                                        .aspectRatio(contentMode: .fill)
                                        .frame(minWidth: 0, maxWidth: .infinity)
                                        .aspectRatio(1, contentMode: .fit)
                                        .clipShape(RoundedRectangle(cornerRadius: 6))
                                        .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain).interactivePointer()
                            }
                        }
                    }
                }

                if chat.isGroup == true {
                    section("Thành viên") {
                        let members = model.members[chat.id] ?? []
                        if members.isEmpty {
                            ProgressView().controlSize(.small).frame(maxWidth: .infinity)
                        }
                        ForEach(members) { member in
                            Button { model.openProfile(member.id) } label: {
                                HStack(spacing: 10) {
                                    UserAvatar(id: member.id, name: member.name, hasAvatar: member.hasAvatar == true,
                                               model: model, size: 32)
                                    Text(member.name).textStyle(.list).foregroundStyle(tokens.text).lineLimit(1)
                                    Spacer(minLength: 4)
                                    if let role = member.roleLabel {
                                        Text(role).textStyle(.caption).foregroundStyle(tokens.muted)
                                    }
                                }
                                .padding(.vertical, 4).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain).interactivePointer()
                        }
                    }
                }

                NoteAndStats(chat: chat, model: model)

                section("Tuỳ chọn") {
                    ToggleRow(label: "Ghim cuộc trò chuyện", isOn: Binding(
                        get: { chat.pinned == true }, set: { model.setPinned(chat, $0) }))
                    ToggleRow(label: "Tắt thông báo", isOn: Binding(
                        get: { chat.muted == true }, set: { model.setMuted(chat, $0) }))
                    HStack(spacing: 8) {
                        SettingsButton(title: "Ẩn cuộc trò chuyện") { model.hide(chat) }
                        if chat.isGroup == true {
                            SettingsButton(title: "Rời nhóm", danger: true) { confirmLeave = true }
                        }
                    }
                    .padding(.top, 8)
                }
            }
            .padding(.horizontal, 20)
            .padding(.bottom, 24)
        }
        .scrollIndicators(.never)
        .frame(width: 300)
        .background(tokens.sidebar)
        .onAppear { model.loadMembers(chat) }
        .onChange(of: chat.id) { model.loadMembers(chat) }
        .confirmationDialog("Rời khỏi \(chat.name)?", isPresented: $confirmLeave) {
            Button("Rời nhóm", role: .destructive) { model.leaveGroup(chat) }
        } message: {
            Text("Bạn sẽ không nhận được tin nhắn của nhóm này nữa.")
        }
    }

    private func section<Content: View>(_ title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Rectangle().fill(tokens.border).frame(height: 1).padding(.bottom, 8)
            Text(title).textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.settingsText)
            content()
        }
        .padding(.bottom, 20)
    }

    private func note(_ text: String) -> some View {
        Text(text).textStyle(.caption).foregroundStyle(tokens.muted)
    }
}

/// Anyone's avatar by user id, with initials until it loads.
struct UserAvatar: View {
    let id: String
    let name: String
    let hasAvatar: Bool
    let model: ChatModel
    let size: CGFloat

    var body: some View {
        if hasAvatar {
            MediaImage(key: MediaKey(thread: "user", message: id, variant: .thumb), model: model,
                       maxPixel: Int(size * 2)) { Avatar(name: name, size: size) }
                .aspectRatio(contentMode: .fill)
                .frame(width: size, height: size)
                .clipShape(Circle())
        } else {
            Avatar(name: name, size: size)
        }
    }
}

// MARK: - Profile

struct ProfileSheet: View {
    let profile: Profile
    let model: ChatModel
    @Environment(\.tokens) private var tokens
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(spacing: 0) {
            ZStack(alignment: .topTrailing) {
                Group {
                    if profile.hasCover == true {
                        MediaImage(key: MediaKey(thread: "cover", message: profile.id, variant: .thumb),
                                   model: model, maxPixel: 960) { Rectangle().fill(tokens.bubbleIn) }
                            .aspectRatio(contentMode: .fill)
                    } else {
                        Rectangle().fill(tokens.bubbleIn)
                    }
                }
                .frame(width: 380, height: 140)
                .clipped()
                IconButton(icon: .crossSmall, title: "Đóng", glyph: 24) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                    .padding(8)
            }
            UserAvatar(id: profile.id, name: profile.name, hasAvatar: profile.hasAvatar == true, model: model, size: 88)
                .overlay { Circle().strokeBorder(tokens.elevated, lineWidth: 3) }
                .padding(.top, -44)
            Text(profile.name).textStyle(.title).foregroundStyle(tokens.text).padding(.top, 8)
            if let status = profile.status, !status.isEmpty {
                Text(status).textStyle(.list).foregroundStyle(tokens.secondary)
                    .multilineTextAlignment(.center).padding(.horizontal, 24).padding(.top, 4)
            }
            VStack(alignment: .leading, spacing: 8) {
                row("Giới tính", profile.gender == 0 ? "Nam" : profile.gender == 1 ? "Nữ" : nil)
                row("Ngày sinh", profile.birthday)
                row("Bạn bè", profile.isFriend == true ? "Đã là bạn bè" : "Chưa kết bạn")
            }
            .padding(20)
            Spacer(minLength: 0)
            HStack(spacing: 8) {
                PillButton(title: "Nhắn tin", prominent: true) {
                    if model.chats.contains(where: { $0.id == profile.id }) {
                        model.selectedID = profile.id
                        model.infoOpen = false
                    } else {
                        var command = LiveCommand(action: "open_user")
                        command.userId = profile.id
                        model.sendCommand(command)
                    }
                    dismiss()
                }
            }
            .padding(.bottom, 20)
        }
        .frame(width: 380, height: 440)
        .background(tokens.elevated)
    }

    @ViewBuilder
    private func row(_ label: String, _ value: String?) -> some View {
        if let value, !value.isEmpty {
            HStack {
                Text(label).textStyle(.list).foregroundStyle(tokens.muted)
                Spacer()
                Text(value).textStyle(.list).foregroundStyle(tokens.settingsText)
            }
        }
    }
}

// MARK: - Pinned banner

/// Under the header: the newest pinned message; clicking jumps to it.
struct PinnedBanner: View {
    let messages: [Message]
    let jump: (String) -> Void
    let showAll: () -> Void
    @Environment(\.tokens) private var tokens

    var body: some View {
        if let latest = messages.last {
            HStack(spacing: 10) {
                Image(systemName: "pin.fill").font(.system(size: 12)).foregroundStyle(tokens.secondary)
                Button { jump(latest.displayId) } label: {
                    VStack(alignment: .leading, spacing: 0) {
                        Text("Tin nhắn đã ghim").textStyle(TextStyle.caption.weight(.medium)).foregroundStyle(tokens.text)
                        Text(Notifier.summary(latest)).textStyle(.caption).foregroundStyle(tokens.secondary).lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain).interactivePointer()
                if messages.count > 1 {
                    Button(action: showAll) {
                        Text("+\(messages.count - 1)").textStyle(.caption).foregroundStyle(tokens.secondary)
                    }
                    .buttonStyle(.plain).interactivePointer()
                    .help("Xem tất cả tin nhắn đã ghim")
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 8)
            .frame(maxWidth: 420)
            .floatingSurface(RoundedRectangle(cornerRadius: 14))
        }
    }
}

// MARK: - Polls

struct PollCard: View {
    let thread: String
    let message: Message
    let model: ChatModel
    @State private var chosen: Set<Int64> = []
    @Environment(\.tokens) private var tokens

    var body: some View {
        let ref = message.poll
        let poll = ref.flatMap { model.polls[$0.id] }
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                Image(systemName: "chart.bar.doc.horizontal").foregroundStyle(tokens.secondary)
                Text("Bình chọn").textStyle(TextStyle.caption.weight(.medium)).foregroundStyle(tokens.secondary)
            }
            Text(poll?.question ?? ref?.question ?? "").textStyle(TextStyle.message.weight(.medium))
                .foregroundStyle(tokens.text)
            if let poll {
                let total = max(poll.options.reduce(0) { $0 + $1.votes }, 1)
                ForEach(poll.options) { option in
                    Button {
                        if poll.multiple {
                            if chosen.contains(option.id) { chosen.remove(option.id) } else { chosen.insert(option.id) }
                        } else {
                            model.vote(poll, options: [option.id])
                        }
                    } label: {
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Image(systemName: option.voted || chosen.contains(option.id)
                                      ? (poll.multiple ? "checkmark.square.fill" : "largecircle.fill.circle")
                                      : (poll.multiple ? "square" : "circle"))
                                    .foregroundStyle(tokens.secondary)
                                Text(option.content).textStyle(.message).foregroundStyle(tokens.text)
                                Spacer()
                                Text("\(option.votes)").textStyle(.caption).foregroundStyle(tokens.muted)
                            }
                            GeometryReader { geometry in
                                ZStack(alignment: .leading) {
                                    Capsule().fill(tokens.border)
                                    Capsule().fill(tokens.primary)
                                        .frame(width: geometry.size.width * CGFloat(option.votes) / CGFloat(total))
                                }
                            }
                            .frame(height: 4)
                        }
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).interactivePointer()
                    .disabled(poll.closed)
                }
                if poll.multiple && !chosen.isEmpty && !poll.closed {
                    PillButton(title: "Bình chọn", prominent: true) {
                        model.vote(poll, options: Array(chosen))
                        chosen = []
                    }
                }
                Text(poll.closed ? "Đã khoá bình chọn" : "\(poll.voters ?? 0) người đã bình chọn")
                    .textStyle(.caption).foregroundStyle(tokens.muted)
            } else {
                ProgressView().controlSize(.small)
            }
        }
        .padding(14)
        .frame(width: 300, alignment: .leading)
        .background(tokens.bubbleIn, in: RoundedRectangle(cornerRadius: 16))
        .onAppear { model.loadPoll(thread: thread, message: message) }
    }
}

// MARK: - Sync

enum SyncKind: String {
    case phone, history
}

/// Shown in the sidebar while a phone or history sync runs.
struct SyncStatus: View {
    let progress: Double
    let status: String
    @Environment(\.tokens) private var tokens

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(status).textStyle(.caption).foregroundStyle(tokens.secondary).lineLimit(2)
            ProgressView(value: min(max(progress, 0), 1)).progressViewStyle(.linear).tint(tokens.primary)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
        .accessibilityElement(children: .combine)
    }
}

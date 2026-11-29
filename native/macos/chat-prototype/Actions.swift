import AppKit
import SwiftUI

// Message and conversation actions from the egui app: reply, react, edit, recall, delete,
// forward, read state, typing, pin / mute / hide, and older history.

nonisolated struct ReplyInfo: Decodable, Sendable, Equatable {
    let sender: String?
    let text: String
}

nonisolated struct ReactionInfo: Decodable, Sendable, Equatable {
    let emoji: String
    let count: Int
    let mine: Bool?
}

enum ComposeMode: Equatable {
    case reply(Message)
    case edit(Message)

    var message: Message {
        switch self {
        case .reply(let message), .edit(let message): message
        }
    }

    static func == (lhs: Self, rhs: Self) -> Bool {
        switch (lhs, rhs) {
        case (.reply(let a), .reply(let b)), (.edit(let a), .edit(let b)): a.id == b.id
        default: false
        }
    }
}

/// egui's quick reactions, in its order.
let quickReactions = ["👍", "❤️", "😆", "😮", "😢", "😠"]

extension Message {
    var isRecalled: Bool { recalled == true }
    /// Plain text a user can copy, edit or quote.
    var plainText: String { media?.caption ?? (linkTitle ?? text) }
    var canEdit: Bool { isOutgoing && media == nil && linkTitle == nil && !isRecalled }
}

extension ChatModel {
    private func liveOnly() -> Bool {
        if demo { error = "Bản thử nghiệm chưa hỗ trợ thao tác này." }
        return !demo
    }

    private func command(_ action: String, thread: String, message: String? = nil,
                         text: String? = nil, configure: (inout LiveCommand) -> Void = { _ in }) {
        var command = LiveCommand(action: action, threadId: thread, messageId: message, text: text)
        configure(&command)
        sendCommand(command)
    }

    // MARK: Composer modes

    func startReply(thread: String, message: Message) {
        composing[thread] = .reply(message)
    }

    func startEdit(thread: String, message: Message) {
        composing[thread] = .edit(message)
        drafts[thread] = message.text
    }

    func cancelCompose(thread: String) {
        if case .edit = composing[thread] { drafts[thread] = "" }
        composing[thread] = nil
    }

    /// Sends the draft as a reply or an edit. Returns false when the normal send should run.
    func sendComposed(_ mode: ComposeMode) -> Bool {
        guard let selectedID else { return false }
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return true }
        guard liveOnly() else { return true }
        switch mode {
        case .reply(let message):
            sending = true
            pendingSend = (selectedID, draft)
            command("reply", thread: selectedID, message: message.id, text: text)
        case .edit(let message):
            command("edit", thread: selectedID, message: message.id, text: text)
            composing[selectedID] = nil
            drafts[selectedID] = ""
        }
        return true
    }

    // MARK: Message actions

    func react(thread: String, message: String, emoji: String) {
        guard liveOnly() else { return }
        command("react", thread: thread, message: message) { $0.reaction = emoji }
    }

    func recall(thread: String, message: String) {
        guard liveOnly() else { return }
        command("recall", thread: thread, message: message)
    }

    func deleteForMe(thread: String, message: String) {
        guard liveOnly() else { return }
        command("delete_message", thread: thread, message: message)
    }

    func copyText(_ message: Message) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(message.plainText, forType: .string)
    }

    func forward(_ message: Message, from thread: String, to target: String) {
        forwarding = nil
        guard liveOnly() else { return }
        command("forward", thread: thread, message: message.id) { $0.targetId = target }
    }

    // MARK: Conversation state

    /// Clears the open conversation's unread count while the app is in front.
    func markSelectedReadIfActive() {
        guard !demo, NSApp.isActive, let chat = selected, (chat.unread ?? 0) > 0 else { return }
        command("mark_read", thread: chat.id)
    }

    /// Tells the other side we are typing, at most every three seconds.
    func noteTyping() {
        guard !demo, let selectedID, Date().timeIntervalSince(lastTypingSent) > 3 else { return }
        lastTypingSent = Date()
        command("typing", thread: selectedID)
    }

    func setPinned(_ chat: Chat, _ pin: Bool) {
        guard liveOnly() else { return }
        command("pin_thread", thread: chat.id) { $0.pin = pin }
    }

    func setMuted(_ chat: Chat, _ mute: Bool) {
        guard liveOnly() else { return }
        command("mute_thread", thread: chat.id) { $0.mute = mute }
    }

    func setUnread(_ chat: Chat, _ unread: Bool) {
        guard liveOnly() else { return }
        command("mark_unread", thread: chat.id) { $0.unread = unread }
    }

    func hide(_ chat: Chat) {
        guard liveOnly() else { return }
        command("hide_thread", thread: chat.id)
        if selectedID == chat.id { selectedID = chats.first { $0.id != chat.id }?.id }
    }

    /// Asks for a conversation's history the first time it opens in this session.
    func openThread(_ id: String) {
        guard !demo, !historyRequested.contains(id),
              let chat = chats.first(where: { $0.id == id }), chat.messages.count < 150 else { return }
        historyRequested.insert(id)
        loadingHistory.insert(id)
        command("open_thread", thread: id)
        // The bridge answers with `history_loaded`; never leave the spinner up forever.
        Task {
            try? await Task.sleep(for: .seconds(20))
            loadingHistory.remove(id)
        }
    }

    func loadOlder(_ chat: Chat) {
        guard !demo, !loadingOlder.contains(chat.id) else { return }
        loadingOlder.insert(chat.id)
        command("load_older", thread: chat.id)
    }
}

// MARK: - Views

/// The quoted message inside a reply bubble: a bar, the sender, two lines of text.
struct ReplyQuote: View {
    let reply: ReplyInfo
    let outgoing: Bool
    @Environment(\.tokens) private var tokens

    var body: some View {
        HStack(spacing: 8) {
            Capsule().fill(outgoing ? tokens.bubbleOutText.opacity(0.5) : tokens.muted).frame(width: 2)
            VStack(alignment: .leading, spacing: 0) {
                if let sender = reply.sender, !sender.isEmpty {
                    Text(sender).textStyle(TextStyle.caption.weight(.medium))
                }
                Text(reply.text).textStyle(.caption).lineLimit(2)
            }
            .foregroundStyle(outgoing ? tokens.bubbleOutText.opacity(0.8) : tokens.secondary)
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Trả lời \(reply.sender ?? ""): \(reply.text)")
    }
}

/// Reaction counts under a bubble; the user's own reactions are outlined, and clicking one
/// takes it back.
struct ReactionChips: View {
    let reactions: [ReactionInfo]
    let toggle: (ReactionInfo) -> Void
    @Environment(\.tokens) private var tokens

    var body: some View {
        HStack(spacing: 4) {
            ForEach(reactions, id: \.emoji) { reaction in
                Button { toggle(reaction) } label: {
                    HStack(spacing: 2) {
                        Text(reaction.emoji).font(.system(size: 12))
                        if reaction.count > 1 {
                            Text("\(reaction.count)").textStyle(.caption).foregroundStyle(tokens.secondary)
                        }
                    }
                    .padding(.horizontal, 6)
                    .frame(height: 22)
                    .background(tokens.elevated, in: Capsule())
                    .overlay {
                        Capsule().strokeBorder(reaction.mine == true ? tokens.focusRing : tokens.ring, lineWidth: 1)
                    }
                }
                .buttonStyle(.plain).interactivePointer()
                .accessibilityLabel("\(reaction.emoji) \(reaction.count)")
                .accessibilityHint(reaction.mine == true ? "Bỏ cảm xúc" : "")
            }
        }
    }
}

/// The right-click menu of a message.
struct MessageMenu: View {
    let thread: String
    let message: Message
    let model: ChatModel

    var body: some View {
        if !message.isRecalled {
            Button("Trả lời") { model.startReply(thread: thread, message: message) }
            Menu("Thả cảm xúc") {
                ForEach(quickReactions, id: \.self) { emoji in
                    Button(emoji) { model.react(thread: thread, message: message.id, emoji: emoji) }
                }
                Divider()
                Button("Bỏ cảm xúc") { model.react(thread: thread, message: message.id, emoji: "") }
            }
            Button("Sao chép") { model.copyText(message) }
            if message.media == nil && !message.text.isEmpty {
                Button("Dịch sang tiếng Việt") { model.translate(thread: thread, message: message.id) }
            }
            Button("Chuyển tiếp…") { model.forwarding = (thread, message) }
            if message.canEdit {
                Button("Sửa") { model.startEdit(thread: thread, message: message) }
            }
            Button(message.saved == true ? "Bỏ lưu tin nhắn" : "Lưu tin nhắn") {
                model.setSaved(thread: thread, message: message, saved: message.saved != true)
            }
            Menu("Nhắc tôi") {
                ForEach(reminderChoices, id: \.title) { choice in
                    Button(choice.title) { model.remind(thread: thread, message: message, seconds: choice.seconds) }
                }
            }
            Button(message.pinned == true ? "Bỏ ghim tin nhắn" : "Ghim tin nhắn") {
                model.setMessagePinned(thread: thread, message: message, pin: message.pinned != true)
            }
            Divider()
            if message.isOutgoing {
                Button("Thu hồi", role: .destructive) { model.recall(thread: thread, message: message.id) }
            }
        }
        Button("Xoá ở phía tôi", role: .destructive) { model.deleteForMe(thread: thread, message: message.id) }
    }
}

/// Above the composer while replying or editing: what, and a way out.
struct ComposeBanner: View {
    let mode: ComposeMode
    let cancel: () -> Void
    @Environment(\.tokens) private var tokens

    var body: some View {
        HStack(spacing: 8) {
            Capsule().fill(tokens.primary).frame(width: 2, height: 28)
            VStack(alignment: .leading, spacing: 0) {
                Text(title).textStyle(TextStyle.caption.weight(.medium)).foregroundStyle(tokens.text)
                Text(mode.message.plainText).textStyle(.caption).foregroundStyle(tokens.muted).lineLimit(1)
            }
            Spacer(minLength: 8)
            IconButton(icon: .crossSmall, title: "Huỷ", size: 24, glyph: 20, action: cancel)
                .keyboardShortcut(.cancelAction)
        }
        .padding(.leading, 4)
    }

    private var title: String {
        switch mode {
        case .reply(let message): message.isOutgoing ? "Trả lời chính bạn" : "Trả lời \(message.senderName ?? "tin nhắn")"
        case .edit: "Sửa tin nhắn"
        }
    }
}

/// "… đang soạn tin" under the transcript.
struct TypingLine: View {
    let name: String
    @Environment(\.tokens) private var tokens

    var body: some View {
        HStack(spacing: 6) {
            Text("•••").textStyle(TextStyle.caption.weight(.semibold)).foregroundStyle(tokens.muted)
            Text("\(name) đang soạn tin…").textStyle(.caption).foregroundStyle(tokens.muted)
        }
        .padding(.horizontal, 28)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }
}

/// Picks the conversation a message is forwarded to.
struct ForwardSheet: View {
    let thread: String
    let message: Message
    let model: ChatModel
    @State private var query = ""
    @Environment(\.tokens) private var tokens
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text("Chuyển tiếp tin nhắn").textStyle(TextStyle.list.weight(.semibold))
                Spacer()
                IconButton(icon: .crossSmall, title: "Đóng", glyph: 24) { dismiss() }
                    .keyboardShortcut(.cancelAction)
            }
            Text(message.plainText).textStyle(.caption).foregroundStyle(tokens.muted).lineLimit(2)
            TextField("", text: $query, prompt: Text("Tìm cuộc trò chuyện…").foregroundStyle(tokens.muted))
                .textFieldStyle(.plain).textStyle(.list)
                .padding(.horizontal, 12).frame(height: 36)
                .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 8))
            ScrollView {
                LazyVStack(spacing: 2) {
                    ForEach(model.chats.filter { query.isEmpty || $0.name.localizedStandardContains(query) }) { chat in
                        Button {
                            model.forward(message, from: thread, to: chat.id)
                        } label: {
                            HStack(spacing: 12) {
                                ChatAvatar(chat: chat, model: model, size: 32)
                                Text(chat.name).textStyle(.list).foregroundStyle(tokens.text).lineLimit(1)
                                Spacer()
                            }
                            .padding(8)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).interactivePointer()
                    }
                }
            }
        }
        .padding(20)
        .frame(width: 380, height: 460)
        .background(tokens.elevated)
    }
}

/// A short confirmation at the bottom of the window.
struct Toast: View {
    let text: String
    @Environment(\.tokens) private var tokens

    var body: some View {
        Text(text).textStyle(.message).foregroundStyle(tokens.inverseText)
            .padding(.horizontal, 14).padding(.vertical, 8)
            .background(tokens.inverseFill, in: Capsule())
            .accessibilityAddTraits(.updatesFrequently)
    }
}

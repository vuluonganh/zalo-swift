import AppKit
import AVFoundation
import Observation
import SwiftUI
import UserNotifications

// Batch 2 of the egui port: stickers, emoji, voice notes, link cards, translation, new
// chats by phone number, and notifications.

nonisolated struct LinkInfo: Decodable, Sendable, Equatable {
    let url: String
    let title: String?
    let description: String?
    let domain: String?
}

nonisolated struct StickerPack: Decodable, Sendable, Identifiable, Equatable {
    let id: UInt64
    let name: String
    let count: Int?
}

nonisolated struct StickerItem: Codable, Sendable, Hashable {
    let stickerId: UInt64
    let cateId: UInt64
    let stickerType: UInt32
    let label: String?

    /// The media key the bridge resolves to this sticker's image.
    var mediaKey: MediaKey {
        MediaKey(thread: "sticker", message: "\(cateId):\(stickerId)", variant: .thumb)
    }
}

nonisolated struct FoundUser: Decodable, Sendable, Equatable {
    let userId: String
    let name: String
    let phone: String?
    /// "friend", "requested", "incoming", "stranger" or "unknown".
    var friendship: String?
    let hasChat: Bool?
}

// MARK: - Stickers

@MainActor @Observable
final class StickerLibrary {
    var packs: [StickerPack] = []
    var items: [UInt64: [StickerItem]] = [:]
    var results: [StickerItem] = []
    var recent: [StickerItem] = StickerLibrary.loadRecent()
    @ObservationIgnored var requestedStore = false

    func remember(_ item: StickerItem) {
        recent.removeAll { $0 == item }
        recent.insert(item, at: 0)
        recent = Array(recent.prefix(24))
        if let data = try? JSONEncoder().encode(recent) {
            UserDefaults.standard.set(data, forKey: "recentStickers")
        }
    }

    private static func loadRecent() -> [StickerItem] {
        guard let data = UserDefaults.standard.data(forKey: "recentStickers") else { return [] }
        return (try? JSONDecoder().decode([StickerItem].self, from: data)) ?? []
    }
}

// MARK: - Voice

@MainActor @Observable
final class VoiceCenter {
    private(set) var playing: MediaKey?
    private(set) var paused = false
    private(set) var progress: Double = 0
    private(set) var duration: TimeInterval = 0
    /// The voice message being downloaded to play.
    var waiting: MediaKey?
    private(set) var recordingSince: Date?
    @ObservationIgnored private var player: AVAudioPlayer?
    @ObservationIgnored private var recorder: AVAudioRecorder?
    @ObservationIgnored private var files: [MediaKey: URL] = [:]
    @ObservationIgnored private var ticker: Task<Void, Never>?

    var isRecording: Bool { recordingSince != nil }

    func file(for key: MediaKey) -> URL? { files[key] }

    func play(_ url: URL, key: MediaKey) {
        files[key] = url
        if waiting == key { waiting = nil }
        stop()
        guard let player = try? AVAudioPlayer(contentsOf: url) else { return }
        self.player = player
        duration = player.duration
        playing = key
        paused = false
        player.play()
        ticker = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(100))
                guard let self, let player = self.player else { return }
                self.progress = player.duration > 0 ? player.currentTime / player.duration : 0
                if !player.isPlaying && !self.paused {
                    self.stop()
                    return
                }
            }
        }
    }

    func togglePause() {
        guard let player else { return }
        if player.isPlaying {
            player.pause()
            paused = true
        } else {
            player.play()
            paused = false
        }
    }

    func stop() {
        ticker?.cancel()
        player?.stop()
        player = nil
        playing = nil
        paused = false
        progress = 0
    }

    /// Records 16 kHz mono AAC in an ADTS `.aac` file, the format egui sends.
    func startRecording() async -> Bool {
        guard !isRecording, await AVCaptureDevice.requestAccess(for: .audio) else { return false }
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Zalo Voice", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let url = folder.appendingPathComponent("voice-\(UUID().uuidString).aac")
        let settings: [String: Any] = [
            AVFormatIDKey: kAudioFormatMPEG4AAC,
            AVSampleRateKey: 16_000,
            AVNumberOfChannelsKey: 1,
            AVEncoderBitRateKey: 64_000,
        ]
        guard let recorder = try? AVAudioRecorder(url: url, settings: settings), recorder.record() else {
            return false
        }
        stop()
        self.recorder = recorder
        recordingSince = Date()
        return true
    }

    /// Stops recording; returns the file and its length when there is something to send.
    func finishRecording(keep: Bool) -> (url: URL, seconds: Int)? {
        guard let recorder, let since = recordingSince else { return nil }
        recorder.stop()
        self.recorder = nil
        recordingSince = nil
        let seconds = Int(Date().timeIntervalSince(since).rounded())
        guard keep, seconds >= 1 else {
            try? FileManager.default.removeItem(at: recorder.url)
            return nil
        }
        return (recorder.url, seconds)
    }
}

// MARK: - Phone lookup

struct PhoneFinder {
    var open = false
    var phone = ""
    var loading = false
    var user: FoundUser?
    var error: String?
}

// MARK: - Notifications

/// Posts a notification for each new incoming message the user is not looking at, and
/// keeps the dock badge at the unread count.
@MainActor
final class Notifier: NSObject, UNUserNotificationCenterDelegate {
    private var started = false
    private var since = Int64(Date().timeIntervalSince1970 * 1000)
    private var notified: [String: Int64] = [:]
    private var open: ((String) -> Void)?

    func start(open: @escaping (String) -> Void) {
        self.open = open
        guard !started else { return }
        started = true
        since = Int64(Date().timeIntervalSince1970 * 1000)
        let center = UNUserNotificationCenter.current()
        center.delegate = self
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    func update(chats changed: [Chat], all: [Chat], selected: String?, masked: Bool = false) {
        let unread = all.filter { $0.muted != true }.reduce(0) { $0 + ($1.unread ?? 0) }
        NSApp.dockTile.badgeLabel = unread > 0 ? (unread > 99 ? "99+" : "\(unread)") : nil
        guard started, NotificationPrefs.enabled else { return }
        for chat in changed where chat.muted != true {
            guard let last = chat.messages.last, !last.isOutgoing, last.ts > since,
                  last.ts > notified[chat.id] ?? 0 else { continue }
            notified[chat.id] = last.ts
            if NSApp.isActive && selected == chat.id { continue }
            let content = UNMutableNotificationContent()
            let body = Notifier.summary(last)
            if masked {
                // App locked with "hide notifications": say nothing about who or what.
                content.title = "Zalo"
                content.body = "Bạn có tin nhắn mới"
            } else {
                content.title = chat.name
                content.body = !NotificationPrefs.preview ? "Tin nhắn mới"
                    : chat.isGroup == true ? "\(last.senderName ?? "Thành viên"): \(body)" : body
            }
            content.threadIdentifier = chat.id
            content.sound = NotificationPrefs.sound ? .default : nil
            UNUserNotificationCenter.current().add(
                UNNotificationRequest(identifier: "\(chat.id)-\(last.id)", content: content, trigger: nil))
        }
    }

    /// A reminder the worker found due.
    func remind(title: String, body: String, thread: String) {
        guard started else { return }
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        content.threadIdentifier = thread
        content.sound = NotificationPrefs.sound ? .default : nil
        UNUserNotificationCenter.current().add(
            UNNotificationRequest(identifier: "reminder-\(thread)-\(UUID().uuidString)", content: content, trigger: nil))
    }

    static func summary(_ message: Message) -> String {
        switch message.media?.kind {
        case "photo": "[Hình ảnh]"
        case "sticker": "[Nhãn dán]"
        case "video": "[Video]"
        case "voice": "[Tin nhắn thoại]"
        case "call": message.media?.call?.title ?? "[Cuộc gọi]"
        default: message.linkTitle.map { "[Tập tin] \($0)" } ?? message.text
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
                                            didReceive response: UNNotificationResponse) async {
        let thread = response.notification.request.content.threadIdentifier
        await select(thread)
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter,
                                            willPresent notification: UNNotification) async
        -> UNNotificationPresentationOptions {
        [.banner, .sound]
    }

    private func select(_ thread: String) {
        NSApp.activate()
        open?(thread)
    }
}

// MARK: - Model actions

extension ChatModel {
    private func send(_ action: String, _ configure: (inout LiveCommand) -> Void) {
        var command = LiveCommand(action: action)
        configure(&command)
        sendCommand(command)
    }

    func loadStickerStore() {
        guard !demo, !stickers.requestedStore else { return }
        stickers.requestedStore = true
        sendCommand(LiveCommand(action: "sticker_store"))
    }

    func loadPack(_ pack: StickerPack) {
        guard !demo, stickers.items[pack.id] == nil else { return }
        send("sticker_pack") { $0.cateId = pack.id; $0.text = pack.name }
    }

    func searchStickers(_ keyword: String) {
        guard !demo else { return }
        send("search_stickers") { $0.keyword = keyword }
    }

    func sendSticker(_ item: StickerItem) {
        guard let selectedID else { return }
        if demo { error = "Bản thử nghiệm chưa gửi được nhãn dán."; return }
        stickers.remember(item)
        send("send_sticker") {
            $0.threadId = selectedID
            $0.stickerId = item.stickerId
            $0.cateId = item.cateId
            $0.stickerType = item.stickerType
        }
    }

    /// Plays, pauses or downloads-then-plays a voice message.
    func toggleVoice(thread: String, message: String) {
        let key = MediaKey(thread: thread, message: message, variant: .full)
        if voice.playing == key {
            voice.togglePause()
        } else if let file = voice.file(for: key) {
            voice.play(file, key: key)
        } else if !demo {
            voice.waiting = key
            openVideo(thread: thread, message: message)
        } else {
            error = "Bản thử nghiệm không có tin nhắn thoại mẫu."
        }
    }

    func startRecording() {
        if demo { error = "Bản thử nghiệm chưa ghi âm được."; return }
        Task {
            if !(await voice.startRecording()) {
                error = "Hãy cho phép Zalo dùng micrô trong Cài đặt hệ thống."
            }
        }
    }

    func finishRecording(send keep: Bool) {
        guard let selectedID, let (url, seconds) = voice.finishRecording(keep: keep) else { return }
        send("send_voice") {
            $0.threadId = selectedID
            $0.path = url.path
            $0.duration = seconds
        }
        uploading[selectedID, default: 0] += 1
    }

    func translate(thread: String, message: String) {
        guard !demo else { error = "Bản thử nghiệm chưa dịch được."; return }
        toast = "Đang dịch…"
        sendCommand(LiveCommand(action: "translate", threadId: thread, messageId: message))
    }

    func openLink(_ link: LinkInfo) {
        guard let url = URL(string: link.url), ["http", "https"].contains(url.scheme?.lowercased() ?? "") else {
            return
        }
        NSWorkspace.shared.open(url)
    }

    func lookupPhone() {
        let phone = finder.phone.trimmingCharacters(in: .whitespaces)
        guard !phone.isEmpty else { return }
        if demo { finder.error = "Bản thử nghiệm không tìm được số điện thoại."; return }
        finder.loading = true
        finder.error = nil
        finder.user = nil
        send("lookup_phone") { $0.phone = phone }
    }

    func openUser(_ user: FoundUser) {
        send("open_user") { $0.userId = user.userId }
    }

    func befriend(_ user: FoundUser) {
        let accept = user.friendship == "incoming"
        send(accept ? "accept_friend" : "add_friend") { $0.userId = user.userId }
        finder.user?.friendship = accept ? "friend" : "requested"
        toast = accept ? "Đã đồng ý kết bạn." : "Đã gửi lời mời kết bạn."
    }
}

// MARK: - Views

/// A composer tool drawn with an SF Symbol, sized like the designer's attach buttons.
struct ComposerSymbolButton: View {
    let symbol: String
    let title: String
    var active = false
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 15, weight: .regular))
                .foregroundStyle(hovered || active ? tokens.text : tokens.secondary)
                .frame(width: 28, height: 28)
                .background(hovered || active ? tokens.iconButtonFill : .clear, in: RoundedRectangle(cornerRadius: 8))
                .contentShape(Rectangle())
        }
        .buttonStyle(PressFeedback())
        .onHover { hovered = $0 }
        .frame(width: 32, height: 32)
        .help(title)
        .accessibilityLabel(title)
    }
}

/// The composer's last slot: the mic while the draft is empty, the send button once there's
/// something to send. It's one button that morphs, so the swap reads as one control changing
/// role. The accent disc grows in behind as the mic softens away and the plane turns into
/// place; emptying the draft plays it back.
struct SendOrDictateButton: View {
    let canSend: Bool
    let size: CGFloat
    let sendTitle: String
    let send: () -> Void
    let dictate: () -> Void
    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion
    @State private var hovered = false

    /// The paper plane's ink sits high and right in its 24-unit box: ink centroid (13.1, 9.0),
    /// box centre (12.5, 11.7). Splitting the difference and moving that point onto the
    /// disc's centre at 20 pt gives this nudge, so the plane looks centred, not just measures so.
    static let sendOpticalOffset = CGSize(width: -0.6, height: 1.4)

    var body: some View {
        Button {
            canSend ? send() : dictate()
        } label: {
            ZStack {
                RoundedRectangle(cornerRadius: 8)
                    .fill(hovered && !canSend ? tokens.iconButtonFill : .clear)
                    .frame(width: 28, height: 28)
                Circle()
                    .fill(hovered ? tokens.primaryHover : tokens.primary)
                    .scaleEffect(canSend || !motion.allowsMovement ? 1 : 0.4)
                    .opacity(canSend ? 1 : 0)
                Image(systemName: "mic")
                    .font(.system(size: 15, weight: .regular))
                    .foregroundStyle(hovered ? tokens.text : tokens.secondary)
                    .modifier(GlyphSwap(shown: !canSend, rotation: 0))
                IconView(icon: .send, size: 20)
                    .foregroundStyle(tokens.primaryText)
                    .offset(Self.sendOpticalOffset)
                    .modifier(GlyphSwap(shown: canSend, rotation: -30))
            }
            .frame(width: size, height: size)
            .contentShape(Circle())
            .animation(morph, value: canSend)
        }
        .buttonStyle(PressFeedback())
        .keyboardShortcut(canSend ? KeyboardShortcut(.return, modifiers: [.command]) : nil)
        .onHover { hovered = $0 }
        .help(canSend ? sendTitle : "Ghi âm tin nhắn thoại")
        .accessibilityLabel(canSend ? sendTitle : "Ghi âm tin nhắn thoại")
    }

    /// Quick and without overshoot: it changes on the first and last keystroke of a message.
    private var morph: Animation? {
        guard motion.enabled else { return nil }
        return motion.allowsMovement ? .spring(duration: motion.duration(0.22), bounce: 0) : motion.feedback
    }
}

/// One glyph of the send/dictate morph: in place and sharp when shown; small, turned and
/// blurred when not. Reduce Motion keeps only the fade.
private struct GlyphSwap: ViewModifier {
    let shown: Bool
    let rotation: Double
    @Environment(\.appMotion) private var motion

    func body(content: Content) -> some View {
        let settled = shown || !motion.allowsMovement
        content
            .blur(radius: settled ? 0 : 3)
            .scaleEffect(settled ? 1 : 0.5)
            .rotationEffect(.degrees(settled ? 0 : rotation))
            .opacity(shown ? 1 : 0)
            .accessibilityHidden(true)
    }
}

/// Recent stickers, the store's packs, and search, as in egui's sticker panel.
struct StickerPicker: View {
    let model: ChatModel
    let close: () -> Void
    @State private var tab: UInt64? = nil
    @State private var query = ""
    @Environment(\.tokens) private var tokens

    private var library: StickerLibrary { model.stickers }

    var body: some View {
        VStack(spacing: 8) {
            HStack(spacing: 8) {
                TextField("", text: $query, prompt: Text("Tìm nhãn dán…").foregroundStyle(tokens.muted))
                    .textFieldStyle(.plain).textStyle(.list)
                    .onSubmit { model.searchStickers(query) }
                    .padding(.horizontal, 10).frame(height: 32)
                    .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 8))
                ComposerSymbolButton(symbol: "face.smiling", title: "Biểu tượng cảm xúc") {
                    close()
                    NSApp.orderFrontCharacterPalette(nil)
                }
            }
            ScrollView(.horizontal) {
                LazyHStack(spacing: 4) {
                    tabButton(nil) {
                        Image(systemName: "clock").font(.system(size: 14)).foregroundStyle(tokens.secondary)
                    }
                    ForEach(library.packs) { pack in
                        tabButton(pack.id) {
                            MediaImage(key: MediaKey(thread: "pack", message: "\(pack.id)", variant: .thumb),
                                       model: model, maxPixel: 64) { Color.clear }
                                .aspectRatio(contentMode: .fit)
                        }
                        .help(pack.name)
                    }
                }
            }
            .scrollIndicators(.never)
            .frame(height: 36)
            Rectangle().fill(tokens.border).frame(height: 1)
            ScrollView {
                let stickers = shown
                if stickers.isEmpty {
                    Text(emptyText).textStyle(.caption).foregroundStyle(tokens.muted)
                        .frame(maxWidth: .infinity).padding(.top, 40)
                }
                LazyVGrid(columns: Array(repeating: GridItem(.fixed(72), spacing: 6), count: 4), spacing: 6) {
                    ForEach(stickers, id: \.self) { item in
                        Button {
                            model.sendSticker(item)
                            close()
                        } label: {
                            MediaImage(key: item.mediaKey, model: model, maxPixel: 160) {
                                RoundedRectangle(cornerRadius: 8).fill(tokens.bubbleIn)
                            }
                            .aspectRatio(contentMode: .fit)
                            .frame(width: 72, height: 72)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).interactivePointer()
                        .accessibilityLabel(item.label ?? "Nhãn dán")
                    }
                }
            }
        }
        .padding(12)
        .frame(width: 340, height: 400)
        .onAppear { model.loadStickerStore() }
        .onChange(of: query) { _, text in if text.isEmpty { library.results = [] } }
    }

    private var shown: [StickerItem] {
        if !query.isEmpty { return library.results }
        guard let tab else { return library.recent }
        return library.items[tab] ?? []
    }

    private var emptyText: String {
        if !query.isEmpty { return "Nhấn Return để tìm nhãn dán." }
        return tab == nil ? "Nhãn dán bạn gửi sẽ hiện ở đây." : "Đang tải…"
    }

    private func tabButton<Label: View>(_ id: UInt64?, @ViewBuilder label: () -> Label) -> some View {
        Button {
            tab = id
            query = ""
            if let id, let pack = library.packs.first(where: { $0.id == id }) { model.loadPack(pack) }
        } label: {
            label()
                .frame(width: 28, height: 28)
                .padding(4)
                .background(tab == id ? tokens.menuHover : .clear, in: RoundedRectangle(cornerRadius: 8))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain).interactivePointer()
    }
}

/// A voice message: play / pause, progress, and length once known.
struct VoiceBubble: View {
    let thread: String
    let message: Message
    let model: ChatModel
    @Environment(\.tokens) private var tokens

    var body: some View {
        let key = MediaKey(thread: thread, message: message.id, variant: .full)
        let voice = model.voice
        let current = voice.playing == key
        let loading = model.videosLoading.contains(key)
        let outgoing = message.isOutgoing
        HStack(spacing: 10) {
            Button { model.toggleVoice(thread: thread, message: message.id) } label: {
                ZStack {
                    Circle().fill(outgoing ? tokens.bubbleOutText.opacity(0.18) : tokens.elevated)
                    if loading {
                        ProgressView().controlSize(.small)
                    } else {
                        Image(systemName: current && !voice.paused ? "pause.fill" : "play.fill")
                            .font(.system(size: 13))
                    }
                }
                .frame(width: 32, height: 32)
            }
            .buttonStyle(.plain).interactivePointer()
            .accessibilityLabel(current && !voice.paused ? "Tạm dừng" : "Phát tin nhắn thoại")
            GeometryReader { geometry in
                ZStack(alignment: .leading) {
                    Capsule().fill((outgoing ? tokens.bubbleOutText : tokens.text).opacity(0.18))
                    Capsule().fill(outgoing ? tokens.bubbleOutText : tokens.text)
                        .frame(width: geometry.size.width * (current ? voice.progress : 0))
                }
            }
            .frame(width: 120, height: 4)
            Text(current ? Self.clock(voice.duration * voice.progress) : "Tin nhắn thoại")
                .textStyle(.caption).monospacedDigit()
        }
        .foregroundStyle(outgoing ? tokens.bubbleOutText : tokens.bubbleInText)
        .padding(.horizontal, 10).padding(.vertical, 8)
        .background(outgoing ? tokens.bubbleOut : tokens.bubbleIn, in: RoundedRectangle(cornerRadius: 16))
    }

    static func clock(_ seconds: TimeInterval) -> String {
        let total = Int(seconds.rounded())
        return String(format: "%d:%02d", total / 60, total % 60)
    }
}

/// Shown in place of the composer while recording.
struct RecordingBar: View {
    let model: ChatModel
    @Environment(\.tokens) private var tokens

    var body: some View {
        HStack(spacing: 10) {
            Circle().fill(tokens.danger).frame(width: 10, height: 10)
            TimelineView(.periodic(from: .now, by: 0.5)) { context in
                let since = model.voice.recordingSince ?? context.date
                Text("Đang ghi âm  \(VoiceBubble.clock(context.date.timeIntervalSince(since)))")
                    .textStyle(.message).monospacedDigit().foregroundStyle(tokens.text)
            }
            Spacer()
            SettingsButton(title: "Huỷ") { model.finishRecording(send: false) }
                .keyboardShortcut(.cancelAction)
            IconButton(icon: .send, title: "Gửi tin nhắn thoại", size: 32, radius: 16, variant: .primary) {
                model.finishRecording(send: true)
            }
            .keyboardShortcut(.return, modifiers: [])
        }
        .frame(minHeight: 32)
    }
}

/// A shared link: preview image, title, description and site; opens in the browser.
struct LinkCard: View {
    let thread: String
    let message: Message
    let link: LinkInfo
    let model: ChatModel
    @Environment(\.tokens) private var tokens

    var body: some View {
        Button { model.openLink(link) } label: {
            VStack(alignment: .leading, spacing: 0) {
                if message.media?.hasThumb == true {
                    MediaImage(key: MediaKey(thread: thread, message: message.id, variant: .thumb),
                               model: model, maxPixel: 640) { Rectangle().fill(tokens.border) }
                        .aspectRatio(contentMode: .fill)
                        .frame(width: 300, height: 156)
                        .clipped()
                }
                HStack(alignment: .top, spacing: 12) {
                    // Without a preview image, a blue globe says "web page" at a glance.
                    if message.media?.hasThumb != true {
                        CardGlyph(symbol: "globe", tint: tokens.link)
                    }
                    VStack(alignment: .leading, spacing: 4) {
                        if let title = link.title {
                            Text(title).textStyle(TextStyle.message.weight(.medium)).foregroundStyle(tokens.text)
                                .lineLimit(2)
                        }
                        if let description = link.description, !description.isEmpty {
                            Text(description).textStyle(.caption).foregroundStyle(tokens.secondary).lineLimit(2)
                        }
                        if let domain = link.domain {
                            // The site, in link colour: the one thing on the card that says
                            // "this opens elsewhere".
                            Label(domain, systemImage: "link")
                                .labelStyle(.titleAndIcon)
                                .font(TextStyle.caption.weight(.medium).font)
                                .foregroundStyle(tokens.link)
                                .padding(.top, 2)
                        }
                    }
                }
                .multilineTextAlignment(.leading)
                .padding(12)
                .frame(width: 300, alignment: .leading)
            }
            .messageCard()
            .contentShape(RoundedRectangle(cornerRadius: 16, style: .continuous))
        }
        .buttonStyle(.plain).interactivePointer()
        .help(link.url)
        .accessibilityLabel(link.title ?? link.url)
        .accessibilityHint("Mở liên kết trong trình duyệt")
    }
}

/// A message's translation under its bubble.
struct TranslationNote: View {
    let text: String
    @Environment(\.tokens) private var tokens

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text("Bản dịch").textStyle(TextStyle.caption.weight(.medium)).foregroundStyle(tokens.muted)
            Text(text).textStyle(.message).foregroundStyle(tokens.secondary).textSelection(.enabled)
        }
        .padding(.horizontal, 12)
        .frame(maxWidth: 520, alignment: .leading)
    }
}

/// egui's "Tìm theo số điện thoại": look a number up, then message or befriend.
struct NewChatSheet: View {
    @Bindable var model: ChatModel
    @Environment(\.tokens) private var tokens
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text("Tìm theo số điện thoại").textStyle(TextStyle.list.weight(.semibold))
                Spacer()
                IconButton(icon: .crossSmall, title: "Đóng", glyph: 24) { model.finder.open = false }
                    .keyboardShortcut(.cancelAction)
            }
            HStack(spacing: 8) {
                TextField("", text: $model.finder.phone, prompt: Text("Số điện thoại").foregroundStyle(tokens.muted))
                    .textFieldStyle(.plain).textStyle(.list)
                    .focused($focused)
                    .onSubmit(model.lookupPhone)
                    .padding(.horizontal, 12).frame(height: 36)
                    .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 8))
                SettingsButton(title: "Tìm", action: model.lookupPhone)
            }
            if model.finder.loading {
                ProgressView().controlSize(.small).frame(maxWidth: .infinity)
            } else if let error = model.finder.error {
                Text(error).textStyle(.list).foregroundStyle(tokens.danger)
            } else if let user = model.finder.user {
                HStack(spacing: 12) {
                    Avatar(name: user.name, size: 44)
                    VStack(alignment: .leading, spacing: 0) {
                        Text(user.name).textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.text)
                        if let phone = user.phone {
                            Text(phone).textStyle(.caption).foregroundStyle(tokens.muted)
                        }
                    }
                    Spacer()
                }
                HStack(spacing: 8) {
                    PillButton(title: "Nhắn tin", prominent: true) { model.openUser(user) }
                    switch user.friendship {
                    case "stranger", "unknown", nil:
                        PillButton(title: "Kết bạn") { model.befriend(user) }
                    case "incoming":
                        PillButton(title: "Đồng ý kết bạn") { model.befriend(user) }
                        SettingsButton(title: "Từ chối", danger: true) { model.rejectFriend(user) }
                    case "requested":
                        Text("Đã gửi lời mời").textStyle(.caption).foregroundStyle(tokens.muted)
                        SettingsButton(title: "Huỷ lời mời") { model.undoFriend(user) }
                    default:
                        EmptyView()
                    }
                }
            }
            Spacer(minLength: 0)
        }
        .padding(20)
        .frame(width: 380, height: 260)
        .background(tokens.elevated)
        .onAppear { focused = true }
    }
}

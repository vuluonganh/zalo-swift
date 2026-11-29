import AppKit
import AVFoundation
import Observation
import QuickLook
import SwiftUI
import UniformTypeIdentifiers

nonisolated struct AvatarTile: Decodable, Sendable {
    let name: String
    let key: String?
}

nonisolated struct Chat: Decodable, Identifiable, Sendable {
    let id: String
    let name: String
    let messages: [Message]
    let preview: String?
    let time: String?
    let lastTs: Int64?
    let isGroup: Bool?
    let hasAvatar: Bool?
    let avatarKey: String?
    let avatarTiles: [AvatarTile]?
    let unread: Int?
    let pinned: Bool?
    let muted: Bool?
    let memberCount: Int?
    let hasOlder: Bool?
    /// Disappearing-message lifetime in seconds, when on.
    let vanish: Int?

    var lastActivity: Int64 { max(Self.millis(lastTs ?? 0), Self.millis(messages.last?.ts ?? 0)) }

    /// Zalo timestamps are milliseconds; older rows may be seconds.
    private static func millis(_ ts: Int64) -> Int64 { ts > 0 && ts < 100_000_000_000 ? ts * 1000 : ts }

    /// Active in the last 30 days, or something that keeps it on top: pinned or unread.
    var isRecent: Bool {
        let cutoff = Int64(Date().addingTimeInterval(-30 * 86_400).timeIntervalSince1970 * 1000)
        return pinned == true || (unread ?? 0) > 0 || lastActivity >= cutoff
    }

    var isConversation: Bool {
        pinned == true || (unread ?? 0) > 0 || lastActivity > 0 || !messages.isEmpty
            || !(preview ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }
}

nonisolated struct Message: Decodable, Identifiable, Sendable {
    let id: String
    let sender: String
    let text: String
    let time: String
    let ts: Int64
    let isOutgoing: Bool
    let linkTitle: String?
    let canPreview: Bool?
    let rowId: String?
    let media: MediaInfo?
    let senderName: String?
    let reply: ReplyInfo?
    let reactions: [ReactionInfo]?
    let edited: Bool?
    let recalled: Bool?
    /// Outgoing only: "sending", "sent", "read" or "failed".
    let delivery: String?
    let translation: String?
    let pinned: Bool?
    let poll: PollRef?
    let saved: Bool?

    var displayId: String { rowId ?? id }
}

struct Backend: Sendable {
    let executable: URL
    let directory: URL

    @concurrent
    func run(_ arguments: [String], input: Data? = nil) async throws -> Data {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let process = Process()
        let output = Pipe()
        let commands = Pipe()
        process.executableURL = executable
        process.currentDirectoryURL = directory
        process.arguments = arguments
        process.standardOutput = output
        process.standardInput = commands
        try process.run()
        if let input { try commands.fileHandleForWriting.write(contentsOf: input) }
        try commands.fileHandleForWriting.close()
        let result = try output.fileHandleForReading.readToEnd() ?? Data()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else { throw CocoaError(.fileReadUnknown) }
        return result
    }

    func chats() async throws -> [Chat] {
        let data = try await run(["snapshot"])
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode([Chat].self, from: data)
    }
}

struct CallViewState {
    let id = UUID()
    var name: String
    /// The conversation called from here, for inviting group members.
    var threadId: String? = nil
    var video: Bool
    var phase: Phase
    var microphone = true
    var camera = false
    var speaker = true
    /// When the call connected, for the running timer.
    var connectedAt: Date? = nil
    /// When the call entered `.ending`, so the bar gets its full wind-down however it ended.
    var endingAt: Date? = nil

    enum Phase {
        case incoming, connecting, ringing, connected, ending
    }
}

@MainActor @Observable
final class ChatModel {
    let backend: Backend
    let demo: Bool
    @ObservationIgnored private var connection: LiveConnection?
    @ObservationIgnored private var connecting = false
    @ObservationIgnored var pendingSend: (id: String, draft: String)?
    var signedIn = false
    var userName = ""
    var loginStatus = "Đang kết nối…"
    var offline = false
    var qrImage: NSImage?
    var canRefreshQR = false
    var unavailable = false
    var videoAvailable = false
    var call: CallViewState?
    var remoteFrame: NSImage?
    var documentPreview: String?
    var savedFile: URL?
    var chats: [Chat] = []
    var selectedID: String?
    var drafts: [String: String] = [:]
    var search = ""
    var preview: URL?
    var error: String?
    var sending = false
    var loaded = false
    /// Cached image files, by message and variant.
    var mediaPaths: [MediaKey: URL] = [:]
    var mediaFailed: Set<MediaKey> = []
    @ObservationIgnored var mediaPending: Set<MediaKey> = []
    /// Videos being downloaded for playback (variant `.full`).
    var videosLoading: Set<MediaKey> = []
    var viewer: ViewerState?
    /// Files waiting in each conversation's composer.
    var staged: [String: [URL]] = [:]
    /// The staged file shown in the attachment preview, while it is open.
    var stagedPreview: URL?
    /// Files being uploaded, per conversation.
    var uploading: [String: Int] = [:]
    @ObservationIgnored var pendingCopy: MediaKey?
    /// The message the composer replies to or edits, per conversation.
    var composing: [String: ComposeMode] = [:]
    /// Who is typing, per conversation, until when.
    var typing: [String: (name: String, until: Date)] = [:]
    var loadingOlder: Set<String> = []
    /// Conversations whose history is being fetched for the first time.
    var loadingHistory: Set<String> = []
    @ObservationIgnored var historyRequested: Set<String> = []
    var noOlder: Set<String> = []
    var forwarding: (thread: String, message: Message)?
    var toast: String?
    @ObservationIgnored var lastTypingSent: Date = .distantPast
    let stickers = StickerLibrary()
    let voice = VoiceCenter()
    var finder = PhoneFinder()
    @ObservationIgnored var notifier = Notifier()
    var members: [String: [Member]] = [:]
    var profile: Profile?
    var polls: [String: PollDetail] = [:]
    var infoOpen = false
    /// Phone or history sync in progress: 0…1 and what the worker says it is doing.
    var sync: (kind: SyncKind, progress: Double, status: String)?
    /// A message the transcript should scroll to (by display id).
    var jumpTarget: String?
    /// The call screen shrunk to a floating pill.
    var callMinimized = false
    var lock: LockState?
    var locked = false
    var lockMessage: String?
    @ObservationIgnored var lockChecked = false
    @ObservationIgnored var lastActivity = Date()
    var accounts: [SavedAccount] = []
    var confirmDelete: Chat?
    var addingAccount = false
    var settingsRequestedClose = false
    var stickerSuggestions: [StickerItem] = []
    var composingLink: LinkInfo?
    @ObservationIgnored var requestedLink: String?
    @ObservationIgnored var draftTask: Task<Void, Never>?
    var savedItems: [SavedEntry] = []
    var reminders: [ReminderEntry] = []
    var timeline: [TimelinePost] = []
    var toolsOpen = false
    var notes: [String: String] = [:]
    var stats: [String: ChatStats] = [:]
    var devices: Devices?
    var inviting: Chat?

    init(backend: Backend, demo: Bool) {
        self.backend = backend
        self.demo = demo
        self.signedIn = demo
    }

    var selected: Chat? { chats.first { $0.id == selectedID } }

    var draft: String {
        get { selectedID.flatMap { drafts[$0] } ?? "" }
        set { if let selectedID { drafts[selectedID] = newValue } }
    }

    func load(benchmark: Bool) async {
        if !demo {
            await connect()
            return
        }
        guard !loaded else { return }
        loaded = true
        do {
            if !benchmark { _ = try await backend.run(["seed"]) }
            chats = try await backend.chats()
            selectedID = chats.first?.id
            previewDemoCall()
        } catch {
            if benchmark { print("Fixture load failed: \(error)") }
            self.error = "Không thể mở lịch sử mẫu."
        }
    }

    func send() async {
        if let selectedID, !(staged[selectedID] ?? []).isEmpty {
            sendStaged()
            return
        }
        guard let selectedID, !sending else { return }
        if let mode = composing[selectedID], sendComposed(mode) { return }
        let original = draft
        let text = original.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        sending = true
        if !demo {
            pendingSend = (selectedID, original)
            if !sendCommand(LiveCommand(action: "send", threadId: selectedID, text: text)) {
                pendingSend = nil
                sending = false
            }
            return
        }
        defer { sending = false }
        do {
            let id = UUID().uuidString
            let input = try JSONEncoder().encode([selectedID, id, text])
            _ = try await backend.run(["send"], input: input)
            chats = try await backend.chats()
            if drafts[selectedID] == original { drafts[selectedID] = "" }
        } catch {
            self.error = "Không thể lưu tin nhắn mẫu."
        }
    }

    private func connect() async {
        guard !connecting else { return }
        connecting = true
        defer { connecting = false }
        unavailable = false
        loginStatus = "Đang kết nối…"
        do {
            let live = try await LiveConnection.open(executable: backend.executable, directory: backend.directory)
            connection = live
            // Before anything is shown: a locked app must not flash its conversations.
            refreshLock()
            defer {
                live.close()
                connection = nil
            }
            try await withTaskCancellationHandler {
                for try await line in live.output.bytes.lines {
                    if let event = try await LiveConnection.decode(line) {
                        apply(event)
                    }
                }
            } onCancel: {
                live.close()
            }
        } catch {
            if Task.isCancelled { return }
        }
        if !Task.isCancelled {
            clearSession()
            if !unavailable { loginStatus = "Mất kết nối với tiến trình Zalo." }
            unavailable = true
        }
    }

    @discardableResult
    func sendCommand(_ command: LiveCommand) -> Bool {
        guard let connection else {
            error = "Chưa kết nối với tiến trình Zalo."
            return false
        }
        connection.send(command) { [weak self] in
            Task { @MainActor in
                guard let self, self.connection?.process === connection.process else { return }
                if command.action == "send" {
                    self.sending = false
                    self.pendingSend = nil
                }
                if command.action == "call" || command.action == "answer" || command.action == "end_call" {
                    self.call = nil
                    self.remoteFrame = nil
                }
                if command.action == "sync_phone" || command.action == "sync_history" { self.sync = nil }
                self.error = "Không thể gửi thao tác. Vui lòng thử lại."
            }
        }
        return true
    }

    func requestQR() {
        if unavailable {
            Task { await connect() }
        } else if sendCommand(LiveCommand(action: "request_qr")) {
            qrImage = nil
            canRefreshQR = false
            loginStatus = "Đang tạo mã QR…"
        }
    }

    private func clearSession() {
        signedIn = false
        userName = ""
        offline = false
        loaded = false
        qrImage = nil
        canRefreshQR = false
        chats = []
        selectedID = nil
        drafts = [:]
        pendingSend = nil
        sending = false
        call = nil
        remoteFrame = nil
        preview = nil
        documentPreview = nil
        savedFile = nil
        mediaPaths = [:]
        mediaFailed = []
        mediaPending = []
        videosLoading = []
        viewer = nil
        staged = [:]
        stagedPreview = nil
        uploading = [:]
        pendingCopy = nil
        composing = [:]
        typing = [:]
        loadingOlder = []
        loadingHistory = []
        historyRequested = []
        noOlder = []
        forwarding = nil
        sync = nil
    }

    private func apply(_ event: LiveEvent) {
        switch event.event {
        case "qr":
            qrImage = decodeImage(event.image)
            loginStatus = "Mở Zalo trên điện thoại và quét mã này."
            canRefreshQR = true
        case "qr_scanned":
            loginStatus = "Xác nhận đăng nhập trên điện thoại."
        case "login_failed":
            qrImage = nil
            loginStatus = "Mã QR hết hạn hoặc không tải được. Vui lòng thử lại."
            canRefreshQR = true
        case "signed_in":
            if event.state == "account_switched" { sync = nil }
            signedIn = true
            addingAccount = false
            notifier.start { [weak self] thread in self?.selectedID = thread }
            refreshLock()
            loadAccounts()
            restoreDrafts()
            if let proxy = UserDefaults.standard.string(forKey: "proxy"), !proxy.isEmpty {
                var command = LiveCommand(action: "set_proxy")
                command.url = proxy
                sendCommand(command)
            }
            offline = false
            if let name = event.name, !name.isEmpty { userName = name }
            videoAvailable = event.videoAvailable ?? false
            qrImage = nil
        case "signed_out":
            clearSession()
            addingAccount = event.state == "adding"
            loginStatus = "Đang tạo mã QR…"
            canRefreshQR = true
        case "profile_busy":
            loginStatus = "Hồ sơ này đang mở trong một cửa sổ Zalo khác."
            unavailable = true
        case "threads":
            guard signedIn else { return }
            loaded = true
            offline = false
            var current = Dictionary(chats.map { ($0.id, $0) }, uniquingKeysWith: { _, latest in latest })
            for removed in event.removed ?? [] { current.removeValue(forKey: removed) }
            for chat in event.chats ?? [] { current[chat.id] = chat }
            chats = current.values.sorted {
                ($0.pinned ?? false) != ($1.pinned ?? false) ? ($0.pinned ?? false) :
                $0.lastActivity == $1.lastActivity
                    ? $0.name.localizedStandardCompare($1.name) == .orderedAscending
                    : $0.lastActivity > $1.lastActivity
            }
            if selected == nil {
                selectedID = chats.first(where: \.isConversation)?.id
                if let selectedID { openThread(selectedID) }
            }
            for chat in event.chats ?? [] where !chat.messages.isEmpty { loadingHistory.remove(chat.id) }
            markSelectedReadIfActive()
            notifier.update(chats: event.chats ?? [], all: chats, selected: selectedID,
                            masked: locked && lock?.hideNotifications == true)
        case "typing":
            guard let thread = event.threadId else { return }
            if event.state == "typing", let name = event.name {
                typing[thread] = (name, Date().addingTimeInterval(6))
            } else {
                typing[thread] = nil
            }
        case "history_loaded":
            if let thread = event.threadId {
                loadingOlder.remove(thread)
                loadingHistory.remove(thread)
                if event.code == 0 { noOlder.insert(thread) }
            }
        case "sticker_store":
            stickers.packs = event.packs ?? []
        case "sticker_pack":
            if let id = event.cateId { stickers.items[id] = event.items ?? [] }
        case "sticker_search":
            stickers.results = event.items ?? []
        case "phone_result":
            finder.loading = false
            finder.user = event.user
            finder.error = nil
        case "phone_failed":
            finder.loading = false
            finder.user = nil
            finder.error = event.text ?? "Không tìm thấy tài khoản với số này."
        case "friend_status":
            if let state = event.state, finder.user?.userId == event.threadId {
                finder.user?.friendship = state
            }
        case "opened":
            if let thread = event.threadId {
                selectedID = thread
                finder = PhoneFinder()
            }
        case "lock_status":
            lock = event.lock
            lockMessage = nil
            if !lockChecked {
                lockChecked = true
                if event.lock?.enabled == true { locked = true }
            }
        case "lock_result":
            switch event.state {
            case "unlocked":
                locked = false
                lockMessage = nil
                lastActivity = Date()
            case "wrong":
                lockMessage = "Sai mật mã. Còn \(event.code ?? 0) lần thử."
            case "locked_out":
                lockMessage = "Nhập sai quá nhiều lần. Thử lại sau \(event.code ?? 30) giây."
            default: break
            }
        case "sticker_suggestions":
            stickerSuggestions = draft.trimmingCharacters(in: .whitespaces) == event.text ? (event.items ?? []) : []
        case "link_preview":
            if let link = event.link, link.url == requestedLink { composingLink = link }
        case "saved":
            savedItems = event.savedItems ?? []
        case "reminders":
            reminders = event.reminders ?? []
        case "reminder_due":
            for reminder in event.reminders ?? [] {
                notifier.remind(title: "Nhắc tin nhắn · \(reminder.threadName ?? "Zalo")", body: reminder.text,
                                thread: reminder.threadId)
                toast = "Nhắc: \(reminder.text)"
            }
            sendCommand(LiveCommand(action: "list_reminders"))
        case "timeline":
            timeline = event.posts ?? []
        case "note":
            if let thread = event.threadId { notes[thread] = event.text ?? "" }
        case "note_saved":
            toast = "Đã lưu ghi chú."
        case "stats":
            if let thread = event.threadId, let value = event.stats { stats[thread] = value }
        case "devices":
            devices = event.devices
        case "accounts":
            accounts = event.accounts ?? []
        case "proxy":
            toast = (event.text ?? "").isEmpty ? "Đã tắt proxy." : "Đã áp dụng proxy."
        case "members":
            if let thread = event.threadId { members[thread] = event.members ?? [] }
        case "profile":
            profile = event.profile
        case "poll":
            if let poll = event.poll { polls[poll.id] = poll }
        case "poll_voted":
            if let id = event.threadId, let options = event.options { polls[id]?.options = options }
        case "poll_failed":
            break
        case "sync_progress":
            guard let current = sync, event.state == current.kind.rawValue else { return }
            sync = (current.kind, max(current.progress, event.progress ?? 0), event.text ?? "Đang đồng bộ…")
        case "sync_finished":
            guard let current = sync, event.state == current.kind.rawValue else { return }
            sync = nil
            let count = event.code ?? 0
            if event.cancelled == true {
                toast = "Đã dừng đồng bộ. Đã lưu thêm \(count) tin nhắn."
            } else if let text = event.text, !text.isEmpty {
                error = count > 0 ? "Đã lưu thêm \(count) tin nhắn. \(text)" : text
            } else {
                toast = count > 0 ? "Đã đồng bộ \(count) tin nhắn." : "Đồng bộ xong. Không có tin nhắn mới."
            }
        case "forwarded":
            toast = "Đã chuyển tiếp tin nhắn."
        case "forward_failed":
            error = "Không chuyển tiếp được tin nhắn."
        case "action_failed":
            error = event.text ?? "Không thực hiện được thao tác này."
        case "refresh_finished":
            loaded = true
        case "offline":
            offline = true
        case "send_failed" where pendingSend?.id != event.threadId:
            // A file upload failed (text sends match `pendingSend`).
            if let thread = event.threadId, let count = uploading[thread], count > 0 {
                uploading[thread] = count > 1 ? count - 1 : nil
                error = "Không gửi được tập tin. Vui lòng thử lại."
            } else {
                error = "Không gửi được tin nhắn. Vui lòng thử lại."
            }
        case "attachment_sent":
            if let thread = event.threadId, let count = uploading[thread] {
                uploading[thread] = count > 1 ? count - 1 : nil
            }
        case "media", "media_failed":
            guard let thread = event.threadId, let message = event.messageId,
                  let variant = event.variant.flatMap(MediaVariant.init(rawValue:)) else { return }
            mediaArrived(MediaKey(thread: thread, message: message, variant: variant),
                         path: event.event == "media" ? event.path : nil)
        case "video_ready", "video_failed":
            guard let thread = event.threadId, let message = event.messageId else { return }
            let key = MediaKey(thread: thread, message: message, variant: .full)
            videosLoading.remove(key)
            if event.event == "video_ready", let path = event.path, voice.waiting == key {
                voice.play(URL(fileURLWithPath: path), key: key)
            } else if event.event == "video_ready", let path = event.path {
                preview = URL(fileURLWithPath: path)
            } else {
                error = "Không tải được video."
            }
        case "sent", "send_failed":
            guard let pendingSend, event.threadId == pendingSend.id else { return }
            if event.event == "sent" {
                if drafts[pendingSend.id] == pendingSend.draft { drafts[pendingSend.id] = "" }
                composing[pendingSend.id] = nil
            } else {
                error = "Không gửi được tin nhắn. Vui lòng thử lại."
            }
            self.pendingSend = nil
            sending = false
        case "incoming_call":
            guard signedIn else { return }
            remoteFrame = nil
            call = CallViewState(name: event.name ?? "Cuộc gọi đến", threadId: event.threadId,
                                 video: event.video ?? false, phase: .incoming)
            callMinimized = false
            NSApp.requestUserAttention(.criticalRequest)
        case "call_state":
            switch event.state {
            case "free": finishCall()
            case "connected", "incall":
                markCallConnected()
            case "calling", "ringing":
                if call?.phase == .connecting { call?.phase = .ringing }
            default: break
            }
        case "call_frame":
            if call != nil { remoteFrame = decodeImage(event.image) }
        case "call_failed":
            call = nil
            remoteFrame = nil
            error = event.code.map { "Không thể thực hiện cuộc gọi (mã \($0))." } ?? "Không thể thực hiện cuộc gọi."
        case "preview":
            documentPreview = event.text
        case "preview_failed":
            error = "Không xem trước được tập tin này."
        case "downloaded":
            savedFile = event.path.map { URL(fileURLWithPath: $0) }
        case "download_failed":
            error = "Không thể tải tập tin."
        default: break
        }
    }

    private func decodeImage(_ encoded: String?) -> NSImage? {
        guard let encoded, let data = Data(base64Encoded: encoded) else { return nil }
        return NSImage(data: data)
    }

    func startCall(chat: Chat, video: Bool) async {
        if demo {
            simulateCall(chat: chat, video: video)
            return
        }
        guard call == nil, signedIn else { return }
        if video && !videoAvailable {
            error = "Cần FFmpeg để thực hiện cuộc gọi video."
            return
        }
        guard await requestCapture(.audio) else {
            error = "Hãy cho phép Zalo dùng micrô trong Cài đặt hệ thống."
            return
        }
        if video, !(await requestCapture(.video)) {
            error = "Hãy cho phép Zalo dùng camera trong Cài đặt hệ thống."
            return
        }
        guard call == nil, signedIn, selectedID == chat.id else { return }
        remoteFrame = nil
        callMinimized = true
        call = CallViewState(name: chat.name, threadId: chat.id, video: video, phase: .connecting, camera: video)
        if !sendCommand(LiveCommand(action: "call", threadId: chat.id, video: video)) { call = nil }
    }

    func answerCall(accept: Bool) async {
        guard let incoming = call, incoming.phase == .incoming else { return }
        if demo {
            if accept {
                markCallConnected()
                if incoming.video { remoteFrame = NSImage(contentsOf: attachmentURL("demo-photo-0.png")) }
            } else {
                endCall()
            }
            return
        }
        if accept, !(await requestCapture(.audio)) {
            error = "Hãy cho phép Zalo dùng micrô để nhận cuộc gọi."
            return
        }
        guard call?.id == incoming.id, call?.phase == .incoming else { return }
        call?.phase = accept ? .connecting : .ending
        if !accept { call?.endingAt = Date() }
        if !sendCommand(LiveCommand(action: "answer", accept: accept)) {
            call?.phase = .incoming
        }
    }

    func markCallConnected() {
        guard var active = call, active.phase != .ending, active.connectedAt == nil else { return }
        active.connectedAt = Date()
        active.phase = .connected
        call = active
    }

    func endCall() {
        guard let active = call, active.phase != .ending else { return }
        if demo { finishCall(); return }
        if sendCommand(LiveCommand(action: "end_call")) {
            call?.phase = .ending
            call?.endingAt = Date()
        } else {
            call = nil
            remoteFrame = nil
        }
    }

    /// How long a finished call stays in `.ending`: long enough for the bar's controls to
    /// wind down one after another before the bar itself goes.
    static let callWindDown: Double = 0.32

    /// Ends the call on screen. The call holds in `.ending` for the wind-down, counted from
    /// when it started ending, then clears.
    func finishCall() {
        guard var active = call else { return }
        if active.phase != .ending || active.endingAt == nil {
            active.phase = .ending
            active.endingAt = active.endingAt ?? Date()
            call = active
        }
        let wait = max(0, Self.callWindDown - Date().timeIntervalSince(active.endingAt ?? Date()))
        let id = active.id
        Task {
            try? await Task.sleep(for: .seconds(wait))
            guard call?.id == id else { return }
            call = nil
            remoteFrame = nil
        }
    }

    func toggleMedia(camera: Bool) async {
        guard let active = call, active.phase == .connected,
              !camera || active.video && (videoAvailable || demo) else { return }
        if demo {
            if camera { call?.camera.toggle() } else { call?.microphone.toggle() }
            return
        }
        if camera, !active.camera, !(await requestCapture(.video)) {
            error = "Hãy cho phép Zalo dùng camera trong Cài đặt hệ thống."
            return
        }
        guard var current = call, current.id == active.id, current.phase == .connected else { return }
        if camera, current.camera != active.camera { return }
        if camera { current.camera.toggle() } else { current.microphone.toggle() }
        if sendCommand(LiveCommand(action: "media", microphone: current.microphone, camera: current.camera)) {
            call = current
        }
    }

    func toggleCallSpeaker() {
        guard let active = call, active.phase == .connected else { return }
        let enabled = !active.speaker
        if demo || sendCommand(LiveCommand(action: "call_playback", enabled: enabled)) {
            call?.speaker = enabled
        }
    }

    private func requestCapture(_ type: AVMediaType) async -> Bool {
        switch AVCaptureDevice.authorizationStatus(for: type) {
        case .authorized: true
        case .notDetermined: await AVCaptureDevice.requestAccess(for: type)
        default: false
        }
    }

    func attachmentURL(_ name: String) -> URL {
        backend.directory.appendingPathComponent(URL(fileURLWithPath: name).lastPathComponent)
    }

    func previewAttachment(_ name: String, thread: String, message: String) {
        if demo { preview = attachmentURL(name) }
        else { sendCommand(LiveCommand(action: "preview", threadId: thread, messageId: message)) }
    }

    func download(_ name: String, thread: String, message: String) {
        if !demo {
            sendCommand(LiveCommand(action: "download", threadId: thread, messageId: message))
            return
        }
        let panel = NSSavePanel()
        panel.nameFieldStringValue = name
        panel.begin { result in
            guard result == .OK, let url = panel.url else { return }
            Task {
                do { _ = try await self.backend.run(["download", name, url.path]) }
                catch { self.error = "Không thể lưu tập tin." }
            }
        }
    }

    func pickPreview() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = false
        panel.begin { result in
            if result == .OK { self.preview = panel.url }
        }
    }
}

/// A small button for actions that have no designer icon yet (call controls, toasts).
private struct SymbolButton: View {
    let symbol: String
    let title: String
    var size: CGFloat = 32
    var active = false
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: size * 0.42, weight: .medium))
                .foregroundStyle(hovered || active ? tokens.text : tokens.secondary)
                .frame(width: size, height: size)
                .background(hovered || active ? tokens.iconButtonFill : .clear, in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(PressFeedback())
        .onHover { hovered = $0 }
        .help(title)
        .accessibilityLabel(title)
    }
}

/// A 36 pt text button: filled for the main action, the control surface otherwise.
struct PillButton: View {
    let title: String
    var prominent = false
    var danger = false
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Text(title).textStyle(TextStyle.list.weight(.medium))
                .foregroundStyle(prominent ? tokens.primaryText : danger ? tokens.danger : tokens.settingsText)
                .padding(.horizontal, 16)
                .frame(height: 36)
                .background {
                    if prominent {
                        Capsule().fill(hovered ? tokens.primaryHover : tokens.primary)
                    }
                }
                .modifier(OptionalControlSurface(enabled: !prominent, hovered: hovered))
                .contentShape(Capsule())
        }
        .buttonStyle(PressFeedback())
        .onHover { hovered = $0 }
    }
}

private struct OptionalControlSurface: ViewModifier {
    let enabled: Bool
    let hovered: Bool
    @Environment(\.tokens) private var tokens

    func body(content: Content) -> some View {
        if enabled {
            content.controlSurface(radius: 18, fill: hovered ? tokens.menuHover : tokens.searchFill)
        } else {
            content
        }
    }
}

/// A conversation's photo, or its initials until (or unless) one loads.
struct ChatAvatar: View {
    let chat: Chat
    let model: ChatModel
    let size: CGFloat

    var body: some View {
        Group {
            if chat.hasAvatar == true {
                photo(name: chat.name, token: chat.avatarKey ?? "", dimension: size)
            } else if let tiles = chat.avatarTiles, !tiles.isEmpty {
                if tiles.count == 1, let tile = tiles.first {
                    photo(name: tile.name, token: tile.key, dimension: size)
                } else {
                    composite(tiles)
                }
            } else {
                Avatar(name: chat.name, size: size)
            }
        }
        .frame(width: size, height: size)
        .clipShape(Circle())
        .accessibilityHidden(true)
    }

    private func composite(_ tiles: [AvatarTile]) -> some View {
        let spacing: CGFloat = size >= 44 ? 1.5 : 1
        let half = (size - spacing) / 2
        return VStack(spacing: spacing) {
            HStack(spacing: spacing) {
                tile(tiles[0], dimension: half)
                tile(tiles[1], dimension: half)
            }
            if tiles.count > 2 {
                HStack(spacing: spacing) {
                    tile(tiles[2], dimension: half)
                    if tiles.count > 3 { tile(tiles[3], dimension: half) }
                }
            }
        }
        .frame(width: size, height: size)
    }

    private func tile(_ tile: AvatarTile, dimension: CGFloat) -> some View {
        photo(name: tile.name, token: tile.key, dimension: dimension)
            .clipShape(Circle())
    }

    @ViewBuilder
    private func photo(name: String, token: String?, dimension: CGFloat) -> some View {
        if let token {
            MediaImage(key: MediaKey(thread: chat.id, message: token, variant: .avatar),
                       model: model, maxPixel: Int(dimension * 2)) {
                Avatar(name: name, size: dimension)
            }
            .aspectRatio(contentMode: .fill)
            .frame(width: dimension, height: dimension)
            .clipped()
        } else {
            Avatar(name: name, size: dimension)
        }
    }
}

/// Pin, mute, read state and hide: the conversation menu of the sidebar and the header.
struct ConversationMenu: View {
    let chat: Chat
    let model: ChatModel

    var body: some View {
        Button(model.infoOpen && model.selectedID == chat.id ? "Ẩn thông tin" : "Thông tin hội thoại") {
            if model.selectedID != chat.id { model.selectedID = chat.id; model.infoOpen = true }
            else { model.infoOpen.toggle() }
        }
        Divider()
        Button(chat.pinned == true ? "Bỏ ghim cuộc trò chuyện" : "Ghim cuộc trò chuyện") {
            model.setPinned(chat, chat.pinned != true)
        }
        Button(chat.muted == true ? "Bật thông báo" : "Tắt thông báo") {
            model.setMuted(chat, chat.muted != true)
        }
        Button((chat.unread ?? 0) > 0 ? "Đánh dấu đã đọc" : "Đánh dấu chưa đọc") {
            model.setUnread(chat, (chat.unread ?? 0) == 0)
        }
        Divider()
        Button("Ẩn cuộc trò chuyện") { model.hide(chat) }
        ConversationDangerMenu(chat: chat, model: model)
    }
}

private struct ChatRow: View {
    let chat: Chat
    let model: ChatModel
    let selected: Bool
    let hovered: Bool
    let showsDivider: Bool
    let onHoverChange: (Bool) -> Void
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @Environment(\.controlActiveState) private var windowState

    /// Like a macOS sidebar: the selected row takes the accent while the window is key,
    /// and the quieter system gray when it isn't.
    private var emphasized: Bool { selected && windowState != .inactive && tokens.emphasizesSelection }
    private var primaryInk: Color { emphasized ? tokens.onSelected : tokens.text }
    private var secondaryInk: Color { emphasized ? tokens.onSelectedSecondary : tokens.secondary }

    var body: some View {
        Button(action: action) {
            // Two 21 pt lines 4 pt apart inside 16 pt padding; the 44 pt avatar centres on them.
            HStack(alignment: .top, spacing: 16) {
                ChatAvatar(chat: chat, model: model, size: 44).padding(.top, 1)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 12) {
                        // Unread conversations get a SemiBold name and a dot (egui).
                        Text(chat.name).textStyle(TextStyle.list.weight(unread > 0 ? .semibold : .medium))
                            .foregroundStyle(primaryInk).lineLimit(1)
                        if unread > 0 {
                            Circle().fill(emphasized ? tokens.onSelected : tokens.unreadDot)
                                .frame(width: 10, height: 10)
                                .accessibilityLabel("\(unread) tin nhắn chưa đọc")
                        }
                        Spacer(minLength: 0)
                        Text(chat.messages.last?.time ?? chat.time ?? "")
                            .textStyle(.list).foregroundStyle(secondaryInk)
                    }
                    HStack(spacing: 6) {
                        previewLine.textStyle(.list).lineLimit(1)
                        Spacer(minLength: 0)
                        if chat.muted == true {
                            Image(systemName: "bell.slash").font(.system(size: 11)).foregroundStyle(secondaryInk)
                                .accessibilityLabel("Đã tắt thông báo")
                        }
                        if chat.pinned == true {
                            Image(systemName: "pin.fill").font(.system(size: 11)).foregroundStyle(secondaryInk)
                                .accessibilityLabel("Đã ghim")
                        }
                    }
                }
            }
            .padding(16)
            .frame(height: 78, alignment: .top)
            .background(emphasized ? tokens.selectedEmphasized : selected ? tokens.selected
                            : hovered ? tokens.rowHover : .clear,
                        in: RoundedRectangle(cornerRadius: 12))
            .overlay(alignment: .bottom) {
                if showsDivider {
                    Rectangle().fill(tokens.border).frame(height: 1)
                        .padding(.leading, 76).padding(.trailing, 16)
                        .allowsHitTesting(false)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover(perform: onHoverChange)
        .onDisappear { onHoverChange(false) }
        .accessibilityAddTraits(selected ? .isSelected : [])
        .contextMenu { ConversationMenu(chat: chat, model: model) }
    }

    private var unread: Int { chat.unread ?? 0 }

    /// The preview line: who sent it, a glyph for anything that isn't plain text (a photo, a
    /// call, a file…), and the text. It's one `Text`, so it truncates as a single line. A
    /// missed call or a message that failed to send is the one thing drawn in red.
    private var previewLine: Text {
        let preview = ChatPreview(chat: chat)
        let base = unread > 0 ? primaryInk : secondaryInk
        let alert = preview.alert ? (emphasized ? tokens.onSelected : tokens.danger) : base
        var line = Text("")
        if let prefix = preview.prefix { line = Text(prefix + " ").foregroundStyle(base) }
        if let symbol = preview.symbol {
            line = line + Text(Image(systemName: symbol)).font(.system(size: 11, weight: .semibold))
                .foregroundStyle(alert) + Text(" ")
        }
        return line + Text(preview.text).foregroundStyle(alert)
    }
}

/// What a conversation's last message looks like in the chat list.
struct ChatPreview {
    var prefix: String?
    var symbol: String?
    var text: String
    var alert = false

    init(symbol: String? = nil, text: String, alert: Bool = false) {
        self.symbol = symbol
        self.text = text
        self.alert = alert
    }

    init(chat: Chat) {
        guard let message = chat.messages.last else {
            // Nothing loaded yet: the server's preview, which marks media with a tag.
            let raw = chat.preview?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            self = raw.isEmpty ? ChatPreview(text: chat.isGroup == true ? "Nhóm" : "Liên hệ") : Self(tagged: raw)
            return
        }
        self.init(message: message)
        if message.isOutgoing { prefix = "Bạn:" }
        else if chat.isGroup == true, let sender = message.senderName { prefix = "\(sender):" }
    }

    init(message: Message) {
        if message.isRecalled {
            self.init(symbol: "arrow.uturn.backward", text: "Tin nhắn đã được thu hồi")
        } else if let call = message.media?.call {
            let symbol = call.video
                ? (call.incoming || call.missed ? "arrow.down.left.video" : "arrow.up.right.video")
                : (call.incoming || call.missed ? "phone.arrow.down.left" : "phone.arrow.up.right")
            self.init(symbol: symbol, text: call.missed ? "Cuộc gọi nhỡ" : call.title, alert: call.missed)
        } else if message.poll != nil {
            self.init(symbol: "chart.bar", text: message.text.isEmpty ? "Bình chọn" : message.text)
        } else if let media = message.media {
            let caption = media.caption.flatMap { $0.isEmpty ? nil : $0 }
            switch media.kind {
            case "photo": self.init(symbol: "photo", text: caption ?? "Hình ảnh")
            case "sticker": self.init(symbol: "face.smiling", text: "Nhãn dán")
            case "video": self.init(symbol: "play.rectangle", text: caption ?? "Video")
            case "voice": self.init(symbol: "waveform", text: "Tin nhắn thoại")
            case "link": self.init(symbol: "link", text: media.link?.title ?? message.text)
            default: self.init(text: message.text)
            }
        } else if let name = message.linkTitle {
            self.init(symbol: FileKind(name: name).symbol, text: name)
        } else {
            self.init(text: message.text)
        }
        // Your own message that didn't go out says so before anything else.
        if message.isOutgoing, message.delivery == "failed" {
            symbol = "exclamationmark.circle.fill"
            alert = true
        } else if message.isOutgoing, message.delivery == "sending", symbol == nil {
            symbol = "clock"
        }
    }

    /// The server's previews start with a tag such as "[Hình ảnh]"; the tag becomes a glyph.
    init(tagged raw: String) {
        let tags: [(String, String, String)] = [
            ("[Hình ảnh]", "photo", "Hình ảnh"), ("[Nhãn dán]", "face.smiling", "Nhãn dán"),
            ("[Video]", "play.rectangle", "Video"), ("[Tin nhắn thoại]", "waveform", "Tin nhắn thoại"),
            ("[Tập tin]", "doc", "Tập tin"), ("[Cuộc gọi]", "phone", "Cuộc gọi"),
            ("[Liên kết]", "link", "Liên kết"),
        ]
        for (tag, symbol, fallback) in tags where raw.hasPrefix(tag) {
            let rest = raw.dropFirst(tag.count).trimmingCharacters(in: .whitespaces)
            self.init(symbol: symbol, text: rest.isEmpty ? fallback : rest)
            return
        }
        self.init(text: raw)
    }
}

/// Shared vertical rhythm of the sidebar footer and the composer: both centre on a line
/// 38 pt above the window's bottom edge (14 bottom + 8 padding + 32 / 2).
private enum Composer {
    static let bottom: CGFloat = 14
    static let padX: CGFloat = 12
    static let padY: CGFloat = 8
    static let control: CGFloat = 32
    static let radius: CGFloat = 24
    static let centerLine: CGFloat = bottom + padY + control / 2
}

private enum SettingsPage: Hashable {
    case appearance, account, notifications, privacy, calls, connection
}

@MainActor
private struct Workspace: View {
    @Bindable var model: ChatModel
    let benchmark: Bool
    @Environment(\.colorScheme) private var scheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @AppStorage("appearance") private var appearance = "system"
    @AppStorage("theme") private var theme = AppTheme.system
    @AppStorage("appIcon") private var appIcon = AppIconChoice.automatic
    @State private var hoveredChatID: String?
    /// Whether the sidebar also lists conversations quiet for more than 30 days.
    @State private var showOlderChats = false
    /// Whether the chat list has rows hidden above or below, for its edge fades.
    @State private var listEdges = ListEdges()
    @State private var settingsOpen = false
    @State private var settingsPage = SettingsPage.appearance
    @State private var stickersOpen = false
    @AppStorage("motion") private var motion = true
    @AppStorage("motionSpeed") private var motionSpeed = 1.0
    @FocusState private var composerFocused: Bool

    private var tokens: Tokens { Tokens(dark: scheme == .dark, theme: benchmark ? .system : theme) }

    private var motionStyle: AppMotion {
        AppMotion(enabled: motion && !benchmark, speed: motionSpeed, reduced: reduceMotion)
    }

    private var callExpanded: Bool { model.call != nil && !model.callMinimized }

    var body: some View {
        Group {
            if model.signedIn {
                HStack(spacing: 0) {
                    sidebar.frame(width: 315)
                    Rectangle().fill(tokens.border).frame(width: 1)
                    Group {
                        if let chat = model.selected {
                            VStack(spacing: 0) {
                                Transcript(chat: chat, model: model, benchmark: benchmark)
                                    .id(chat.id)
                                composer
                            }
                        } else {
                            Text(model.loaded ? "Chưa có cuộc trò chuyện" : "Đang tải tin nhắn…")
                                .textStyle(.list).foregroundStyle(tokens.muted)
                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                        }
                    }
                    .overlay(alignment: .top) {
                        let compactCall = model.call?.phase == .incoming ? nil : model.call
                        // One bar in the call's own conversation; elsewhere the call gets its
                        // own bar under that conversation's name bar.
                        let callHere = compactCall != nil
                            && (model.selected == nil || compactCall?.threadId == model.selected?.id)
                        let detachedCall = callHere ? nil : compactCall
                        if model.selected != nil || compactCall != nil {
                            GeometryReader { pane in
                                VStack(spacing: 0) {
                                    ConversationBar(chat: model.selected, call: callHere ? compactCall : nil,
                                                    model: model, paneWidth: pane.size.width)
                                        .zIndex(2)
                                    ZStack {
                                        if let detachedCall {
                                            ConversationBar(chat: nil, call: detachedCall, model: model,
                                                            paneWidth: pane.size.width)
                                                .padding(.top, ConversationBar.detachedGap)
                                                // Moving between chats slides it to the other slot;
                                                // an ended call shrinks away where it is.
                                                .transition(detachedCall.phase == .ending
                                                    ? motionStyle.endedCallBarTransition
                                                    : motionStyle.callBarHandoffTransition)
                                        }
                                    }
                                    .zIndex(1)
                                    // One video preview for whichever bar holds the call, so it
                                    // glides with the bar between conversations instead of one
                                    // copy folding away while another appears.
                                    if let compactCall {
                                        CallVideoSlot(call: compactCall, model: model, paneWidth: pane.size.width)
                                    }
                                    // Pinned messages step aside while a call bar is up.
                                    if compactCall == nil, let chat = model.selected {
                                        let pinned = chat.messages.filter { $0.pinned == true }
                                        if !pinned.isEmpty {
                                            PinnedBanner(messages: pinned, jump: { model.jumpTarget = $0 }) {
                                                model.infoOpen = true
                                            }
                                            .padding(.top, 8)
                                            .transition(motionStyle.callYieldTransition)
                                        }
                                    }
                                }
                                // The whole stack moves together when the call changes slots.
                                .animation(motionStyle.callBarHandoff, value: detachedCall?.id)
                                .frame(maxWidth: .infinity)
                                .padding(.top, ConversationBar.topInset)
                            }
                        }
                    }
                    if model.infoOpen, let chat = model.selected {
                        Rectangle().fill(tokens.border).frame(width: 1)
                        InfoPanel(chat: chat, model: model) { model.jumpTarget = $0 }
                            .modifier(RevealModifier(travel: CGSize(width: 6, height: 0)))
                    }
                }
                // Like egui's full-size content view: the transcript scrolls under the
                // transparent title bar and the pill, instead of being cut at its edge.
                .ignoresSafeArea(.container, edges: .top)
                .disabled(callExpanded)
                .allowsHitTesting(!callExpanded)
                .accessibilityHidden(callExpanded)
            } else {
                loginView
            }
        }
        .foregroundStyle(tokens.text)
        .background(tokens.canvas)
        .environment(\.tokens, tokens)
        .frame(minWidth: 680, minHeight: 450)
        .preferredColorScheme(benchmark ? .light : appearance == "dark" ? .dark : appearance == "light" ? .light : nil)
        .quickLookPreview($model.preview)
        .onChange(of: appIcon, initial: true) { AppIconController.shared.apply(appIcon) }
        // The call bar keeps its size between phases, so VoiceOver hears the change instead.
        .onChange(of: model.call.map { "\($0.id)\($0.phase)" }) {
            if let call = model.call { CallStatus.announce(call) }
        }
        .overlay {
            ZStack {
                if let viewer = model.viewer, let chat = model.chats.first(where: { $0.id == viewer.thread }) {
                    PhotoViewer(state: viewer, chat: chat, model: model)
                        .transition(motionStyle.surface(scale: 0.985))
                }
            }
            .animation(motionStyle.reveal, value: model.viewer != nil)
            .environment(\.tokens, tokens)
        }
        .alert("Zalo Swift", isPresented: Binding(get: { model.error != nil }, set: { if !$0 { model.error = nil } })) {
            Button("Đóng") { model.error = nil }
        } message: { Text(model.error ?? "") }
        .overlay {
            ZStack {
                if let call = model.call, !model.callMinimized {
                    CallScreen(call: call, model: model).transition(motionStyle.callScreenTransition)
                }
            }
            .animation(motionStyle.reveal, value: callExpanded)
            .environment(\.tokens, tokens)
            .accessibilityAddTraits(callExpanded ? .isModal : [])
        }
        .sheet(isPresented: $settingsOpen) { settings.environment(\.tokens, tokens) }
        .sheet(isPresented: Binding(get: { model.documentPreview != nil }, set: { if !$0 { model.documentPreview = nil } })) {
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    Text("Xem trước tập tin").textStyle(TextStyle.list.weight(.semibold))
                    Spacer()
                    IconButton(icon: .crossSmall, title: "Đóng", glyph: 24) { model.documentPreview = nil }
                        .keyboardShortcut(.cancelAction)
                }
                ScrollView {
                    Text(model.documentPreview ?? "").textStyle(.message).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .padding(24)
            .frame(minWidth: 450, minHeight: 340)
            .foregroundStyle(tokens.text)
            .environment(\.tokens, tokens)
        }
        .onChange(of: model.call == nil) { _, ended in if ended { model.callMinimized = false } }
        .overlay(alignment: .bottomTrailing) {
            ZStack {
                if let file = model.savedFile {
                    HStack(spacing: 8) {
                        Text("Đã tải tập tin").textStyle(.message).foregroundStyle(tokens.text)
                            .padding(.leading, 8)
                        PillButton(title: "Mở thư mục") {
                            NSWorkspace.shared.activateFileViewerSelecting([file])
                            model.savedFile = nil
                        }
                        IconButton(icon: .crossSmall, title: "Đóng", glyph: 24) { model.savedFile = nil }
                    }
                    .padding(8)
                    .floatingSurface(RoundedRectangle(cornerRadius: 16))
                    .padding(20)
                    .transition(motionStyle.surface(y: 6))
                }
            }
            .animation(motionStyle.reveal, value: model.savedFile != nil)
            .environment(\.tokens, tokens)
        }
        .sheet(isPresented: Binding(get: { model.profile != nil }, set: { if !$0 { model.profile = nil } })) {
            if let profile = model.profile {
                ProfileSheet(profile: profile, model: model).environment(\.tokens, tokens)
            }
        }
        .sheet(isPresented: Binding(get: { model.stagedPreview != nil }, set: { if !$0 { model.stagedPreview = nil } })) {
            AttachmentPreview(model: model).environment(\.tokens, tokens)
        }
        .sheet(isPresented: $model.toolsOpen) {
            ToolsSheet(model: model).environment(\.tokens, tokens)
        }
        .sheet(isPresented: Binding(get: { model.inviting != nil }, set: { if !$0 { model.inviting = nil } })) {
            if let chat = model.inviting { InviteSheet(chat: chat, model: model).environment(\.tokens, tokens) }
        }
        .onChange(of: model.settingsRequestedClose) { _, close in
            if close { settingsOpen = false; model.settingsRequestedClose = false }
        }
        .sheet(isPresented: $model.finder.open) {
            NewChatSheet(model: model).environment(\.tokens, tokens)
        }
        .sheet(isPresented: Binding(get: { model.forwarding != nil }, set: { if !$0 { model.forwarding = nil } })) {
            if let forwarding = model.forwarding {
                ForwardSheet(thread: forwarding.thread, message: forwarding.message, model: model)
                    .environment(\.tokens, tokens)
            }
        }
        .overlay(alignment: .bottom) {
            ZStack {
                if let toast = model.toast {
                    Toast(text: toast).padding(.bottom, 96).transition(motionStyle.surface(y: 6))
                        .task(id: toast) {
                            do { try await Task.sleep(for: .seconds(2.5)) }
                            catch { return }
                            if model.toast == toast { model.toast = nil }
                        }
                }
            }
            .animation(motionStyle.reveal, value: model.toast != nil)
            .environment(\.tokens, tokens)
        }
        .onChange(of: model.selectedID) { _, id in
            if let id { model.openThread(id) }
            model.markSelectedReadIfActive()
            composerFocused = true
        }
        .onReceive(NotificationCenter.default.publisher(for: NSApplication.didBecomeActiveNotification)) { _ in
            model.markSelectedReadIfActive()
        }
        .overlay {
            if model.locked {
                LockScreen(model: model).environment(\.tokens, tokens)
            }
        }
        .confirmationDialog("Xoá cuộc trò chuyện \(model.confirmDelete?.name ?? "")?",
                            isPresented: Binding(get: { model.confirmDelete != nil },
                                                 set: { if !$0 { model.confirmDelete = nil } })) {
            Button("Xoá", role: .destructive) {
                if let chat = model.confirmDelete { model.deleteConversation(chat) }
            }
        } message: {
            Text("Lịch sử trò chuyện sẽ bị xoá ở phía bạn.")
        }
        .onChange(of: model.drafts) { model.persistDrafts() }
        .onReceive(NSWorkspace.shared.notificationCenter.publisher(for: NSWorkspace.willSleepNotification)) { _ in
            if model.lock?.lockOnSleep == true { model.lockNow() }
        }
        .onAppear {
            NSEvent.addLocalMonitorForEvents(matching: [.keyDown, .leftMouseDown, .scrollWheel, .mouseMoved]) { event in
                model.noteActivity()
                return event
            }
            // ⌘V with an image or files on the clipboard: stage them and open the preview,
            // wherever focus is in the conversation window (the text field would drop them).
            NSEvent.addLocalMonitorForEvents(matching: .keyDown) { event in
                let flags = event.modifierFlags.intersection(.deviceIndependentFlagsMask)
                let isPaste = flags == .command
                    && (event.charactersIgnoringModifiers?.lowercased() == "v" || event.keyCode == 9)
                // Only the main window, or the attachment preview itself, not other sheets.
                let window = event.window
                let target = window?.sheetParent == nil || model.stagedPreview != nil
                guard isPaste, target, model.signedIn, !model.locked, model.selected != nil else { return event }
                return model.pasteFromClipboard() ? nil : event
            }
        }
        .task {
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(15))
                model.checkIdle()
            }
        }
        .task { await model.load(benchmark: benchmark) }
        .environment(\.appMotion, motionStyle)
    }

    private var loginView: some View {
        VStack(spacing: 0) {
            Image(systemName: "bubble.left.and.bubble.right.fill")
                .font(.system(size: 26, weight: .medium))
                .frame(width: 60, height: 60)
                .foregroundStyle(tokens.primaryText)
                .background(tokens.primary, in: RoundedRectangle(cornerRadius: 18))
                .padding(.bottom, 20)
            Text("Đăng nhập Zalo").textStyle(.title).padding(.bottom, 4)
            Text(model.loginStatus).textStyle(.list).foregroundStyle(tokens.muted)
                .multilineTextAlignment(.center)
                .padding(.bottom, 24)
            if let qrImage = model.qrImage {
                Image(nsImage: qrImage).resizable().interpolation(.none)
                    .aspectRatio(contentMode: .fit)
                    .accessibilityLabel("Mã QR đăng nhập Zalo")
                    .padding(12)
                    .frame(width: 224, height: 224)
                    .floatingSurface(RoundedRectangle(cornerRadius: 16), fill: .white)
                    .padding(.bottom, 24)
                    .transition(motionStyle.surface(scale: 0.985))
            } else if !model.canRefreshQR && !model.unavailable {
                ProgressView().controlSize(.small).padding(24)
            }
            if model.canRefreshQR || model.unavailable {
                PillButton(title: model.unavailable ? "Kết nối lại" : "Tạo mã QR mới", prominent: true,
                           action: model.requestQR)
            }
            DisclosureGroup("Đăng nhập bằng mật khẩu") {
                PasswordLogin(model: model).padding(.top, 12)
            }
            .textStyle(.caption)
            .frame(width: 260)
            .padding(.top, 20)
            if model.addingAccount {
                SettingsButton(title: "Huỷ thêm tài khoản") { model.cancelAddAccount() }
                    .padding(.top, 16)
            }
        }
        .animation(motionStyle.reveal, value: model.qrImage != nil)
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// Conversations without a search: recent ones, plus the older ones once revealed.
    /// A search always covers every conversation.
    private var visibleChats: [Chat] {
        let search = model.search.trimmingCharacters(in: .whitespacesAndNewlines)
        return model.chats.filter { chat in
            if !search.isEmpty { return chat.name.localizedStandardContains(search) }
            guard chat.isConversation || chat.id == model.selectedID else { return false }
            return showOlderChats || chat.isRecent || chat.id == model.selectedID
        }
    }

    /// How many conversations the 30-day window hides.
    private var olderChatCount: Int {
        model.chats.filter { $0.isConversation && !$0.isRecent && $0.id != model.selectedID }.count
    }

    private var sidebar: some View {
        VStack(spacing: 0) {
            // The title row sits 4 pt under the 28 pt traffic-light band, its text aligned
            // with the rows; 16 pt below it a rule closes the 78 pt header.
            HStack {
                Text("Tin nhắn").textStyle(.title)
                Spacer()
                ComposerSymbolButton(symbol: "tray.full", title: "Tin đã lưu, hẹn giờ, lời nhắc và nhật ký") {
                    model.toolsOpen = true
                }
                ComposerSymbolButton(symbol: "square.and.pencil", title: "Tìm theo số điện thoại") {
                    model.finder.open = true
                }
            }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.leading, 16)
                .padding(.trailing, 8)
                .padding(.top, 32)
                .padding(.bottom, 16)
            Rectangle().fill(tokens.hairline).frame(height: 1)
            // The search field shares the rows' columns: the glyph centres in the 44 pt avatar
            // column and the text starts where the names do (16 + 44 + 16 pt in).
            HStack(spacing: 16) {
                Image(systemName: "magnifyingglass")
                    .font(.system(size: 15, weight: .regular))
                    .foregroundStyle(tokens.muted)
                    .frame(width: 44, height: 24)
                TextField("", text: $model.search,
                          prompt: Text("Tìm người và nhóm…").foregroundStyle(tokens.muted))
                    .textFieldStyle(.plain)
                    .textStyle(.list)
            }
            .padding(.horizontal, 16)
            .frame(height: 36)
            .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 8))
            .padding(.top, 20)
            .padding(.bottom, 12)
            ScrollView {
                LazyVStack(spacing: 0) {
                    let chats = visibleChats
                    ForEach(Array(chats.enumerated()), id: \.element.id) { index, chat in
                        let selected = chat.id == model.selectedID
                        let hovered = chat.id == hoveredChatID
                        let showsDivider = index + 1 < chats.count && !selected && !hovered
                            && chats[index + 1].id != hoveredChatID
                            && chats[index + 1].id != model.selectedID
                        ChatRow(chat: chat, model: model, selected: selected, hovered: hovered,
                                showsDivider: showsDivider, onHoverChange: { inside in
                            if inside {
                                hoveredChatID = chat.id
                            } else if hoveredChatID == chat.id {
                                hoveredChatID = nil
                            }
                        }) {
                            model.selectedID = chat.id
                        }
                    }
                    if model.search.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && olderChatCount > 0 {
                        Button {
                            showOlderChats.toggle()
                        } label: {
                            HStack(spacing: 6) {
                                Text(showOlderChats ? "Ẩn cuộc trò chuyện cũ" : "Cuộc trò chuyện cũ hơn (\(olderChatCount))")
                                    .textStyle(.caption).foregroundStyle(tokens.secondary)
                                IconView(icon: .chevronDown, size: 16, flipped: showOlderChats)
                                    .foregroundStyle(tokens.secondary)
                            }
                            .frame(maxWidth: .infinity)
                            .frame(height: 40)
                            .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).interactivePointer()
                        .help("Các cuộc trò chuyện không có tin nhắn mới trong 30 ngày")
                    }
                }
            }
            .scrollIndicators(.never)
            // More rows above or below: a fade into the sidebar, so a row cut off by the
            // header or the account footer reads as "keep scrolling". The top edge gets its own
            // rule while scrolled; the bottom one leans on the footer's permanent rule.
            .onScrollGeometryChange(for: ListEdges.self) { geometry in
                ListEdges(above: geometry.visibleRect.minY > 1,
                          below: geometry.contentSize.height - geometry.visibleRect.maxY > 1)
            } action: { _, edges in
                listEdges = edges
            }
            .overlay(alignment: .top) {
                ScrollEdgeFade(edge: .top, color: tokens.sidebar, line: tokens.hairline)
                    .opacity(listEdges.above ? 1 : 0)
                    .animation(motionStyle.feedback, value: listEdges.above)
            }
            .overlay(alignment: .bottom) {
                ScrollEdgeFade(edge: .bottom, color: tokens.sidebar)
                    .opacity(listEdges.below ? 1 : 0)
                    .animation(motionStyle.feedback, value: listEdges.below)
            }
            if let sync = model.sync {
                SyncStatus(progress: sync.progress, status: sync.status)
            }
            footer
        }
        .padding(.horizontal, 16)
        .background(tokens.sidebar)
    }

    /// The signed-in account: centred on the composer's centre line.
    private var footer: some View {
        HStack(spacing: 16) {
            let name = model.demo ? "Lan Nguyễn" : model.userName.isEmpty ? "Zalo" : model.userName
            Avatar(name: name, size: 44)
            VStack(alignment: .leading, spacing: 0) {
                Text(name).textStyle(TextStyle.list.weight(.medium)).lineLimit(1)
                if model.offline {
                    Text("Mất kết nối").textStyle(.caption).foregroundStyle(tokens.muted)
                }
            }
            Spacer(minLength: 8)
            IconButton(icon: .settings, title: "Cài đặt", size: 40, selected: settingsOpen) { settingsOpen = true }
        }
        // The gear's drawn edge sits 12 pt inside its 40 pt button (10 pt of button, 2 pt of
        // the glyph's own margin), so a 4 pt inset lines it up with the rows' timestamps,
        // which end 16 pt in.
        .padding(.leading, 16)
        .padding(.trailing, 4)
        .padding(.top, 16)
        .padding(.bottom, Composer.centerLine - 22)
        // The account footer always carries its own rule, the same one as under the header,
        // so the list reads as framed whether or not anything is scrolled behind it.
        .overlay(alignment: .top) {
            Rectangle().fill(tokens.hairline).frame(height: 1)
        }
    }

    private var stagedFiles: [URL] { model.selectedID.flatMap { model.staged[$0] } ?? [] }

    private var canSend: Bool {
        !stagedFiles.isEmpty
            || (!model.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !model.sending)
    }

    /// Figma 701:1663: 12 / 8 padding, 28 pt attach buttons in 32 pt slots, a divider, the
    /// field, and a 32 pt send button with a 20 pt glyph and a 16 pt radius.
    private var composer: some View {
        VStack(alignment: .leading, spacing: 8) {
            if let count = model.selectedID.flatMap({ model.uploading[$0] }) {
                HStack(spacing: 8) {
                    ProgressView().controlSize(.mini)
                    Text("Đang gửi \(count) tập tin…").textStyle(.caption).foregroundStyle(tokens.muted)
                }
                .padding(.leading, 4)
            }
            if let id = model.selectedID, let mode = model.composing[id] {
                ComposeBanner(mode: mode) { model.cancelCompose(thread: id) }
            }
            if !stagedFiles.isEmpty {
                StagedAttachments(urls: stagedFiles, remove: model.unstage) { model.stagedPreview = $0 }
            }
            if !model.stickerSuggestions.isEmpty {
                StickerSuggestions(model: model)
            }
            if let link = model.composingLink {
                ComposingLink(link: link) { model.composingLink = nil }
            }
            if model.voice.isRecording {
                RecordingBar(model: model)
            } else {
                composerRow
            }
        }
        .padding(.horizontal, Composer.padX)
        .padding(.vertical, Composer.padY)
        .floatingSurface(RoundedRectangle(cornerRadius: Composer.radius))
        .contentShape(Rectangle())
        // Clicking anywhere in the composer starts typing, so the whole pill shows the
        // I-beam; its buttons keep their own pointing hand.
        .pointerStyle(.horizontalText)
        .onTapGesture { composerFocused = true }
        .padding(.horizontal, 20)
        .padding(.bottom, Composer.bottom)
    }

    /// Figma 701:1663, simplified: photo and file buttons, the field, then stickers and one
    /// action slot: the mic while there is nothing to send, the send button once there is.
    private var composerRow: some View {
        HStack(alignment: .bottom, spacing: 4) {
            IconButton(icon: .images, title: "Gửi ảnh hoặc video", size: 28) { model.pickFiles(images: true) }
                .frame(width: Composer.control, height: Composer.control)
            IconButton(icon: .paperclip, title: "Gửi tập tin", size: 28) { model.pickFiles(images: false) }
                .frame(width: Composer.control, height: Composer.control)
            Rectangle().fill(tokens.pillDivider).frame(width: 1, height: 20)
                .padding(.horizontal, 4)
                .frame(height: Composer.control)
            TextField("", text: $model.draft,
                      prompt: Text("Nhập tin nhắn…").foregroundStyle(tokens.placeholder),
                      axis: .vertical)
                .textFieldStyle(.plain)
                .lineLimit(1...6)
                .textStyle(.message)
                .focused($composerFocused)
                // Return sends; Shift+Return (or Option+Return) starts a new line. While an
                // input method is still composing (Telex, VNI…), Return belongs to it: it
                // commits the word instead of sending half of it.
                .onKeyPress(.return, phases: .down) { press in
                    let editor = NSApp.keyWindow?.firstResponder as? NSTextView
                    if editor?.hasMarkedText() == true { return .ignored }
                    if press.modifiers.contains(.shift) || press.modifiers.contains(.option) {
                        editor?.insertNewlineIgnoringFieldEditor(nil)
                        return .handled
                    }
                    if press.modifiers.contains(.command) { return .ignored } // ⌘Return: the send button
                    if canSend { Task { await model.send() } }
                    return .handled
                }
                .onChange(of: model.draft) { _, text in
                    if !text.isEmpty { model.noteTyping() }
                    model.draftTask?.cancel()
                    model.draftTask = Task {
                        try? await Task.sleep(for: .milliseconds(350))
                        if !Task.isCancelled { model.draftChanged(text) }
                    }
                }
                .frame(minHeight: Composer.control)
                .padding(.horizontal, 4)
            ComposerSymbolButton(symbol: "face.smiling", title: "Nhãn dán và biểu tượng cảm xúc",
                                 active: stickersOpen) { stickersOpen.toggle() }
                .popover(isPresented: $stickersOpen, arrowEdge: .top) {
                    StickerPicker(model: model) { stickersOpen = false }.environment(\.tokens, tokens)
                }
            // One slot: the mic while there's nothing to send, the send button once there is.
            SendOrDictateButton(canSend: canSend, size: Composer.control,
                                sendTitle: stagedFiles.isEmpty ? "Gửi tin nhắn" : "Gửi tập tin",
                                send: { Task { await model.send() } },
                                dictate: model.startRecording)
        }
    }

    // MARK: Settings (Figma 702:2030)

    private var settings: some View {
        HStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 2) {
                Text("Cài đặt").textStyle(.title).foregroundStyle(tokens.settingsText)
                    .padding(.horizontal, 10)
                    .padding(.bottom, 14)
                NavRow(icon: .brush, title: "Giao diện", selected: settingsPage == .appearance) {
                    settingsPage = .appearance
                }
                NavRow(icon: .userKey, title: "Tài khoản", selected: settingsPage == .account) {
                    settingsPage = .account
                }
                NavRow(icon: .bell, title: "Thông báo", selected: settingsPage == .notifications) {
                    settingsPage = .notifications
                }
                NavRow(icon: .lock, title: "Quyền riêng tư", selected: settingsPage == .privacy) {
                    settingsPage = .privacy
                }
                NavRow(icon: .call, title: "Cuộc gọi", selected: settingsPage == .calls) {
                    settingsPage = .calls
                    model.loadDevices()
                }
                NavRow(icon: .settings, title: "Kết nối và dữ liệu", selected: settingsPage == .connection) {
                    settingsPage = .connection
                }
                Spacer()
            }
            .padding(12)
            .padding(.top, 4)
            .frame(width: 215)
            Rectangle().fill(tokens.border).frame(width: 1)
            ScrollView {
                VStack(alignment: .leading, spacing: SettingsLayout.rowGap) {
                    switch settingsPage {
                    case .appearance: appearanceSettings
                    case .account:
                        accountSettings
                        if !model.demo { AccountsSection(model: model) }
                    case .notifications: NotificationSettings()
                    case .privacy: PrivacySettings(model: model)
                    case .calls: CallDeviceSettings(model: model)
                    case .connection: ConnectionSettings(model: model)
                    }
                }
                .padding(.horizontal, 24)
                // The first heading sits on the same line as "Cài đặt".
                .padding(.top, 16 + (TextStyle.title.lineHeight - TextStyle.list.lineHeight) / 2)
                .padding(.bottom, 24)
            }
        }
        .frame(width: 680, height: 460)
        .background(tokens.elevated)
        .background {
            Button("Đóng") { settingsOpen = false }.keyboardShortcut(.cancelAction).hidden()
        }
    }

    @ViewBuilder
    private var appearanceSettings: some View {
        SectionHeading(title: "Giao diện").padding(.bottom, -SettingsLayout.rowGap)
        SelectRow(label: "Chế độ", options: [
            (id: "system", title: "Theo hệ thống"),
            (id: "light", title: "Sáng"),
            (id: "dark", title: "Tối"),
        ], selection: $appearance)
        ThemePicker(selection: $theme)
        AppIconPicker(selection: $appIcon)
        ToggleRow(label: "Hiệu ứng chuyển động", description: "Khi tắt, mọi chuyển cảnh diễn ra ngay lập tức.",
                  isOn: $motion)
        if motion {
            HStack(spacing: 20) {
                Text("Tốc độ hiệu ứng").textStyle(.list).foregroundStyle(tokens.settingsText)
                Spacer()
                Slider(value: $motionSpeed, in: 0.5...2, step: 0.25).frame(width: 180)
                Text(String(format: "%.2g×", motionSpeed)).textStyle(.list).foregroundStyle(tokens.muted)
                    .frame(width: 40, alignment: .trailing)
            }
            .frame(minHeight: SettingsLayout.rowHeight)
        }
    }

    @ViewBuilder
    private var accountSettings: some View {
        SectionHeading(title: "Tài khoản").padding(.bottom, -SettingsLayout.rowGap)
        if model.demo {
            Text("Bản thử nghiệm cục bộ. Tin nhắn mẫu được lưu trên máy.")
                .textStyle(.list).foregroundStyle(tokens.muted)
        } else {
            HStack(spacing: 12) {
                Avatar(name: model.userName.isEmpty ? "Zalo" : model.userName, size: 36)
                Text(model.userName.isEmpty ? "Zalo" : model.userName)
                    .textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.settingsText)
                Spacer()
                SettingsButton(title: "Đăng xuất", danger: true) {
                    model.sendCommand(LiveCommand(action: "logout"))
                    settingsOpen = false
                }
            }
            SectionRule().padding(.vertical, -SettingsLayout.rowGap)
            HStack(spacing: 20) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Làm mới hội thoại").textStyle(.list).foregroundStyle(tokens.settingsText)
                    Text("Tải lại danh sách và tin nhắn mới nhất từ Zalo.")
                        .textStyle(.list).foregroundStyle(tokens.muted)
                }
                Spacer()
                SettingsButton(title: "Làm mới") {
                    model.sendCommand(LiveCommand(action: "refresh"))
                    settingsOpen = false
                }
            }
            SectionHeading(title: "Đồng bộ với thiết bị khác").padding(.top, SettingsLayout.sectionGap)
                .padding(.bottom, -SettingsLayout.rowGap)
            HStack(spacing: 20) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Tin nhắn từ điện thoại").textStyle(.list).foregroundStyle(tokens.settingsText)
                    Text("Zalo trên điện thoại sẽ hỏi bạn xác nhận, rồi gửi lịch sử tin nhắn sang máy này.")
                        .textStyle(.list).foregroundStyle(tokens.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
                Spacer()
                SettingsButton(title: "Đồng bộ") {
                    model.syncPhone()
                    settingsOpen = false
                }
                .disabled(model.sync != nil)
            }
            HStack(spacing: 20) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Lịch sử nhóm và Cloud của tôi").textStyle(.list).foregroundStyle(tokens.settingsText)
                    Text("Tải tin nhắn cũ của các nhóm từ máy chủ Zalo.")
                        .textStyle(.list).foregroundStyle(tokens.muted)
                }
                Spacer()
                SettingsButton(title: "Đồng bộ") {
                    model.syncHistory()
                    settingsOpen = false
                }
                .disabled(model.sync != nil)
            }
        }
    }
}

private struct ScrollReport: Encodable {
    var offsets: [[Double]] = []
    let target_points = 2880.0
}

@MainActor
private final class ScrollProbe {
    var offset: CGFloat = 0
    var start: Double?
    var anchor: CGFloat = 0
    var report = ScrollReport()

    func record(_ offset: CGFloat) {
        self.offset = offset
        guard let start else { return }
        let time = ProcessInfo.processInfo.systemUptime - start
        let distance = Double(anchor - offset)
        if abs(distance) > 0.1 && abs(distance - (report.offsets.last?[1] ?? 0)) > 0.1 {
            report.offsets.append([time, distance])
        }
    }
}

/// Timeline sections, as in egui: a new section starts at the first message, on a new
/// calendar day, or after a pause of at least an hour.
private enum Section {
    static func date(_ ts: Int64) -> Date {
        // Zalo timestamps are milliseconds; older rows may be seconds.
        Date(timeIntervalSince1970: ts > 100_000_000_000 ? Double(ts) / 1000 : Double(ts))
    }

    static func sameDay(_ previous: Int64?, _ ts: Int64) -> Bool {
        guard let previous else { return false }
        return Calendar.current.isDate(date(previous), inSameDayAs: date(ts))
    }

    static func starts(at ts: Int64, after previous: Int64?) -> Bool {
        guard let previous else { return true }
        return date(ts).timeIntervalSince(date(previous)) >= 3600 || !sameDay(previous, ts)
    }

    /// "Hôm nay", "Hôm qua", "T2, 12/10" this year, "12/10/2025" before.
    static func day(_ at: Date, now: Date = .now) -> String {
        let calendar = Calendar.current
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: at),
                                           to: calendar.startOfDay(for: now)).day ?? 0
        if days == 0 { return "Hôm nay" }
        if days == 1 { return "Hôm qua" }
        let formatter = DateFormatter()
        if calendar.component(.year, from: at) == calendar.component(.year, from: now) {
            let weekdays = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"]
            formatter.dateFormat = "dd/MM"
            return "\(weekdays[calendar.component(.weekday, from: at) - 1]), \(formatter.string(from: at))"
        }
        formatter.dateFormat = "dd/MM/yyyy"
        return formatter.string(from: at)
    }
}

private struct Transcript: View {
    let chat: Chat
    let model: ChatModel
    let benchmark: Bool
    private let rows: [(offset: Int, element: Message)]
    /// Per message: the length of the album it starts, 0 inside an album, 1 otherwise.
    private let spans: [Int]
    @State private var dropTargeted = false
    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion
    @State private var scroll = ScrollPosition()
    @State private var showFade = true
    @State private var probe = ScrollProbe()
    /// Messages already present when the conversation opened; only later ones animate in.
    @State private var known: Set<String>
    @State private var arrivalFloor: Int64
    /// The top message when older history was requested, to scroll back to once it lands.
    @State private var olderAnchor: String?

    init(chat: Chat, model: ChatModel, benchmark: Bool) {
        self.chat = chat
        self.model = model
        self.benchmark = benchmark
        self.rows = Array(chat.messages.enumerated())
        self.spans = Transcript.albumSpans(chat.messages)
        _known = State(initialValue: Set(chat.messages.map(\.displayId)))
        _arrivalFloor = State(initialValue: chat.messages.last?.ts ?? Int64(Date().timeIntervalSince1970 * 1000))
    }

    var body: some View {
        let newMessageCutoff = max(arrivalFloor, Int64((Date().timeIntervalSince1970 - 5) * 1000))
        ScrollView {
            LazyVStack(spacing: 0) {
                if chat.messages.isEmpty {
                    VStack(spacing: 10) {
                        if model.loadingHistory.contains(chat.id) {
                            ProgressView().controlSize(.small)
                            Text("Đang tải tin nhắn…").textStyle(.caption).foregroundStyle(tokens.muted)
                        } else {
                            Text("Chưa có tin nhắn trong cuộc trò chuyện này.")
                                .textStyle(.caption).foregroundStyle(tokens.muted)
                        }
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.top, 120)
                }
                // Older messages load by themselves as the top comes into view.
                if model.loadingOlder.contains(chat.id) {
                    ProgressView().controlSize(.small)
                        .frame(height: 28)
                        .padding(.bottom, 12)
                }
                ForEach(rows, id: \.element.displayId) { index, message in
                  if spans[index] > 0 {
                    let span = spans[index]
                    let previous = index > 0 ? chat.messages[index - 1] : nil
                    let next = index + span < chat.messages.count ? chat.messages[index + span] : nil
                    let section = Section.starts(at: message.ts, after: previous?.ts)
                    let first = section || previous?.sender != message.sender
                    let last = next.map { $0.sender != message.sender || Section.starts(at: $0.ts, after: message.ts) } ?? true
                    VStack(spacing: 0) {
                        if section {
                            sectionLabel(message.ts, newDay: !Section.sameDay(previous?.ts, message.ts))
                                .padding(.top, index == 0 ? 0 : 28)
                                .padding(.bottom, 12)
                        }
                        bubble(message, first: first, last: last,
                               album: span > 1 ? Array(chat.messages[index..<index + span]) : nil)
                    }
                        .padding(.top, index == 0 || section ? 0 : first ? 16 : 2)
                        .modifier(RevealModifier(shouldReveal: !benchmark && message.ts >= newMessageCutoff
                                                && index >= rows.count - 4 && !known.contains(message.displayId)) {
                            _ = known.insert(message.displayId)
                        })
                        .id(message.displayId)
                  }
                }
            }
            .scrollTargetLayout()
            .frame(maxWidth: 760)
            .overlay(alignment: .bottomLeading) {
                if let typing = model.typing[chat.id], typing.until > Date() {
                    TypingLine(name: typing.name).offset(y: 14)
                }
            }
            .padding(.horizontal, 24)
            // The 76 pt header band, then 16 pt before the first section.
            .padding(.top, 76 + 16)
            .padding(.bottom, 16)
            .frame(maxWidth: .infinity)
        }
        .defaultScrollAnchor(.bottom)
        .scrollPosition($scroll)
        .onScrollGeometryChange(for: CGFloat.self) { $0.contentOffset.y } action: { _, next in
            let hasMore = next > 8
            if showFade != hasMore { showFade = hasMore }
            if benchmark { probe.record(next) }
            if next < 160 { loadOlderIfNeeded() }
        }
        .onChange(of: chat.messages.first?.id) {
            // Keep the message that was at the top in place after older ones arrive above it.
            guard let anchor = olderAnchor else { return }
            olderAnchor = nil
            var transaction = Transaction()
            transaction.disablesAnimations = true
            withTransaction(transaction) { scroll.scrollTo(id: anchor, anchor: .top) }
        }
        .onChange(of: model.jumpTarget) { _, target in
            guard let target else { return }
            withAnimation(motion.scroll) { scroll.scrollTo(id: target, anchor: .center) }
            model.jumpTarget = nil
        }
        .onChange(of: chat.messages.last?.id) {
            if !benchmark {
                withAnimation(motion.scroll) { scroll.scrollTo(edge: .bottom) }
            }
        }
        .overlay(alignment: .top) {
            if showFade {
                LinearGradient(stops: [
                    .init(color: tokens.canvas, location: 0),
                    .init(color: tokens.canvas.opacity(0.93), location: 0.24),
                    .init(color: tokens.canvas.opacity(0.60), location: 0.52),
                    .init(color: tokens.canvas.opacity(0.18), location: 0.78),
                    .init(color: tokens.canvas.opacity(0), location: 1)
                ], startPoint: .top, endPoint: .bottom)
                .frame(height: 76)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
            }
        }
        .task {
            if benchmark { await runBenchmark() }
        }
        .dropDestination(for: URL.self) { urls, _ in
            model.stage(urls)
            return !urls.isEmpty
        } isTargeted: { dropTargeted = $0 }
        .overlay {
            if dropTargeted {
                RoundedRectangle(cornerRadius: 16)
                    .strokeBorder(tokens.focusRing, style: StrokeStyle(lineWidth: 2, dash: [6, 4]))
                    .background(tokens.canvas.opacity(0.7), in: RoundedRectangle(cornerRadius: 16))
                    .overlay {
                        Text("Thả tập tin để gửi cho \(chat.name)").textStyle(TextStyle.list.weight(.medium))
                            .foregroundStyle(tokens.text)
                    }
                    .padding(16)
                    .allowsHitTesting(false)
            }
        }
    }

    /// Fetches the next page of older messages when the top of the conversation is reached.
    private func loadOlderIfNeeded() {
        guard !benchmark, !model.demo, chat.hasOlder == true, !chat.messages.isEmpty,
              !model.noOlder.contains(chat.id), !model.loadingOlder.contains(chat.id) else { return }
        olderAnchor = chat.messages.first?.displayId
        model.loadOlder(chat)
    }

    /// Photos of one album sent in a row by one sender show as one grid.
    static func albumSpans(_ messages: [Message]) -> [Int] {
        var spans = Array(repeating: 1, count: messages.count)
        var index = 0
        while index < messages.count {
            let start = messages[index]
            guard start.media?.isPhoto == true, let album = start.media?.album else {
                index += 1
                continue
            }
            var end = index + 1
            while end < messages.count, messages[end].media?.album == album,
                  messages[end].sender == start.sender, messages[end].media?.isPhoto == true {
                end += 1
            }
            if end - index > 1 {
                spans[index] = end - index
                for inner in index + 1..<end { spans[inner] = 0 }
            }
            index = end
        }
        return spans
    }

    /// A centred caption: the day in Medium secondary text (only when the day changes),
    /// then the time in muted Regular.
    private func sectionLabel(_ ts: Int64, newDay: Bool) -> some View {
        let date = Section.date(ts)
        let time = Text(date.formatted(.dateTime.hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)))
            .font(TextStyle.caption.font).foregroundStyle(tokens.muted)
        let label = newDay
            ? Text(Section.day(date) + "  ").font(TextStyle.caption.weight(.medium).font)
                .foregroundStyle(tokens.secondary) + time
            : time
        return label
            .frame(height: TextStyle.caption.lineHeight)
            .frame(maxWidth: .infinity)
            .accessibilityAddTraits(.isHeader)
    }

    private func bubble(_ message: Message, first: Bool, last: Bool, album: [Message]?) -> some View {
        let outgoing = message.isOutgoing
        let joinedTop: CGFloat = first ? 16 : 4
        let joinedBottom: CGFloat = last ? 16 : 4
        let shape = UnevenRoundedRectangle(
            topLeadingRadius: outgoing ? 16 : joinedTop,
            bottomLeadingRadius: outgoing ? 16 : joinedBottom,
            bottomTrailingRadius: outgoing ? joinedBottom : 16,
            topTrailingRadius: outgoing ? joinedTop : 16
        )
        return VStack(alignment: outgoing ? .trailing : .leading, spacing: 4) {
            if first, let name = message.senderName {
                Text(name).textStyle(TextStyle.caption.weight(.medium)).foregroundStyle(tokens.secondary)
                    .padding(.horizontal, 12)
            }
            Group {
            if let call = message.media?.call {
                CallBubble(chat: chat, call: call, model: model)
            } else if message.poll != nil {
                PollCard(thread: chat.id, message: message, model: model)
            } else if let album {
                AlbumGrid(thread: chat.id, messages: album, model: model)
            } else if let media = message.media, media.isPhoto {
                PhotoBubble(thread: chat.id, message: message, model: model)
                if let caption = media.caption, !caption.isEmpty {
                    textBubble(caption, outgoing: outgoing, shape: shape)
                }
            } else if let media = message.media, media.isSticker {
                StickerView(thread: chat.id, message: message, model: model)
            } else if let media = message.media, media.isVideo {
                VideoBubble(thread: chat.id, message: message, model: model)
            } else if let media = message.media, media.isVoice {
                VoiceBubble(thread: chat.id, message: message, model: model)
            } else if let media = message.media, media.isLink, let link = media.link {
                if message.text.trimmingCharacters(in: .whitespaces) != link.url {
                    textBubble(message.text, outgoing: outgoing, shape: shape)
                }
                LinkCard(thread: chat.id, message: message, link: link, model: model)
            } else if let name = message.linkTitle {
                attachment(name, message: message)
            } else if message.isRecalled {
                Text(message.isOutgoing ? "Tin nhắn đã thu hồi" : message.text)
                    .textStyle(.message).italic()
                    .foregroundStyle(tokens.muted)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .overlay { shape.stroke(tokens.border, lineWidth: 1) }
                    .frame(maxWidth: 520, alignment: outgoing ? .trailing : .leading)
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    if let reply = message.reply {
                        ReplyQuote(reply: reply, outgoing: outgoing)
                    }
                    Text(message.text)
                        .textStyle(.message)
                        .textSelection(.enabled)
                }
                    .foregroundStyle(outgoing ? tokens.bubbleOutText : tokens.bubbleInText)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .background(outgoing ? tokens.bubbleOut : tokens.bubbleIn, in: shape)
                    .frame(maxWidth: 520, alignment: outgoing ? .trailing : .leading)
            }
            }
            .contextMenu { MessageMenu(thread: chat.id, message: message, model: model) }
            if let translation = message.translation {
                TranslationNote(text: translation)
            }
            if let reactions = message.reactions, !reactions.isEmpty {
                ReactionChips(reactions: reactions) { reaction in
                    model.react(thread: chat.id, message: message.id,
                                emoji: reaction.mine == true ? "" : reaction.emoji)
                }
                .padding(.top, -2)
            }
            if last || message.id == latestOutgoingID {
                Text(footer(message, showTime: last))
                    .textStyle(.caption)
                    .foregroundStyle(message.delivery == "failed" ? tokens.danger : tokens.timestamp)
                    .padding(.horizontal, 4)
            }
        }
        .frame(maxWidth: .infinity, alignment: outgoing ? .trailing : .leading)
    }

    /// The newest outgoing message carries the delivery state, as in egui.
    private var latestOutgoingID: String? {
        chat.messages.last { $0.isOutgoing }?.id
    }

    private func footer(_ message: Message, showTime: Bool) -> String {
        var parts: [String] = []
        if showTime { parts.append(message.time) }
        if message.edited == true { parts.append("Đã sửa") }
        if message.id == latestOutgoingID {
            switch message.delivery {
            case "sending": parts.append("Đang gửi")
            case "sent": parts.append("Đã gửi")
            case "read": parts.append("Đã xem")
            case "failed": parts.append("Gửi lỗi")
            default: break
            }
        }
        return parts.joined(separator: " · ")
    }

    private func textBubble(_ text: String, outgoing: Bool, shape: UnevenRoundedRectangle) -> some View {
        Text(text)
            .textStyle(.message)
            .textSelection(.enabled)
            .foregroundStyle(outgoing ? tokens.bubbleOutText : tokens.bubbleInText)
            .padding(.horizontal, 12)
            .padding(.vertical, 8)
            .background(outgoing ? tokens.bubbleOut : tokens.bubbleIn, in: shape)
            .frame(maxWidth: 520, alignment: outgoing ? .trailing : .leading)
    }

    /// A file: its type's glyph and colour, the name, and a download button. Clicking the
    /// card previews it when it can be previewed.
    private func attachment(_ name: String, message: Message) -> some View {
        let kind = FileKind(name: name)
        let canPreview = model.demo || message.canPreview == true
        return HStack(spacing: 4) {
            Button {
                if canPreview { model.previewAttachment(name, thread: chat.id, message: message.id) }
                else { model.download(name, thread: chat.id, message: message.id) }
            } label: {
                HStack(spacing: 12) {
                    CardGlyph(symbol: kind.symbol, tint: kind.tint)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(name).textStyle(TextStyle.message.weight(.medium)).foregroundStyle(tokens.text)
                            .lineLimit(2)
                        Text(kind.label).textStyle(.caption).foregroundStyle(tokens.secondary)
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).interactivePointer()
            .help(canPreview ? "Xem trước" : "Tải về")
            .accessibilityLabel(name)
            .accessibilityHint(canPreview ? "Xem trước tập tin" : "Tải tập tin về")
            FileDownloadButton { model.download(name, thread: chat.id, message: message.id) }
        }
        .padding(12)
        .frame(minWidth: 260, maxWidth: 320, alignment: .leading)
        .messageCard()
    }

    private func runBenchmark() async {
        let folder = model.backend.directory
        do {
            let clock = ContinuousClock()
            let start = clock.now
            try await clock.sleep(until: start + .seconds(2))
            let pid = String(ProcessInfo.processInfo.processIdentifier)
            try await BenchmarkFiles.write(Data(pid.utf8), to: folder.appendingPathComponent("benchmark.ready"))
            try await clock.sleep(until: start + .seconds(5))
            let scrollStart = clock.now
            let startUptime = ProcessInfo.processInfo.systemUptime
            probe.start = startUptime
            probe.anchor = probe.offset
            for tick in 1...240 {
                try await clock.sleep(until: scrollStart + .seconds(Double(tick) / 60))
                let elapsed = ProcessInfo.processInfo.systemUptime - startUptime
                let distance = probe.report.target_points * min(1, elapsed / 4)
                scroll.scrollTo(y: max(0, probe.anchor - distance))
            }
            try await clock.sleep(until: start + .seconds(9.3))
            probe.start = nil
            let data = try JSONEncoder().encode(probe.report)
            try await clock.sleep(until: start + .seconds(10))
            try await BenchmarkFiles.write(data, to: folder.appendingPathComponent("scroll.json"))
            NSApp.terminate(nil)
        } catch is CancellationError {
            print("SwiftUI scroll benchmark window task was cancelled")
        } catch {
            print("SwiftUI scroll benchmark failed: \(error)")
            model.error = "Không thể hoàn tất phép đo."
        }
    }
}

private enum BenchmarkFiles {
    @concurrent static func write(_ data: Data, to url: URL) async throws {
        try data.write(to: url, options: .atomic)
    }
}

@MainActor
private func makeModel(arguments: [String]) -> ChatModel {
    let demo = arguments.contains("--demo") || arguments.contains("--benchmark")
    let directory: URL
    if let index = arguments.firstIndex(of: "--data"), arguments.indices.contains(index + 1) {
        directory = URL(fileURLWithPath: arguments[index + 1], isDirectory: true)
    } else {
        // Keep the existing profile path so the name change preserves the saved session.
        directory = URL.applicationSupportDirectory.appendingPathComponent(demo ? "Zalo Chat Prototype" : "Zalo SwiftUI", isDirectory: true)
    }
    let resource = Bundle.main.resourceURL ?? URL(fileURLWithPath: arguments[0]).deletingLastPathComponent()
    return ChatModel(backend: Backend(
        executable: resource.appendingPathComponent("zalo_macos_prototype"),
        directory: directory
    ), demo: demo)
}

private struct ZaloChatApp: App {
    @State private var model = makeModel(arguments: CommandLine.arguments)

    var body: some Scene {
        Window("Zalo Swift", id: "chat") {
            Workspace(model: model, benchmark: false)
        }
        .defaultSize(width: 1020, height: 720)
        .defaultPosition(.center)
        .windowStyle(.hiddenTitleBar)
        MenuBarExtra {
            TrayMenu(model: model)
        } label: {
            let unread = model.chats.filter { $0.muted != true }.reduce(0) { $0 + ($1.unread ?? 0) }
            Image(systemName: unread > 0 ? "bubble.left.and.exclamationmark.bubble.right.fill" : "bubble.left.and.bubble.right")
        }
    }
}

@MainActor
private final class BenchmarkWindow: NSObject, NSApplicationDelegate {
    private var window: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        let model = makeModel(arguments: CommandLine.arguments)
        let window = NSWindow(
            contentRect: CGRect(x: 0, y: 0, width: 1020, height: 720),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = "Zalo Swift"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.appearance = NSAppearance(named: .aqua)
        window.contentView = NSHostingView(rootView: Workspace(model: model, benchmark: true))
        window.setContentSize(NSSize(width: 1020, height: 720))
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate()
        self.window = window
    }
}

@main
struct EntryPoint {
    static func main() {
        signal(SIGPIPE, SIG_IGN)
        if CommandLine.arguments.contains("--benchmark") {
            // A dedicated window avoids inheriting saved SwiftUI scene state from the prototype.
            let app = NSApplication.shared
            let delegate = BenchmarkWindow()
            app.setActivationPolicy(.regular)
            app.delegate = delegate
            withExtendedLifetime(delegate) { app.run() }
        } else {
            ZaloChatApp.main()
        }
    }
}

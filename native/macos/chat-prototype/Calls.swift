import AppKit
import SwiftUI

// Voice and video calls: the call record, the full-window call screen, and the shared
// conversation bar that shows a compact call while the chat stays visible.

nonisolated struct CallInfo: Decodable, Sendable, Equatable {
    let title: String
    let detail: String
    let reason: String?
    let video: Bool
    let missed: Bool
    let incoming: Bool
}

/// The call stage's own palette: dark in both themes, like FaceTime.
private enum Stage {
    static let background = Color(white: 0.09)
    static let control = Color.white.opacity(0.14)
    static let controlOn = Color.white
    // The stage is always dark, so it uses the dark-appearance system green and red.
    static let accept = Color(red: 48 / 255, green: 209 / 255, blue: 88 / 255)
    static let end = Color(red: 1, green: 69 / 255, blue: 58 / 255)
}

private extension AppMotion {
    var callItemAnimation: Animation? {
        allowsMovement ? easeOut(0.18) : feedback
    }

    var callDetailAnimation: Animation? {
        allowsMovement ? easeOut(0.14) : feedback
    }

    var callItemTransition: AnyTransition { callFade(radius: 2) }
    var callDetailTransition: AnyTransition { callFade(radius: 1.5) }

    func callClockHandoff(offset: CGFloat, duration: Double) -> AnyTransition {
        guard enabled else { return .identity }
        guard allowsMovement else { return .opacity.animation(feedback) }
        return callFade(radius: 2)
            .combined(with: .offset(y: offset))
            .animation(easeOut(duration))
    }

    private func callFade(radius: CGFloat) -> AnyTransition {
        guard enabled else { return .identity }
        guard allowsMovement else { return .opacity }
        return .modifier(active: CallItemAppearance(radius: radius, opacity: 0),
                         identity: CallItemAppearance(radius: 0, opacity: 1))
    }
}

/// Blur, fade and a short move toward the call bar: how call surfaces arrive and leave.
struct CallStageAppearance: ViewModifier {
    let blur: CGFloat
    let opacity: Double
    let scale: CGFloat
    let y: CGFloat
    var anchor: UnitPoint = .top

    static let settled = CallStageAppearance(blur: 0, opacity: 1, scale: 1, y: 0)

    func body(content: Content) -> some View {
        content
            .blur(radius: blur)
            .opacity(opacity)
            .scaleEffect(scale, anchor: anchor)
            .offset(y: y)
    }
}

extension AppMotion {
    /// The full call screen grows out of the bar at the top and collapses back into it,
    /// softening through a 12 pt blur. Leaving is quicker than arriving.
    var callScreenTransition: AnyTransition {
        stage(CallStageAppearance(blur: 12, opacity: 0, scale: 0.97, y: -8), insertion: 0.32, removal: 0.22)
    }

    /// Moving the call between slots. Leaving the call's conversation drops the call bar out
    /// of the name bar into its own slot below; coming back lifts it into the name bar again.
    /// It travels the whole distance between the two slots at full size, so the call reads
    /// as one bar changing places rather than one bar fading and another appearing.
    var callBarHandoff: Animation? {
        allowsMovement ? .spring(duration: duration(0.34), bounce: 0) : feedback
    }

    var callBarHandoffTransition: AnyTransition {
        guard enabled else { return .identity }
        guard allowsMovement else { return .opacity.animation(feedback) }
        // Start exactly over the name bar, a touch soft so the two layers blend while they overlap.
        let merged = CallStageAppearance(blur: 2, opacity: 0, scale: 1, y: -ConversationBar.handoffDistance)
        let transition = AnyTransition.modifier(active: merged, identity: CallStageAppearance.settled)
        return .asymmetric(insertion: transition.animation(callBarHandoff),
                           removal: transition.animation(.spring(duration: duration(0.28), bounce: 0)))
    }

    /// The video preview comes out from under the call bar: it starts tucked up behind the
    /// bar, small and blurred, and drops into place as it sharpens. It folds back the same way.
    var callVideoTransition: AnyTransition {
        stage(CallStageAppearance(blur: 10, opacity: 0, scale: 0.9, y: -28), insertion: 0.36, removal: 0.24)
    }

    /// Pinned messages make way for a call bar and come back after it, softly.
    var callYieldTransition: AnyTransition {
        stage(CallStageAppearance(blur: 6, opacity: 0, scale: 0.97, y: -6), insertion: 0.26, removal: 0.18)
    }

    /// The space the preview takes opens at the same pace, so what sits below moves with it.
    var callVideoAnimation: Animation? {
        allowsMovement ? easeOut(0.36) : feedback
    }

    /// A call bar parked under another conversation's name bar, when its call ends: it
    /// shrinks toward its centre while it softens and fades, rather than sliding away.
    var endedCallBarTransition: AnyTransition {
        stage(CallStageAppearance(blur: 6, opacity: 0, scale: 0.9, y: 0, anchor: .center),
              insertion: 0.24, removal: 0.24)
    }

    /// The end button settling into its pressed state while the call ends.
    var endPress: Animation? {
        guard enabled else { return nil }
        return allowsMovement ? easeOut(0.16) : feedback
    }

    /// Reduce Motion keeps the fade and drops blur, scale and travel.
    private func stage(_ hidden: CallStageAppearance, insertion: Double, removal: Double) -> AnyTransition {
        guard enabled else { return .identity }
        guard allowsMovement else { return .opacity.animation(feedback) }
        let transition = AnyTransition.modifier(active: hidden, identity: CallStageAppearance.settled)
        return .asymmetric(insertion: transition.animation(easeOut(insertion)),
                           removal: transition.animation(easeOut(removal)))
    }
}

private struct CallItemAppearance: ViewModifier {
    let radius: CGFloat
    let opacity: Double

    func body(content: Content) -> some View {
        content.blur(radius: radius).opacity(opacity)
    }
}

// MARK: - Call record bubble

/// "Cuộc gọi video đi · 2 phút 5 giây", with a button to call back.
struct CallBubble: View {
    let chat: Chat
    let call: CallInfo
    let model: ChatModel
    @Environment(\.tokens) private var tokens

    var body: some View {
        // Green is a call, as in Phone and FaceTime; red is one you missed.
        let tint = call.missed ? tokens.danger : tokens.success
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                CardGlyph(symbol: call.video ? "video.fill" : "phone.fill", tint: tint, round: true)
                VStack(alignment: .leading, spacing: 2) {
                    Text(call.title).textStyle(TextStyle.message.weight(.medium))
                        .foregroundStyle(call.missed ? tokens.danger : tokens.text)
                    HStack(spacing: 4) {
                        Image(systemName: call.incoming ? "arrow.down.left" : "arrow.up.right")
                            .font(.system(size: 10, weight: .semibold))
                        Text(call.detail).textStyle(.caption).lineLimit(1)
                    }
                    .foregroundStyle(tokens.secondary)
                    if let reason = call.reason {
                        Text(reason).textStyle(.caption).foregroundStyle(tokens.secondary).lineLimit(2)
                    }
                }
                Spacer(minLength: 0)
            }
            .padding(12)
            Rectangle().fill(tokens.border).frame(height: 1)
            CardAction(symbol: call.video ? "video" : "phone", title: "Gọi lại",
                       enabled: model.call == nil) {
                Task { await model.startCall(chat: chat, video: call.video) }
            }
            .accessibilityLabel(call.video ? "Gọi video lại" : "Gọi lại")
        }
        .frame(width: 248)
        .messageCard()
        .accessibilityElement(children: .contain)
    }
}

/// A card's footer action: accent text across the card, the way a button reads in a list.
struct CardAction: View {
    let symbol: String
    let title: String
    var enabled = true
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Label(title, systemImage: symbol)
                .labelStyle(.titleAndIcon)
                .font(TextStyle.list.weight(.medium).font)
                .foregroundStyle(enabled ? tokens.accent : tokens.disabledGlyph)
                .frame(maxWidth: .infinity).frame(height: 38)
                .background(hovered && enabled ? tokens.rowHover : .clear)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain).interactivePointer()
        .disabled(!enabled)
        .onHover { hovered = $0 }
    }
}

/// A file card's download: a round accent button at the trailing edge.
struct FileDownloadButton: View {
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: "arrow.down")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(tokens.accent)
                .frame(width: 30, height: 30)
                .background(tokens.accent.opacity(hovered ? 0.2 : 0.12), in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(PressFeedback())
        .onHover { hovered = $0 }
        .help("Tải về")
        .accessibilityLabel("Tải về")
    }
}

// MARK: - Call screen

struct CallScreen: View {
    let call: CallViewState
    let model: ChatModel
    @Environment(\.appMotion) private var motion
    @State private var fillsVideo = false

    private var chat: Chat? { call.threadId.flatMap { id in model.chats.first { $0.id == id } } }
    private var connected: Bool { call.phase == .connected }
    private var incoming: Bool { call.phase == .incoming }
    private var videoFrame: NSImage? { call.video && connected ? model.remoteFrame : nil }

    var body: some View {
        VStack(spacing: 16) {
            header
            stage
            controls
        }
        .padding(.horizontal, 24)
        .padding(.top, 36)
        .padding(.bottom, 20)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .foregroundStyle(.white)
        .background(Stage.background.ignoresSafeArea())
        .onExitCommand {
            if !incoming { model.callMinimized = true }
        }
        .accessibilityAddTraits(.isModal)
    }

    private var header: some View {
        HStack(spacing: 12) {
            Image(systemName: call.video ? "video.fill" : "phone.fill")
                .font(.system(size: 15, weight: .semibold))
                .frame(width: 36, height: 36)
                .background(Stage.control, in: Circle())
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                let title = videoFrame != nil ? call.name : call.video ? "Cuộc gọi video" : "Cuộc gọi thoại"
                ZStack(alignment: .leading) {
                    Text(title)
                        .font(.system(size: 15, weight: .semibold))
                        .lineLimit(1)
                        .id(title)
                        .transition(motion.callDetailTransition)
                }
                .animation(motion.callDetailAnimation, value: title)
                HStack(spacing: 6) {
                    if connected {
                        Circle().fill(Stage.accept).frame(width: 6, height: 6).accessibilityHidden(true)
                    }
                    CallStatus(call: call).font(.system(size: 12)).foregroundStyle(.white.opacity(0.72))
                }
            }
            Spacer(minLength: 12)
            if videoFrame != nil {
                StageButton(symbol: fillsVideo ? "arrow.down.right.and.arrow.up.left.rectangle" : "arrow.up.left.and.arrow.down.right.rectangle",
                            title: fillsVideo ? "Hiện toàn bộ khung hình" : "Lấp đầy khung hình", selected: fillsVideo) {
                    fillsVideo.toggle()
                }
                .transition(motion.callItemTransition)
            }
            if !incoming {
                StageButton(symbol: "arrow.down.right.and.arrow.up.left", title: "Thu nhỏ") {
                    model.callMinimized = true
                }
                .transition(motion.callItemTransition)
            }
        }
        .animation(motion.callItemAnimation, value: videoFrame != nil)
        .animation(motion.callItemAnimation, value: incoming)
    }

    private var stage: some View {
        let shape = RoundedRectangle(cornerRadius: 22)
        return Color(white: 0.055)
            .overlay {
                if let frame = videoFrame {
                    Image(nsImage: frame)
                        .resizable()
                        .aspectRatio(contentMode: fillsVideo ? .fill : .fit)
                        .accessibilityLabel("Hình ảnh từ \(call.name)")
                        .transition(motion.enabled ? .opacity : .identity)
                } else {
                    identity.transition(motion.callItemTransition)
                }
            }
            .clipped()
            .clipShape(shape)
            .overlay { shape.strokeBorder(.white.opacity(0.10), lineWidth: 1).allowsHitTesting(false) }
            .animation(motion.callItemAnimation, value: videoFrame != nil)
    }

    private var identity: some View {
        VStack(spacing: 10) {
            ZStack {
                if incoming || call.phase == .ringing { PulseRings() }
                Group {
                    if let chat {
                        ChatAvatar(chat: chat, model: model, size: 92)
                    } else {
                        Avatar(name: call.name, size: 92)
                    }
                }
                .overlay { Circle().strokeBorder(.white.opacity(0.15), lineWidth: 1) }
            }
            .frame(height: 126)
            Text(call.name).font(.system(size: 25, weight: .semibold)).lineLimit(2)
            if call.video && connected {
                Text("Đang chờ hình ảnh").font(.system(size: 13)).foregroundStyle(.white.opacity(0.7))
                    .transition(motion.callItemTransition)
            }
        }
        .multilineTextAlignment(.center)
        .padding(.horizontal, 16)
        .accessibilityElement(children: .combine)
        .animation(motion.callItemAnimation, value: connected)
    }

    private var controls: some View {
        ZStack {
            controlItems
                .id(incoming)
                .transition(motion.callItemTransition)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 20))
        .animation(motion.callItemAnimation, value: incoming)
    }

    private var controlItems: some View {
        HStack(spacing: 12) {
            if incoming {
                StageAction(symbol: "phone.down.fill", title: "Từ chối", fill: Stage.end) {
                    Task { await model.answerCall(accept: false) }
                }
                StageAction(symbol: call.video ? "video.fill" : "phone.fill", title: "Trả lời", fill: Stage.accept) {
                    Task { await model.answerCall(accept: true) }
                }
                .keyboardShortcut(.return, modifiers: [])
            } else {
                StageAction(symbol: call.microphone ? "mic.fill" : "mic.slash.fill",
                            title: call.microphone ? "Tắt micrô" : "Bật micrô",
                            selected: !call.microphone, enabled: connected) {
                    Task { await model.toggleMedia(camera: false) }
                }
                .keyboardShortcut("m", modifiers: [.command, .shift])
                StageAction(symbol: call.speaker ? "speaker.wave.2.fill" : "speaker.slash.fill",
                            title: call.speaker ? "Tắt loa" : "Bật loa",
                            selected: !call.speaker, enabled: connected, action: model.toggleCallSpeaker)
                if call.video {
                    StageAction(symbol: call.camera ? "video.fill" : "video.slash.fill",
                                title: call.camera ? "Tắt camera" : "Bật camera",
                                selected: !call.camera, enabled: connected && (model.videoAvailable || model.demo)) {
                        Task { await model.toggleMedia(camera: true) }
                    }
                    .keyboardShortcut("v", modifiers: [.command, .shift])
                }
                if let chat, chat.isGroup == true, connected {
                    StageAction(symbol: "person.badge.plus", title: "Mời") { model.inviting = chat }
                        .transition(motion.callItemTransition)
                }
                StageAction(symbol: "phone.down.fill",
                            title: connected ? "Kết thúc" : "Huỷ cuộc gọi",
                            fill: Stage.end, enabled: call.phase != .ending, action: model.endCall)
            }
        }
        .animation(motion.callItemAnimation, value: connected)
    }
}

/// "Đang đổ chuông…", or the call's running time once connected.
struct CallStatus: View {
    let call: CallViewState
    var compact = false
    @Environment(\.appMotion) private var motion

    var body: some View {
        ZStack(alignment: compact ? .trailing : .leading) {
            if call.phase == .connected, let since = call.connectedAt {
                TimelineView(.periodic(from: since, by: 1)) { context in
                    Text(Self.clock(context.date.timeIntervalSince(since))).monospacedDigit()
                }
                .transition(.asymmetric(insertion: motion.callClockHandoff(offset: 4, duration: 0.22),
                                        removal: motion.callDetailTransition))
            } else {
                Text(compact ? Self.compactLabel(call) : Self.label(call))
                    .accessibilityLabel(Self.label(call))
                    .id(call.phase)
                    .transition(.asymmetric(insertion: motion.callDetailTransition,
                                            removal: motion.callClockHandoff(offset: -3, duration: 0.16)))
            }
        }
        .animation(motion.callDetailAnimation, value: call.phase)
    }

    /// Short enough that the bar's status slot stays small; the dot beside the name
    /// carries the phase too.
    static func compactLabel(_ call: CallViewState) -> String {
        switch call.phase {
        case .connecting: "Kết nối…"
        case .ringing: "Đang gọi…"
        case .ending: "Kết thúc…"
        default: Self.label(call)
        }
    }

    /// Everything the compact status can show while the call bar is up: the bar reserves the
    /// widest of these so it keeps one size from connecting to hanging up.
    static let compactSamples = ["Kết nối…", "Đang gọi…", "Kết thúc…", "00:00:00"]

    /// What VoiceOver says when the call moves to a new phase, since the bar itself barely
    /// changes. Nothing for a call that has just been placed: the user started it.
    static func announcement(_ call: CallViewState) -> String? {
        switch call.phase {
        case .incoming: "Cuộc gọi \(call.video ? "video" : "thoại") đến từ \(call.name)"
        case .connecting: nil
        case .ringing: "Đang gọi \(call.name)"
        case .connected: "Đã kết nối với \(call.name)"
        case .ending: "Cuộc gọi đã kết thúc"
        }
    }

    @MainActor static func announce(_ call: CallViewState) {
        guard let text = announcement(call) else { return }
        NSAccessibility.post(element: NSApp.mainWindow ?? NSApp as Any,
                             notification: .announcementRequested,
                             userInfo: [.announcement: text,
                                        .priority: NSAccessibilityPriorityLevel.high.rawValue])
    }

    static func label(_ call: CallViewState) -> String {
        switch call.phase {
        case .incoming: call.video ? "Cuộc gọi video đến" : "Cuộc gọi thoại đến"
        case .connecting: "Đang kết nối…"
        case .ringing: "Đang đổ chuông…"
        case .connected: "Đang trong cuộc gọi"
        case .ending: "Đang kết thúc…"
        }
    }

    static func clock(_ seconds: TimeInterval) -> String {
        let total = max(0, Int(seconds))
        return total >= 3600
            ? String(format: "%d:%02d:%02d", total / 3600, total % 3600 / 60, total % 60)
            : String(format: "%02d:%02d", total / 60, total % 60)
    }
}

/// Ringing has a soft pulse, represented by a static ring under Reduce Motion.
private struct PulseRings: View {
    @Environment(\.appMotion) private var motion

    var body: some View {
        Group {
            if motion.allowsMovement {
                AnimatedRing(duration: motion.duration(2.2))
                    .id(motion.speed)
            } else {
                Circle().strokeBorder(.white.opacity(0.14), lineWidth: 1)
                    .frame(width: 132, height: 132)
            }
        }
        .accessibilityHidden(true)
    }
}

private struct AnimatedRing: View {
    let duration: Double
    @State private var expanded = false

    var body: some View {
        Circle().strokeBorder(.white.opacity(0.20), lineWidth: 1.5)
            .frame(width: 112, height: 112)
            .scaleEffect(expanded ? 1.48 : 1.05)
            .opacity(expanded ? 0 : 1)
            .animation(.timingCurve(0.22, 1, 0.36, 1, duration: duration).repeatForever(autoreverses: false),
                       value: expanded)
            .onAppear { expanded = true }
    }
}

/// A round call control with its label underneath.
private struct StageAction: View {
    let symbol: String
    let title: String
    var fill: Color? = nil
    var selected = false
    var enabled = true
    let action: () -> Void
    @State private var hovered = false
    @Environment(\.appMotion) private var motion

    var body: some View {
        Button(action: action) {
            VStack(spacing: 6) {
                CallActionGlyph(symbol: symbol, size: 18)
                    .foregroundStyle(selected ? .black : .white)
                    .frame(width: 44, height: 44)
                    .background(background, in: Circle())
                    .accessibilityHidden(true)
                ZStack {
                    Text(title)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(.white.opacity(0.82))
                        .lineLimit(1)
                        .id(title)
                        .transition(motion.callDetailTransition)
                }
                .animation(motion.callDetailAnimation, value: title)
            }
            .frame(width: 74)
            .contentShape(Rectangle())
        }
        .buttonStyle(PressFeedback())
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.42)
        .onHover { hovered = $0 }
        .help(title)
        .accessibilityLabel(title)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }

    private var background: Color {
        if let fill { return hovered && enabled ? fill.opacity(0.85) : fill }
        if selected { return Stage.controlOn }
        return hovered && enabled ? .white.opacity(0.22) : Stage.control
    }
}

private struct StageButton: View {
    let symbol: String
    let title: String
    var size: CGFloat = 36
    var selected = false
    var enabled = true
    let action: () -> Void
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            CallActionGlyph(symbol: symbol, size: size * 0.4)
                .foregroundStyle(selected ? .black : .white)
                .frame(width: size, height: size)
                .background(selected ? Stage.controlOn : .white.opacity(hovered ? 0.22 : 0.12), in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(PressFeedback())
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.42)
        .onHover { hovered = $0 }
        .help(title)
        .accessibilityLabel(title)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

private struct CallActionGlyph: View {
    let symbol: String
    let size: CGFloat
    @Environment(\.appMotion) private var motion

    var body: some View {
        ZStack {
            Image(systemName: symbol)
                .font(.system(size: size, weight: .semibold))
                .id(symbol)
                .transition(motion.callDetailTransition)
        }
        .animation(motion.callDetailAnimation, value: symbol)
        .accessibilityHidden(true)
    }
}

// MARK: - Conversation bar

private struct ConversationBarLayout: Equatable {
    enum Detail { case full, compact, menu }

    let width: CGFloat
    let height: CGFloat
    let detail: Detail

    init(chat: Chat?, call: CallViewState?, availableWidth: CGFloat) {
        if let call {
            height = 48
            // One status slot for every phase and the running clock, so the bar keeps its size.
            let statusWidth = Self.statusWidth
            let nameWidth = min(160, max(60, ceil(Self.measure(call.name, size: 13, weight: .semibold))))
            let controlsWidth: CGFloat = call.video ? 234 : 192 // the video glyph is wider than the phone
            let minimumFullWidth = controlsWidth + 48 + statusWidth
            if availableWidth >= minimumFullWidth {
                width = controlsWidth + nameWidth + statusWidth
                detail = .full
            } else if availableWidth >= 132 {
                width = 94 + max(38, statusWidth)
                detail = .compact
            } else {
                width = availableWidth >= 100 ? 100 : 44
                detail = .menu
            }
        } else {
            height = 44
            let nameWidth = ceil(Self.measure(chat?.name ?? "", size: TextStyle.list.size, weight: .medium,
                                              tracking: ConversationIdentity.nameTracking))
            let fullWidth = min(420, 180 + nameWidth)
            if availableWidth >= min(fullWidth, 228) {
                width = fullWidth
                detail = .full
            } else if availableWidth >= 132 {
                width = 132
                detail = .compact
            } else {
                width = 44
                detail = .menu
            }
        }
    }

    /// The call status slot: wide enough for the longest phase label or an hour-long clock.
    static let statusWidth: CGFloat = CallStatus.compactSamples.map { sample in
        let font = NSFont.monospacedDigitSystemFont(ofSize: 13, weight: .regular)
        return ceil((sample as NSString).size(withAttributes: [.font: font]).width)
    }.max().map { $0 + 7 } ?? 0

    private static func measure(_ text: String, size: CGFloat, weight: NSFont.Weight, tracking: CGFloat = 0) -> CGFloat {
        (text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: size, weight: weight),
                                                 .kern: tracking]).width
    }
}

/// Animate the preferred size while honoring the pane's current bounds during a live resize.
private struct ConversationBarWidth: AnimatableModifier {
    var preferred: CGFloat
    let limit: CGFloat

    var animatableData: CGFloat {
        get { preferred }
        set { preferred = newValue }
    }

    func body(content: Content) -> some View {
        content.frame(width: max(0, min(limit, preferred)))
    }
}

struct ConversationBar: View {
    static let topInset: CGFloat = 25
    /// Gap between the name bar and a call bar parked under it.
    static let detachedGap: CGFloat = 8
    /// From the parked call bar's slot up to the name bar's: a name bar's height plus the gap.
    static let handoffDistance: CGFloat = 44 + detachedGap

    let chat: Chat?
    let call: CallViewState?
    let model: ChatModel
    let paneWidth: CGFloat
    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion
    /// Whether the last frame showed a call, to tell "the call just left this bar" apart
    /// from an ordinary change of conversation.
    @State private var hadCall = false

    /// The one update where a call has just left this bar (ended or moved to another
    /// conversation). The bar's own changes wait for the call controls to clear first.
    private var returning: Bool { call == nil && hadCall }

    var body: some View {
        let limit = max(0, paneWidth - (paneWidth >= 64 ? 16 : 0))
        let layout = ConversationBarLayout(chat: chat, call: call, availableWidth: limit)
        let spring = motion.allowsMovement ? Animation.spring(duration: motion.duration(0.27), bounce: 0.02) : nil
        let resize = returning ? spring?.delay(motion.duration(0.06)) : spring

        bar(layout)
            .frame(height: layout.height)
            .modifier(ConversationBarWidth(preferred: layout.width, limit: limit))
        .animation(resize, value: layout)
        .onChange(of: call != nil, initial: true) { _, inCall in hadCall = inCall }
    }

    private func bar(_ layout: ConversationBarLayout) -> some View {
        let inCall = call != nil
        let ending = call?.phase == .ending
        let transition = motion.callItemTransition.animation(motion.callItemAnimation)
        // After a call, the name comes back once the call's own controls are on their way out.
        let nameTransition = returning
            ? AnyTransition.asymmetric(
                insertion: motion.callItemTransition.animation(motion.callItemAnimation?.delay(motion.duration(0.1))),
                removal: transition)
            : transition
        let showsDetails = layout.detail == .full
        return ZStack {
            ZStack {
                Capsule()
                    .fill(inCall ? Stage.background : tokens.elevated)
                    .shadow(color: .black.opacity(tokens.dark ? 0.25 : 0.06), radius: 2, y: 2)
                    .shadow(color: .black.opacity(inCall || tokens.dark ? 0.25 : 0.06), radius: 4, y: 6)
                Capsule()
                    .strokeBorder(inCall ? .white.opacity(0.1) : tokens.ring, lineWidth: 1)
            }
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .animation(returning ? motion.easeOut(0.22)?.delay(motion.duration(0.06)) : motion.easeOut(0.18),
                       value: inCall)

            if layout.detail == .menu {
                if let call {
                    callMenu(call, showsStatus: layout.width >= 100)
                } else if let chat {
                    ConversationIdentity(chat: chat, model: model, showsName: false, menuOnly: true)
                }
            } else {
                HStack(spacing: showsDetails ? 12 : 8) {
                    ZStack(alignment: .leading) {
                        if let call {
                            CompactCallIdentity(call: call, showsDetails: showsDetails)
                                .frame(maxHeight: .infinity)
                                .contentShape(Rectangle())
                                .onTapGesture(count: 2) { model.callMinimized = false }
                                .transition(transition)
                        } else if let chat {
                            ConversationIdentity(chat: chat, model: model, showsName: showsDetails)
                                .id(chat.id)
                                .transition(nameTransition)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .animation(motion.callItemAnimation, value: inCall)
                    .animation(motion.callItemAnimation, value: chat?.id)

                    HStack(spacing: 4) {
                        if let call, showsDetails {
                            // While the call ends the controls hold their look beside
                            // "Kết thúc…" and stop taking clicks; they leave with the bar.
                            let live = call.phase == .connected || (ending && call.connectedAt != nil)
                            StageButton(symbol: call.microphone ? "mic.fill" : "mic.slash.fill",
                                        title: call.microphone ? "Tắt micrô" : "Bật micrô",
                                        size: 30, selected: !call.microphone, enabled: live) {
                                Task { await model.toggleMedia(camera: false) }
                            }
                            .allowsHitTesting(!ending)
                            .transition(transition)
                            if call.video {
                                StageButton(symbol: call.camera ? "video.fill" : "video.slash.fill",
                                            title: call.camera ? "Tắt camera" : "Bật camera",
                                            size: 30, selected: !call.camera,
                                            enabled: live && (model.videoAvailable || model.demo)) {
                                    Task { await model.toggleMedia(camera: true) }
                                }
                                .allowsHitTesting(!ending)
                                .transition(transition)
                            }
                        }
                        CallBarButton(slot: .voice, inCall: inCall, ending: ending) {
                            if inCall { model.callMinimized = false }
                            else if let chat { Task { await model.startCall(chat: chat, video: false) } }
                        }
                        CallBarButton(slot: .video, inCall: inCall, ending: ending) {
                            if inCall { model.endCall() }
                            else if let chat { Task { await model.startCall(chat: chat, video: true) } }
                        }
                        .disabled(call?.phase == .ending)
                    }
                }
                .padding(.horizontal, inCall ? (showsDetails ? 12 : 8) : 4)
            }
        }
    }

    private func callMenu(_ call: CallViewState, showsStatus: Bool) -> some View {
        Menu {
            Button("Mở cuộc gọi") { model.callMinimized = false }
            Button(call.microphone ? "Tắt micrô" : "Bật micrô") {
                Task { await model.toggleMedia(camera: false) }
            }
            .disabled(call.phase != .connected)
            if call.video {
                Button(call.camera ? "Tắt camera" : "Bật camera") {
                    Task { await model.toggleMedia(camera: true) }
                }
                .disabled(call.phase != .connected || !(model.videoAvailable || model.demo))
            }
            Divider()
            Button("Kết thúc cuộc gọi", role: .destructive, action: model.endCall)
                .disabled(call.phase == .ending)
        } label: {
            HStack(spacing: 6) {
                if showsStatus {
                    CallStatus(call: call, compact: true)
                        .lineLimit(1)
                        .minimumScaleFactor(0.75)
                }
                Image(systemName: "ellipsis.circle")
            }
            .font(.system(size: 13, weight: .medium))
            .foregroundStyle(.white)
            .padding(.horizontal, 6)
            .frame(height: 36)
            .contentShape(Capsule())
        }
        .menuStyle(.button)
        .buttonStyle(.plain).interactivePointer()
        .menuIndicator(.hidden)
        .accessibilityLabel("Cuộc gọi với \(call.name)")
    }
}

/// The connected video call's picture, under whichever bar holds the call. The pane keeps
/// one of these rather than one per bar, so moving the call between conversations moves
/// the picture with it.
struct CallVideoSlot: View {
    let call: CallViewState
    let model: ChatModel
    let paneWidth: CGFloat

    var body: some View {
        let limit = max(0, paneWidth - (paneWidth >= 64 ? 16 : 0))
        let layout = ConversationBarLayout(chat: nil, call: call, availableWidth: limit)
        if call.video, layout.detail != .menu {
            CompactVideoPreview(call: call, model: model)
                .modifier(ConversationBarWidth(preferred: layout.width, limit: limit))
        }
    }
}

private struct CompactVideoPreview: View {
    let call: CallViewState
    let model: ChatModel
    @Environment(\.appMotion) private var motion

    var body: some View {
        let frame = model.callMinimized && call.phase == .connected ? model.remoteFrame : nil
        let shape = RoundedRectangle(cornerRadius: 18, style: .continuous)
        VStack(spacing: 0) {
            if let frame {
                Button { model.callMinimized = false } label: {
                    Color.black
                        .aspectRatio(16.0 / 9, contentMode: .fit)
                        .overlay {
                            Image(nsImage: frame).resizable().scaledToFit()
                        }
                        .clipShape(shape)
                        .overlay { shape.strokeBorder(.white.opacity(0.14), lineWidth: 1) }
                        .contentShape(shape)
                }
                .buttonStyle(.plain).interactivePointer()
                .shadow(color: .black.opacity(0.16), radius: 6, y: 3)
                .help("Mở cuộc gọi video")
                .accessibilityLabel("Mở video của \(call.name)")
                .padding(.top, 6)
                .transition(motion.callVideoTransition)
            }
        }
        .animation(frame != nil || !motion.allowsMovement ? motion.callVideoAnimation : motion.easeOut(0.24),
                   value: frame != nil)
    }
}

private struct ConversationIdentity: View {
    static let nameTracking: CGFloat = -0.28
    let chat: Chat
    let model: ChatModel
    let showsName: Bool
    var menuOnly = false
    @Environment(\.tokens) private var tokens
    @State private var identityHovered = false

    var body: some View {
        HStack(spacing: 12) {
            Menu {
                ConversationMenu(chat: chat, model: model)
                if menuOnly {
                    Divider()
                    Button("Gọi thoại") { Task { await model.startCall(chat: chat, video: false) } }
                    Button("Gọi video") { Task { await model.startCall(chat: chat, video: true) } }
                }
            } label: {
                HStack(spacing: 12) {
                    ChatAvatar(chat: chat, model: model, size: 28)
                    if showsName {
                        HStack(spacing: 4) {
                            Text(chat.name)
                                .tracking(Self.nameTracking)
                                .textStyle(TextStyle.list.weight(.medium))
                                .foregroundStyle(tokens.text)
                                .fadeTruncation()
                            IconView(icon: .chevronDown, size: 24).foregroundStyle(tokens.secondary)
                        }
                        .transition(.opacity)
                    }
                }
                .padding(.horizontal, 6)
                .padding(.vertical, 4)
                .background(identityHovered ? tokens.pillActive : .clear, in: Capsule())
                .contentShape(Capsule())
            }
            .menuStyle(.button)
            .buttonStyle(.plain).interactivePointer()
            .menuIndicator(.hidden)
            .onHover { identityHovered = $0 }
            .accessibilityLabel(chat.name)
            .help(chat.name)
            if showsName {
                Color.clear.frame(width: 0, height: 24)
                    .overlay {
                        if let divider = Icon.conversationDivider.nsImage {
                            Image(nsImage: divider)
                                .renderingMode(.template)
                                .foregroundStyle(tokens.pillDivider)
                                .frame(width: 24, height: 1)
                                .rotationEffect(.degrees(90))
                        }
                    }
                    .accessibilityHidden(true)
                    .allowsHitTesting(false)
                    .transition(.opacity)
            }
        }
    }
}

private struct CompactCallIdentity: View {
    let call: CallViewState
    let showsDetails: Bool

    var body: some View {
        HStack(spacing: 10) {
            if showsDetails {
                CallPhaseDot(phase: call.phase)
                    .transition(.opacity)
                Image(systemName: call.video ? "video.fill" : "phone.fill").font(.system(size: 12))
                    .accessibilityHidden(true)
                    .transition(.opacity)
                Text(call.name).font(.system(size: 13, weight: .semibold))
                    .fadeTruncation()
                    .transition(.opacity)
            }
            CallStatus(call: call, compact: true).font(.system(size: 13)).opacity(0.8)
                .lineLimit(1)
                .minimumScaleFactor(0.75)
                .frame(width: showsDetails ? ConversationBarLayout.statusWidth : nil,
                       alignment: .trailing)
                .layoutPriority(1)
        }
        .frame(maxWidth: .infinity, alignment: showsDetails ? .leading : .center)
        .foregroundStyle(.white)
        .help(call.name)
        .padding(.leading, 2)
    }
}

/// The call's phase at a glance: dim while connecting, a soft pulse while it rings,
/// green once connected, faded while it ends. Reduce Motion keeps the colours, not the pulse.
private struct CallPhaseDot: View {
    let phase: CallViewState.Phase
    @Environment(\.appMotion) private var motion

    var body: some View {
        ZStack {
            if phase == .ringing && motion.allowsMovement {
                DotPulse(period: motion.duration(1.4))
                    .transition(.opacity)
            }
            Circle().fill(color)
        }
        .frame(width: 8, height: 8)
        .animation(motion.easeOut(0.2), value: phase)
        .accessibilityHidden(true)
    }

    private var color: Color {
        switch phase {
        case .connected: Stage.accept
        case .ringing: .white.opacity(0.9)
        case .ending: .white.opacity(0.25)
        case .incoming, .connecting: .white.opacity(0.5)
        }
    }
}

/// One halo at a time leaves the dot and fades as it spreads, like a ring tone.
private struct DotPulse: View {
    let period: Double
    @State private var spread = false

    var body: some View {
        Circle()
            .fill(.white.opacity(0.45))
            .scaleEffect(spread ? 2.6 : 1)
            .opacity(spread ? 0 : 1)
            .onAppear {
                withAnimation(.easeOut(duration: period).repeatForever(autoreverses: false)) { spread = true }
            }
    }
}

private struct CallBarButton: View {
    enum Slot {
        case voice, video
    }

    let slot: Slot
    let inCall: Bool
    var ending = false
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion
    @State private var hovered = false

    /// Whether this slot still shows its call control. While a call ends both stay up (the
    /// end button held pressed) and leave together with the rest of the call.
    private var callUp: Bool { inCall }

    private var title: String {
        switch (slot, inCall) {
        case (.voice, false): "Gọi thoại"
        case (.video, false): "Gọi video"
        case (.voice, true): "Mở cuộc gọi"
        case (.video, true): "Kết thúc cuộc gọi"
        }
    }

    var body: some View {
        Button(action: action) {
            ZStack {
                Circle()
                    .fill(hovered && !inCall ? tokens.iconButtonFill : .clear)
                    .frame(width: 32, height: 32)
                    .animation(motion.feedback, value: inCall)

                // The control's disc and glyph leave together: it shrinks into the bar
                // instead of its colour switching off in one frame.
                ZStack {
                    Circle()
                        .fill(callFill)
                        .frame(width: 26, height: 26)
                    Image(systemName: slot == .voice ? "arrow.up.left.and.arrow.down.right" : "phone.down.fill")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.white)
                }
                .scaleEffect(motion.allowsMovement ? (callUp ? (ending && slot == .video ? 0.86 : 1) : 0.6) : 1)
                .blur(radius: callUp || !motion.allowsMovement ? 0 : 2)
                .opacity(callUp ? 1 : 0)
                .animation(discAnimation, value: callUp)
                .animation(motion.endPress, value: ending)
                .accessibilityHidden(true)

                IconView(icon: slot == .voice ? .conversationCall : .conversationVideo)
                    .foregroundStyle(hovered ? tokens.text : tokens.secondary)
                    .modifier(CallGlyphMorph(visible: !inCall, delay: 0.12))
            }
            .frame(width: 32, height: 32)
            .contentShape(Circle())
        }
        .buttonStyle(PressFeedback())
        .onHover { hovered = $0 }
        .help(title)
        .accessibilityLabel(title)
    }

    private var callFill: Color {
        if slot == .video { return Stage.end }
        return .white.opacity(hovered ? 0.22 : 0.12)
    }

    /// Arriving is quick; leaving matches the call's name and status, so the call's
    /// content clears as one.
    private var discAnimation: Animation? {
        callUp ? motion.feedback : motion.callItemAnimation
    }
}

private struct CallGlyphMorph: ViewModifier {
    let visible: Bool
    /// How long an appearing glyph waits, so it doesn't overlap the control leaving its place.
    var delay: Double = 0
    @Environment(\.appMotion) private var motion

    func body(content: Content) -> some View {
        let softened = !visible && motion.allowsMovement
        let base = motion.allowsMovement ? motion.easeOut(0.18) : motion.feedback
        content
            .blur(radius: softened ? 2 : 0)
            .opacity(visible ? 1 : 0)
            .animation(visible ? base?.delay(motion.duration(delay)) : base, value: visible)
            .accessibilityHidden(true)
    }
}

// MARK: - Demo

extension ChatModel {
    /// `--demo-call=voice|video|voice-elsewhere|video-elsewhere|incoming|incoming-voice` opens the demo on a simulated call, to review the
    /// call screen without a real one.
    func previewDemoCall() {
        guard demo, let chat = chats.first,
              let arg = CommandLine.arguments.first(where: { $0.hasPrefix("--demo-call=") }) else { return }
        switch arg.dropFirst("--demo-call=".count) {
        case "incoming", "incoming-voice":
            call = CallViewState(name: chat.name, threadId: chat.id, video: !arg.hasSuffix("incoming-voice"), phase: .incoming)
        case "video":
            simulateCall(chat: chat, video: true)
        case "voice-elsewhere", "video-elsewhere":
            // The call stays with the first chat while the second is open: two bars.
            simulateCall(chat: chat, video: arg.hasSuffix("video-elsewhere"))
            selectedID = chats.dropFirst().first?.id ?? chat.id
        default:
            simulateCall(chat: chat, video: false)
        }
    }

    /// In the offline demo, a call walks through connecting → ringing → connected.
    func simulateCall(chat: Chat, video: Bool) {
        guard call == nil else { return }
        remoteFrame = nil
        callMinimized = true
        let session = CallViewState(name: chat.name, threadId: chat.id, video: video, phase: .connecting, camera: video)
        call = session
        Task {
            try? await Task.sleep(for: .seconds(1.2))
            guard call?.id == session.id, call?.phase == .connecting else { return }
            call?.phase = .ringing
            try? await Task.sleep(for: .seconds(2))
            guard call?.id == session.id else { return }
            markCallConnected()
            if video {
                remoteFrame = NSImage(contentsOf: attachmentURL("demo-photo-0.png"))
            }
        }
    }
}

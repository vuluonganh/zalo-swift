import AppKit
import SwiftUI

// The design system of the desktop app (Figma "Ver 3"), shared with the egui build:
// Tailwind-neutral colours, the system font (SF Pro), the designer's outline icons, and the controls built from them.

// MARK: - Colour tokens

/// Colour themes. Each sets the accent and the colour of your own messages; surfaces, text
/// and the semantic colours (green calls, red danger) stay the system's in every theme.
nonisolated enum AppTheme: String, CaseIterable, Identifiable, Sendable {
    case system, neutral, ocean, grape, forest, sunset

    var id: String { rawValue }

    var title: String {
        switch self {
        case .system: "Hệ thống"
        case .neutral: "Trung tính"
        case .ocean: "Đại dương"
        case .grape: "Nho"
        case .forest: "Rừng"
        case .sunset: "Hoàng hôn"
        }
    }

    /// The theme colour in each appearance. Every one holds white text at a readable
    /// contrast; Neutral is near-black in light mode and near-white (with black text) in dark.
    var palette: (light: Color, dark: Color) {
        func rgb(_ hex: UInt32) -> Color {
            Color(red: Double(hex >> 16 & 0xFF) / 255, green: Double(hex >> 8 & 0xFF) / 255,
                  blue: Double(hex & 0xFF) / 255)
        }
        return switch self {
        case .system: (Color(nsColor: .controlAccentColor), Color(nsColor: .controlAccentColor))
        case .neutral: (rgb(0x1C1C1E), rgb(0xF2F2F7))
        case .ocean: (rgb(0x0068FF), rgb(0x2F7CF6))
        case .grape: (rgb(0x6E56CF), rgb(0x7C66DC))
        case .forest: (rgb(0x1F7A4A), rgb(0x23864F))
        case .sunset: (rgb(0xC2410C), rgb(0xD4561C))
        }
    }
}

/// The app's colours, built on Apple's system palette so both appearances, the user's
/// accent colour and Increase Contrast come from macOS itself.
///
/// Three rules keep colour meaningful:
/// - Neutrals carry structure. Surfaces, text and separators are the system's semantic
///   colours, never hand-picked grays.
/// - The accent means "you can act here or this is yours": primary buttons, selection,
///   switches, unread, focus. It follows the user's accent in System Settings.
/// - Blue, green and red keep their system meanings: your messages, a live call, and
///   destructive or failed.
nonisolated struct Tokens: Sendable {
    let dark: Bool
    var theme: AppTheme = .system

    private func pick(_ light: Color, _ darkValue: Color) -> Color { dark ? darkValue : light }

    private static func rgb(_ r: Double, _ g: Double, _ b: Double) -> Color {
        Color(red: r / 255, green: g / 255, blue: b / 255)
    }

    private static func system(_ color: NSColor) -> Color { Color(nsColor: color) }

    // Surfaces, back to front: sidebar, content, then what floats above the content.
    var sidebar: Color { Self.system(.windowBackgroundColor) }
    var canvas: Color { Self.system(.textBackgroundColor) }
    /// Pills, cards, menus and banners floating over the transcript. In dark mode they're
    /// lighter than the content behind them, the way macOS shows elevation.
    var elevated: Color { pick(.white, Self.rgb(44, 44, 46)) }

    // Fills for controls and states, from strongest to faintest.
    var iconButtonFill: Color { Self.system(.secondarySystemFill) }
    var menuHover: Color { Self.system(.tertiarySystemFill) }
    var pillActive: Color { Self.system(.tertiarySystemFill) }
    var searchFill: Color { Self.system(.quaternarySystemFill) }
    var rowHover: Color { Self.system(.quaternarySystemFill) }
    /// A conversation row selected while the window isn't key: the system's gray selection.
    var selected: Color { Self.system(.unemphasizedSelectedContentBackgroundColor) }
    /// A conversation row selected in the key window: the accent, with content in the
    /// accent's ink. Neutral keeps the gray selection so the sidebar stays monochrome.
    var emphasizesSelection: Bool { theme != .neutral }
    var selectedEmphasized: Color {
        theme == .system ? Self.system(.selectedContentBackgroundColor) : accent
    }
    var onSelected: Color { onAccent }
    var onSelectedSecondary: Color { onAccent.opacity(0.78) }

    var border: Color { Self.system(.separatorColor) }
    /// Structural rules that frame the sidebar (under the header, over the account footer,
    /// at a scrolled list's top). Opaque, so rows and fades passing beneath never show
    /// through: the gray of a separator on the sidebar, as one solid colour.
    var hairline: Color { pick(Self.rgb(229, 229, 234), Self.rgb(48, 48, 50)) }
    var pillDivider: Color { Self.system(.separatorColor) }
    /// Hairline around floating surfaces, a touch stronger than a separator so they hold
    /// their edge on both backgrounds.
    var ring: Color { pick(.black.opacity(0.10), .white.opacity(0.12)) }

    // Text, three levels only: primary, secondary, and placeholder or disabled.
    var text: Color { Self.system(.labelColor) }
    var secondary: Color { Self.system(.secondaryLabelColor) }
    var muted: Color { Self.system(.secondaryLabelColor) }
    var timestamp: Color { Self.system(.secondaryLabelColor) }
    var settingsText: Color { Self.system(.labelColor) }
    var placeholder: Color { Self.system(.placeholderTextColor) }
    var disabledGlyph: Color { Self.system(.tertiaryLabelColor) }

    // Bubbles: yours in the theme's colour, theirs in a quiet neutral, as in Messages. The
    // system theme keeps blue rather than following the accent so white text always reads.
    var bubbleOut: Color {
        theme == .system ? Self.system(.systemBlue) : (dark ? theme.palette.dark : theme.palette.light)
    }
    var bubbleOutText: Color { theme == .neutral && dark ? .black : .white }
    var bubbleIn: Color { pick(Self.rgb(233, 233, 235), Self.rgb(59, 59, 61)) }
    var bubbleInText: Color { Self.system(.labelColor) }

    // Actions.
    var accent: Color {
        theme == .system ? Self.system(.controlAccentColor) : (dark ? theme.palette.dark : theme.palette.light)
    }
    /// Text and glyphs on the accent: white, except on Neutral's near-white accent in dark mode.
    var onAccent: Color { theme == .neutral && dark ? .black : .white }
    var primary: Color { accent }
    var primaryHover: Color { accent.opacity(0.85) }
    var primaryText: Color { onAccent }
    var danger: Color { Self.system(.systemRed) }
    var success: Color { Self.system(.systemGreen) }
    var switchOn: Color { accent }
    var switchOff: Color { Self.system(.systemFill) }
    var unreadDot: Color { accent }
    var focusRing: Color {
        theme == .system ? Self.system(.keyboardFocusIndicatorColor) : accent.opacity(0.5)
    }

    /// Short-lived messages (toasts): an inverted neutral, so they read as system feedback
    /// rather than as something to press.
    var inverseFill: Color { pick(Self.rgb(28, 28, 30), Self.rgb(72, 72, 74)) }
    var inverseText: Color { .white }

    /// Monogram avatars use the Contacts gray gradient with white initials.
    var avatar: Color { pick(Self.rgb(152, 157, 170), Self.rgb(96, 99, 108)) }
    var avatarGradient: LinearGradient {
        LinearGradient(colors: dark ? [Self.rgb(110, 114, 124), Self.rgb(82, 85, 94)]
                                    : [Self.rgb(168, 173, 186), Self.rgb(134, 139, 151)],
                       startPoint: .top, endPoint: .bottom)
    }
}

// MARK: - Message cards

/// Calls, links and files are objects in the conversation, not speech, so they sit on a
/// raised card instead of a gray bubble. Each kind is named by a tinted glyph at its
/// leading edge, in the system colour that already means that thing: green for calls
/// (red when missed), blue for links, and a colour per file type, as in Finder.
extension Tokens {
    var card: Color { elevated }
    var link: Color {
        switch theme {
        case .system: Color(nsColor: .linkColor)
        case .neutral: text
        default: accent
        }
    }

    /// The soft wash behind a card's glyph.
    func tintFill(_ tint: Color) -> Color { tint.opacity(dark ? 0.22 : 0.13) }
}

struct MessageCardSurface: ViewModifier {
    @Environment(\.tokens) private var tokens

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: 16, style: .continuous)
        content
            .background(tokens.card, in: shape)
            .clipShape(shape)
            .overlay { shape.strokeBorder(tokens.ring, lineWidth: 1).allowsHitTesting(false) }
            .shadow(color: .black.opacity(tokens.dark ? 0 : 0.05), radius: 6, y: 2)
    }
}

extension View {
    func messageCard() -> some View { modifier(MessageCardSurface()) }
}

/// A card's kind at a glance: a 36 pt glyph on a wash of its colour.
struct CardGlyph: View {
    let symbol: String
    let tint: Color
    var round = false
    @Environment(\.tokens) private var tokens

    var body: some View {
        Image(systemName: symbol)
            .font(.system(size: 16, weight: .semibold))
            .foregroundStyle(tint)
            .frame(width: 36, height: 36)
            .background(tokens.tintFill(tint),
                        in: round ? AnyShape(Circle()) : AnyShape(RoundedRectangle(cornerRadius: 9, style: .continuous)))
            .accessibilityHidden(true)
    }
}

/// How a file is shown: Finder's colour for its type, an SF Symbol and a short label.
struct FileKind {
    let symbol: String
    let tint: Color
    let label: String

    init(name: String) {
        let ext = (name as NSString).pathExtension.lowercased()
        let kind: (String, NSColor) = switch ext {
        case "pdf": ("doc.richtext.fill", .systemRed)
        case "doc", "docx", "pages", "rtf": ("doc.text.fill", .systemBlue)
        case "xls", "xlsx", "csv", "numbers": ("tablecells.fill", .systemGreen)
        case "ppt", "pptx", "key": ("rectangle.on.rectangle.angled.fill", .systemOrange)
        case "zip", "rar", "7z", "tar", "gz": ("doc.zipper", .systemBrown)
        case "mp3", "m4a", "wav", "aac", "flac": ("waveform", .systemPink)
        case "mp4", "mov", "mkv", "avi": ("film.fill", .systemPurple)
        case "jpg", "jpeg", "png", "gif", "heic", "webp": ("photo.fill", .systemTeal)
        default: ("doc.fill", .systemGray)
        }
        symbol = kind.0
        tint = Color(nsColor: kind.1)
        label = ext.isEmpty ? "Tệp" : "Tệp \(ext.uppercased())"
    }
}

extension EnvironmentValues {
    @Entry var tokens = Tokens(dark: false)
}

// MARK: - Typography

/// One text style from the design: size, line height and weight, set in the system font
/// (SF Pro), which tracks itself for each size.
struct TextStyle {
    enum Weight { case regular, medium, semibold }

    var size: CGFloat
    var lineHeight: CGFloat
    var weight: Weight = .regular

    /// "Tin nhắn" / "Cài đặt": 20 / 30.
    static let title = TextStyle(size: 20, lineHeight: 30, weight: .semibold)
    /// Rows, search, names: 14 / 21.
    static let list = TextStyle(size: 14, lineHeight: 21)
    /// Bubbles and menus: 14 / 19.6.
    static let message = TextStyle(size: 14, lineHeight: 19.6)
    /// Timeline metadata: 12 / 16.
    static let caption = TextStyle(size: 12, lineHeight: 16)

    func weight(_ weight: Weight) -> TextStyle {
        var style = self
        style.weight = weight
        return style
    }

    var font: Font {
        let weight: Font.Weight = switch self.weight {
        case .regular: .regular
        case .medium: .medium
        case .semibold: .semibold
        }
        return Font.system(size: size, weight: weight)
    }

    /// The line box beyond SF's own line height (ascender + descender), as leading.
    var leading: CGFloat {
        let font = NSFont.systemFont(ofSize: size)
        return max(0, lineHeight - (font.ascender - font.descender + font.leading))
    }
}

private struct TextStyleModifier: ViewModifier {
    let style: TextStyle

    func body(content: Content) -> some View {
        // CSS splits the leading above and below each line: spacing between lines, and
        // half of it above the first and below the last.
        content
            .font(style.font)
            .lineSpacing(style.leading)
            .padding(.vertical, style.leading / 2)
    }
}

extension View {
    func textStyle(_ style: TextStyle) -> some View {
        modifier(TextStyleModifier(style: style))
    }
}

// MARK: - Icons

/// The designer's outline icons, bundled as SVG and drawn as template images so they
/// take the theme's colours.
enum Icon: String, CaseIterable {
    case call, video, settings, bell, brush, lock
    case chevronDown = "chevron-down"
    case conversationCall = "conversation-call"
    case conversationVideo = "conversation-video"
    case conversationDivider = "conversation-divider"
    case images = "composer-images"
    case paperclip = "composer-paperclip"
    case send = "composer-send"
    case userKey = "user-key"
    case lockClosed = "lock-closed"
    case crossSmall = "cross-small"

    @MainActor private static var cache: [Icon: NSImage] = [:]

    @MainActor var nsImage: NSImage? {
        if let image = Self.cache[self] { return image }
        guard let url = Bundle.main.resourceURL?
            .appendingPathComponent("icons/\(rawValue).svg"),
            let image = NSImage(contentsOf: url) else { return nil }
        image.isTemplate = true
        Self.cache[self] = image
        return image
    }
}

struct IconView: View {
    let icon: Icon
    var size: CGFloat = 20
    var flipped = false

    var body: some View {
        Group {
            if let image = icon.nsImage {
                Image(nsImage: image).resizable().renderingMode(.template)
            } else {
                Image(systemName: "questionmark.square.dashed").resizable()
            }
        }
        .frame(width: size, height: size)
        .scaleEffect(x: 1, y: flipped ? -1 : 1)
        .accessibilityHidden(true)
    }
}

// MARK: - Fade truncation

/// One line of text that never shows "…". It keeps its full width and, when it doesn't fit,
/// its end fades out under a short gradient, like Safari's tab titles. While a bar grows, a
/// name is uncovered letter by letter instead of flashing an ellipsis until there's room.
struct FadeTruncation: ViewModifier {
    var fade: CGFloat = 18
    @State private var natural: CGFloat = 0
    @State private var available: CGFloat = 0
    @Environment(\.appMotion) private var motion

    func body(content: Content) -> some View {
        let overflowing = natural > available + 0.5
        content
            .lineLimit(1)
            .fixedSize(horizontal: true, vertical: false)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { natural = $0 }
            .frame(maxWidth: .infinity, alignment: .leading)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { available = $0 }
            .mask {
                HStack(spacing: 0) {
                    Rectangle()
                    LinearGradient(colors: [.black, .clear], startPoint: .leading, endPoint: .trailing)
                        .frame(width: overflowing ? min(fade, available) : 0)
                }
                .animation(motion.easeOut(0.16), value: overflowing)
            }
    }
}

extension View {
    func fadeTruncation() -> some View { modifier(FadeTruncation()) }
}

// MARK: - Motion

struct AppMotion {
    var enabled = true
    var speed = 1.0
    var reduced = false

    var allowsMovement: Bool { enabled && !reduced }

    func duration(_ seconds: Double) -> Double {
        seconds / min(max(speed, 0.5), 2)
    }

    func easeOut(_ seconds: Double) -> Animation? {
        guard enabled else { return nil }
        return .timingCurve(0.22, 1, 0.36, 1, duration: duration(seconds))
    }

    var feedback: Animation? { easeOut(0.12) }
    var reveal: Animation? { easeOut(reduced ? 0.12 : 0.20) }
    var scroll: Animation? { allowsMovement ? easeOut(0.20) : nil }

    /// A short exit travels halfway back along the entrance path.
    func surface(x: CGFloat = 0, y: CGFloat = 0, scale: CGFloat = 1) -> AnyTransition {
        guard enabled else { return .identity }
        let enter = appearance(x: x, y: y, scale: scale)
        let exit = appearance(x: x / 2, y: y / 2, scale: (1 + scale) / 2)
        return .asymmetric(insertion: enter.animation(reveal), removal: exit.animation(easeOut(0.12)))
    }

    private func appearance(x: CGFloat, y: CGFloat, scale: CGFloat) -> AnyTransition {
        guard allowsMovement else { return .opacity }
        var transition = AnyTransition.opacity
        if x != 0 || y != 0 { transition = transition.combined(with: .offset(x: x, y: y)) }
        if scale != 1 { transition = transition.combined(with: .scale(scale: scale)) }
        return transition
    }
}

extension EnvironmentValues {
    @Entry var appMotion = AppMotion()
}

func withoutAnimation(_ action: () -> Void) {
    var transaction = Transaction()
    transaction.disablesAnimations = true
    withTransaction(transaction, action)
}

/// Press feedback affects only the label. The button stays in its original layout bounds.
struct PressFeedback: ButtonStyle {
    @Environment(\.appMotion) private var motion
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        let pressed = enabled && configuration.isPressed
        configuration.label
            .scaleEffect(pressed && motion.allowsMovement ? 0.97 : 1)
            .opacity(pressed ? 0.85 : 1)
            .animation(motion.feedback, value: pressed)
            .interactivePointer()
    }
}

// MARK: - Scroll edges

struct ListEdges: Equatable {
    var above = false
    var below = false
}

/// The edge of a list with more rows past it: a fade from the background (and a rule on
/// the edge, if asked for), on an eased curve so it melts into the rows instead of ending in a band.
struct ScrollEdgeFade: View {
    let edge: VerticalEdge
    let color: Color
    /// A rule on the edge itself, when nothing else draws one there.
    var line: Color? = nil
    var depth: CGFloat = 28

    var body: some View {
        VStack(spacing: 0) {
            if edge == .top, let line { Rectangle().fill(line).frame(height: 1) }
            LinearGradient(stops: stops, startPoint: edge == .top ? .top : .bottom,
                           endPoint: edge == .top ? .bottom : .top)
                .frame(height: depth)
            if edge == .bottom, let line { Rectangle().fill(line).frame(height: 1) }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    /// Opacity eases in and out from the edge inward (a smoothstep), so neither end of the
    /// fade shows a visible step the way a straight two-stop gradient does.
    private var stops: [Gradient.Stop] {
        (0...8).map { step in
            let t = Double(step) / 8
            let eased = 1 - t * t * (3 - 2 * t)
            return Gradient.Stop(color: color.opacity(eased), location: t)
        }
    }
}

// MARK: - Pointer

/// The pointer over something you can click. Every custom-drawn button, menu and card in
/// the app gets the pointing hand, so clickable reads the same everywhere; a disabled
/// control keeps the arrow, since nothing will happen. Selection lists (the chat list and
/// the settings sections) keep the arrow too, as macOS sidebars do, and text keeps the
/// I-beam.
struct InteractivePointer: ViewModifier {
    @Environment(\.isEnabled) private var enabled

    func body(content: Content) -> some View {
        content.pointerStyle(enabled ? .link : nil)
    }
}

extension View {
    func interactivePointer() -> some View { modifier(InteractivePointer()) }
}

/// Reveals a view in place without animating its parent layout.
struct RevealModifier: ViewModifier {
    var shouldReveal = true
    var travel = CGSize(width: 0, height: 4)
    var didAppear: () -> Void = {}
    @Environment(\.appMotion) private var motion
    @State private var shown = false

    func body(content: Content) -> some View {
        let visible = shown || !shouldReveal || !motion.enabled
        content
            .opacity(visible ? 1 : 0)
            .offset(visible || !motion.allowsMovement ? .zero : travel)
            .animation(motion.reveal, value: shown)
            .onAppear {
                guard shouldReveal, !shown else { return }
                shown = true
                didAppear()
            }
    }
}

// MARK: - Surfaces

/// The floating surface of the header pill, menus and the composer: a fill, a 1 pt ring
/// and two soft shadows (`0 2 4 -1` and `0 6 8 -1` at 6 %).
struct FloatingSurface<S: InsettableShape>: ViewModifier {
    let shape: S
    var fill: Color? = nil
    @Environment(\.tokens) private var tokens

    func body(content: Content) -> some View {
        content
            .background {
                shape
                    .fill(fill ?? tokens.elevated)
                    .shadow(color: .black.opacity(tokens.dark ? 0.25 : 0.06), radius: 2, y: 2)
                    .shadow(color: .black.opacity(tokens.dark ? 0.25 : 0.06), radius: 4, y: 6)
            }
            .overlay { shape.strokeBorder(tokens.ring, lineWidth: 1) }
    }
}

extension View {
    func floatingSurface<S: InsettableShape>(_ shape: S, fill: Color? = nil) -> some View {
        modifier(FloatingSurface(shape: shape, fill: fill))
    }

    /// The control surface of select boxes and buttons in settings: #FAFAFA, a ring and
    /// a small shadow.
    func controlSurface(radius: CGFloat, fill: Color) -> some View {
        modifier(ControlSurface(radius: radius, fill: fill))
    }
}

private struct ControlSurface: ViewModifier {
    let radius: CGFloat
    let fill: Color
    @Environment(\.tokens) private var tokens

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: radius)
        content
            .background {
                shape.fill(fill)
                    .shadow(color: .black.opacity(tokens.dark ? 0.2 : 0.06), radius: 2, y: 2)
            }
            .overlay { shape.strokeBorder(tokens.ring, lineWidth: 1) }
    }
}

// MARK: - Icon button

/// The one icon button: header calls, composer actions, the settings gear. Hover fills
/// instantly; becoming ready (a primary button enabled) fades on the app curve.
struct IconButton: View {
    enum Variant { case ghost, primary }

    let icon: Icon
    let title: String
    var size: CGFloat = 32
    var glyph: CGFloat = 20
    var radius: CGFloat? = 8
    var variant: Variant = .ghost
    var enabled = true
    var selected = false
    var tint: Color? = nil
    let action: () -> Void

    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            IconView(icon: icon, size: glyph)
                .foregroundStyle(foreground)
                .frame(width: size, height: size)
                .background { shape.fill(fill) }
                .contentShape(shape)
        }
        .buttonStyle(PressFeedback())
        .disabled(!enabled)
        .onHover { hovered = $0 }
        .animation(variant == .primary ? motion.feedback : nil, value: enabled)
        .help(title)
        .accessibilityLabel(title)
    }

    private var shape: AnyShape {
        if let radius { AnyShape(RoundedRectangle(cornerRadius: radius)) } else { AnyShape(Circle()) }
    }

    private var active: Bool { enabled && (hovered || selected) }

    private var fill: Color {
        switch variant {
        case .primary: enabled ? (hovered ? tokens.primaryHover : tokens.primary) : .clear
        case .ghost: active ? tokens.iconButtonFill : .clear
        }
    }

    private var foreground: Color {
        switch variant {
        case .primary: enabled ? tokens.primaryText : tokens.disabledGlyph
        case .ghost: enabled ? (active ? tokens.text : tint ?? tokens.secondary) : tokens.disabledGlyph
        }
    }
}

// MARK: - Avatar

struct Avatar: View {
    let name: String
    let size: CGFloat
    @Environment(\.tokens) private var tokens

    var body: some View {
        Text(initials)
            .font(TextStyle(size: size * 0.36, lineHeight: size, weight: .semibold).font)
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(tokens.avatarGradient, in: Circle())
            .accessibilityHidden(true)
    }

    private var initials: String {
        name.split(separator: " ").prefix(2).compactMap(\.first).map(String.init).joined().uppercased()
    }
}

// MARK: - Settings controls (Figma 702:2030)

enum SettingsLayout {
    static let rowHeight: CGFloat = 36
    static let rowGap: CGFloat = 16
    static let sectionGap: CGFloat = 24
}

struct SectionHeading: View {
    let title: String
    @Environment(\.tokens) private var tokens

    var body: some View {
        Text(title)
            .textStyle(TextStyle.list.weight(.medium))
            .foregroundStyle(tokens.settingsText)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.bottom, SettingsLayout.sectionGap)
    }
}

struct SectionRule: View {
    @Environment(\.tokens) private var tokens

    var body: some View {
        Rectangle().fill(tokens.border).frame(height: 1)
            .padding(.vertical, SettingsLayout.sectionGap)
    }
}

/// A fixed-size switch with a 24 pt knob travel and independent track feedback.
struct AppSwitch: View {
    @Binding var isOn: Bool
    let label: String
    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion

    var body: some View {
        Button {
            isOn.toggle()
        } label: {
            ZStack(alignment: .leading) {
                Capsule().fill(isOn ? tokens.switchOn : tokens.switchOff)
                    .animation(motion.feedback, value: isOn)
                Circle()
                    .fill(isOn ? tokens.onAccent : .white)
                    .shadow(color: .black.opacity(0.18), radius: 1, y: 0.5)
                    .frame(width: 20, height: 20)
                    .offset(x: isOn ? 26 : 2)
                    .animation(motion.scroll, value: isOn)
            }
            .frame(width: 48, height: 24)
            .contentShape(Capsule())
        }
        .buttonStyle(.plain).interactivePointer()
        .accessibilityLabel(label)
        .accessibilityValue(isOn ? "Bật" : "Tắt")
        .accessibilityAddTraits(.isToggle)
    }
}

struct ToggleRow: View {
    let label: String
    var description: String? = nil
    @Binding var isOn: Bool
    @Environment(\.tokens) private var tokens

    var body: some View {
        HStack(alignment: description == nil ? .center : .top, spacing: 20) {
            VStack(alignment: .leading, spacing: 4) {
                Text(label).textStyle(.list).foregroundStyle(tokens.settingsText)
                if let description {
                    Text(description).textStyle(.list).foregroundStyle(tokens.muted)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 8) {
                Text(isOn ? "Bật" : "Tắt").textStyle(.list).foregroundStyle(tokens.settingsText)
                AppSwitch(isOn: $isOn, label: label)
            }
        }
        .frame(minHeight: SettingsLayout.rowHeight)
    }
}

/// A label with a select box that opens a native menu of `options`.
/// Settings row for the colour theme, laid out like the accent colour row in System
/// Settings: a dot per theme, and the chosen theme's name under them. Each dot shows the
/// colour your own messages take in the current appearance; "Hệ thống" shows the macOS
/// multicolour wheel, since it follows the accent chosen in System Settings.
struct ThemePicker: View {
    @Binding var selection: AppTheme
    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion

    var body: some View {
        HStack(alignment: .top, spacing: 20) {
            Text("Màu chủ đề").textStyle(.list).foregroundStyle(tokens.settingsText)
                .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: .trailing, spacing: 4) {
                HStack(spacing: 8) {
                    ForEach(AppTheme.allCases) { theme in
                        swatch(theme)
                    }
                }
                Text(selection.title).textStyle(.caption).foregroundStyle(tokens.secondary)
                    .contentTransition(.opacity)
                    .animation(motion.feedback, value: selection)
            }
            .fixedSize()
        }
        .padding(.top, 6)
    }

    private func swatch(_ theme: AppTheme) -> some View {
        let chosen = selection == theme
        return Button {
            withAnimation(motion.reveal) { selection = theme }
        } label: {
            ZStack {
                Group {
                    if theme == .system {
                        Circle().fill(AngularGradient(colors: [.blue, .purple, .pink, .red, .orange,
                                                               .yellow, .green, .blue],
                                                      center: .center))
                    } else {
                        Circle().fill(Tokens(dark: tokens.dark, theme: theme).bubbleOut)
                    }
                }
                .overlay { Circle().strokeBorder(tokens.ring, lineWidth: 1) }
                .frame(width: 20, height: 20)
                // The chosen dot gets a ring with a gap, like System Settings.
                Circle()
                    .strokeBorder(tokens.text.opacity(chosen ? 0.85 : 0), lineWidth: 2)
                    .frame(width: 28, height: 28)
                    .animation(motion.feedback, value: chosen)
            }
            .frame(width: 28, height: 28)
            .contentShape(Circle())
        }
        .buttonStyle(PressFeedback())
        .help(theme.title)
        .accessibilityLabel(theme.title)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

struct SelectRow: View {
    let label: String
    let options: [(id: String, title: String)]
    @Binding var selection: String
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        HStack(spacing: 20) {
            Text(label).textStyle(.list).foregroundStyle(tokens.settingsText)
                .frame(maxWidth: .infinity, alignment: .leading)
            Menu {
                ForEach(options, id: \.id) { option in
                    Button(option.title) { selection = option.id }
                }
            } label: {
                HStack(spacing: 8) {
                    Text(options.first { $0.id == selection }?.title ?? selection)
                        .textStyle(.list).foregroundStyle(tokens.settingsText)
                    IconView(icon: .chevronDown, size: 24).foregroundStyle(tokens.secondary)
                }
                .padding(.leading, 12).padding(.trailing, 8)
                .frame(height: SettingsLayout.rowHeight)
                .controlSurface(radius: 8, fill: hovered ? tokens.menuHover : tokens.searchFill)
                .contentShape(Rectangle())
            }
            .menuStyle(.button)
            .buttonStyle(.plain).interactivePointer()
            .menuIndicator(.hidden)
            .fixedSize()
            .onHover { hovered = $0 }
        }
        .frame(minHeight: SettingsLayout.rowHeight)
    }
}

/// A 36 pt button on the control surface: the everyday action, or red for leaving.
struct SettingsButton: View {
    let title: String
    var danger = false
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Text(title).textStyle(.list)
                .foregroundStyle(danger ? tokens.danger : tokens.settingsText)
                .padding(.horizontal, 12)
                .frame(height: SettingsLayout.rowHeight)
                .controlSurface(radius: 8, fill: hovered ? tokens.menuHover : tokens.searchFill)
                .contentShape(Rectangle())
        }
        .buttonStyle(PressFeedback())
        .onHover { hovered = $0 }
    }
}

/// A navigation row of the settings window: 20 pt icon, 8 pt gap, 14 / 21 label, 10 pt
/// padding, #F4F4F4 under the selected or hovered row.
struct NavRow: View {
    let icon: Icon
    let title: String
    let selected: Bool
    let action: () -> Void
    @Environment(\.tokens) private var tokens
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                IconView(icon: icon, size: 20)
                Text(title).textStyle(.list)
                Spacer(minLength: 0)
            }
            .foregroundStyle(tokens.settingsText)
            .padding(10)
            .background(selected || hovered ? tokens.menuHover : .clear, in: RoundedRectangle(cornerRadius: 8))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovered = $0 }
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

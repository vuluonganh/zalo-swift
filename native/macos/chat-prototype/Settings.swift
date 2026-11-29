import AppKit
import SwiftUI

// Batch 4 of the egui port: saved accounts, app lock, notification preferences, proxy,
// local data, disappearing messages, deleting conversations, and drafts that survive a
// restart.

nonisolated struct LockState: Decodable, Sendable, Equatable {
    let enabled: Bool
    let custom: Bool
    let idleSecs: Int
    let lockOnSleep: Bool
    let hideNotifications: Bool
}

nonisolated struct SavedAccount: Decodable, Sendable, Identifiable, Equatable {
    let userId: String
    let name: String
    let phone: String?
    let isCurrent: Bool
    var id: String { userId }
}

/// egui's disappearing-message choices.
let vanishChoices: [(seconds: Int, title: String)] = [
    (3600, "1 giờ"), (86_400, "1 ngày"), (604_800, "7 ngày"), (1_209_600, "14 ngày"),
]

/// Notification preferences, kept per Mac.
enum NotificationPrefs {
    static var enabled: Bool {
        get { UserDefaults.standard.object(forKey: "notify") as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: "notify") }
    }
    static var preview: Bool {
        get { UserDefaults.standard.object(forKey: "notifyPreview") as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: "notifyPreview") }
    }
    static var sound: Bool {
        get { UserDefaults.standard.object(forKey: "notifySound") as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: "notifySound") }
    }
}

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

    // MARK: Accounts

    func loadAccounts() {
        guard !demo else { return }
        send("accounts")
    }

    func switchAccount(_ account: SavedAccount) {
        guard live(), !account.isCurrent else { return }
        selectedID = nil
        send("switch_account") { $0.userId = account.userId }
    }

    func removeAccount(_ account: SavedAccount) {
        guard live() else { return }
        send("remove_account") { $0.userId = account.userId }
    }

    // MARK: App lock

    func refreshLock() {
        guard !demo else { return }
        send("lock_status")
    }

    func enableLock(passcode: String, custom: Bool) {
        guard live() else { return }
        send("lock_enable") { $0.passcode = passcode; $0.custom = custom }
    }

    func disableLock(passcode: String) {
        guard live() else { return }
        send("lock_disable") { $0.passcode = passcode }
    }

    func setLockPreferences(idle: Int, onSleep: Bool, hideNotifications: Bool) {
        guard live() else { return }
        send("lock_preferences") {
            $0.idleSecs = idle
            $0.lockOnSleep = onSleep
            $0.hideNotifications = hideNotifications
        }
    }

    func unlock(passcode: String) {
        lockMessage = nil
        send("lock_verify") { $0.passcode = passcode }
    }

    func lockNow() {
        guard lock?.enabled == true else { return }
        locked = true
        viewer = nil
    }

    /// Locks after the chosen idle time; call on every user input.
    func noteActivity() {
        lastActivity = Date()
    }

    func checkIdle() {
        guard let lock, lock.enabled, lock.idleSecs > 0, !locked else { return }
        if Date().timeIntervalSince(lastActivity) >= Double(lock.idleSecs) { lockNow() }
    }

    // MARK: Connection and data

    func applyProxy(_ url: String) {
        guard live() else { return }
        UserDefaults.standard.set(url, forKey: "proxy")
        send("set_proxy") { $0.url = url }
    }

    func wipeData() {
        guard live() else { return }
        send("wipe_data")
        drafts = [:]
        UserDefaults.standard.removeObject(forKey: "drafts")
    }

    // MARK: Conversations

    func setVanish(_ chat: Chat, seconds: Int) {
        guard live() else { return }
        send("set_vanish") { $0.threadId = chat.id; $0.duration = seconds }
    }

    func deleteConversation(_ chat: Chat) {
        guard live() else { return }
        if selectedID == chat.id { selectedID = chats.first { $0.id != chat.id }?.id }
        infoOpen = false
        send("delete_thread") { $0.threadId = chat.id }
    }

    // MARK: Drafts

    func restoreDrafts() {
        guard !demo, let saved = UserDefaults.standard.dictionary(forKey: "drafts") as? [String: String] else { return }
        for (thread, text) in saved where drafts[thread] == nil { drafts[thread] = text }
    }

    func persistDrafts() {
        guard !demo else { return }
        UserDefaults.standard.set(drafts.filter { !$0.value.isEmpty }, forKey: "drafts")
    }
}

// MARK: - Lock screen

/// Covers the window while the app is locked.
struct LockScreen: View {
    let model: ChatModel
    @State private var passcode = ""
    @FocusState private var focused: Bool
    @Environment(\.tokens) private var tokens

    var body: some View {
        ZStack {
            Rectangle().fill(tokens.canvas).ignoresSafeArea()
            VStack(spacing: 14) {
                IconView(icon: .lockClosed, size: 36).foregroundStyle(tokens.text)
                    .frame(width: 64, height: 64)
                    .background(tokens.bubbleIn, in: RoundedRectangle(cornerRadius: 18))
                Text("Zalo đang khoá").textStyle(.title).foregroundStyle(tokens.text)
                Text(model.lock?.custom == true ? "Nhập mật mã để mở khoá." : "Nhập mã PIN 4 số để mở khoá.")
                    .textStyle(.list).foregroundStyle(tokens.muted)
                SecureField("", text: $passcode, prompt: Text("Mật mã").foregroundStyle(tokens.muted))
                    .textFieldStyle(.plain).textStyle(.list)
                    .multilineTextAlignment(.center)
                    .focused($focused)
                    .onSubmit(submit)
                    .padding(.horizontal, 12).frame(width: 220, height: 40)
                    .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 10))
                    .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(tokens.border, lineWidth: 1) }
                if let message = model.lockMessage {
                    Text(message).textStyle(.caption).foregroundStyle(tokens.danger)
                }
                PillButton(title: "Mở khoá", prominent: true, action: submit)
            }
        }
        .onAppear { focused = true }
        .onChange(of: model.lockMessage) { passcode = "" }
        .accessibilityAddTraits(.isModal)
    }

    private func submit() {
        guard !passcode.isEmpty else { return }
        model.unlock(passcode: passcode)
    }
}

// MARK: - Settings pages

struct AccountsSection: View {
    let model: ChatModel
    @Environment(\.tokens) private var tokens

    var body: some View {
        SectionHeading(title: "Tài khoản đã lưu").padding(.top, SettingsLayout.sectionGap)
            .padding(.bottom, -SettingsLayout.rowGap)
        if model.accounts.isEmpty {
            Text("Chỉ có tài khoản đang dùng.").textStyle(.list).foregroundStyle(tokens.muted)
        }
        ForEach(model.accounts) { account in
            HStack(spacing: 12) {
                Avatar(name: account.name, size: 32)
                VStack(alignment: .leading, spacing: 0) {
                    Text(account.name).textStyle(TextStyle.list.weight(.medium)).foregroundStyle(tokens.settingsText)
                    if let phone = account.phone, !phone.isEmpty {
                        Text(phone).textStyle(.caption).foregroundStyle(tokens.muted)
                    }
                }
                Spacer()
                if account.isCurrent {
                    Text("Đang dùng").textStyle(.caption).foregroundStyle(tokens.muted)
                } else {
                    SettingsButton(title: "Chuyển sang") { model.switchAccount(account) }
                    IconButton(icon: .crossSmall, title: "Xoá tài khoản đã lưu", glyph: 20) {
                        model.removeAccount(account)
                    }
                }
            }
        }
        SettingsButton(title: "Thêm tài khoản") { model.addAccount() }
    }
}

struct NotificationSettings: View {
    @State private var enabled = NotificationPrefs.enabled
    @State private var preview = NotificationPrefs.preview
    @State private var sound = NotificationPrefs.sound

    var body: some View {
        SectionHeading(title: "Thông báo").padding(.bottom, -SettingsLayout.rowGap)
        ToggleRow(label: "Hiện thông báo tin nhắn mới", isOn: $enabled)
            .onChange(of: enabled) { NotificationPrefs.enabled = enabled }
        ToggleRow(label: "Hiện nội dung tin nhắn",
                  description: "Khi tắt, thông báo chỉ ghi tên cuộc trò chuyện.", isOn: $preview)
            .onChange(of: preview) { NotificationPrefs.preview = preview }
        ToggleRow(label: "Âm thanh", isOn: $sound)
            .onChange(of: sound) { NotificationPrefs.sound = sound }
        SettingsButton(title: "Mở Cài đặt thông báo của macOS") {
            NSWorkspace.shared.open(URL(string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension")!)
        }
    }
}

struct PrivacySettings: View {
    let model: ChatModel
    @State private var passcode = ""
    @State private var custom = false
    @Environment(\.tokens) private var tokens

    var body: some View {
        SectionHeading(title: "Khoá ứng dụng").padding(.bottom, -SettingsLayout.rowGap)
        if let lock = model.lock, lock.enabled {
            Text("Khoá ứng dụng đang bật.").textStyle(.list).foregroundStyle(tokens.settingsText)
            SelectRow(label: "Tự khoá khi không dùng", options: [
                (id: "0", title: "Không"), (id: "300", title: "5 phút"),
                (id: "900", title: "15 phút"), (id: "1800", title: "30 phút"),
            ], selection: Binding(get: { "\(lock.idleSecs)" }, set: {
                model.setLockPreferences(idle: Int($0) ?? 0, onSleep: lock.lockOnSleep,
                                         hideNotifications: lock.hideNotifications)
            }))
            ToggleRow(label: "Khoá khi máy ngủ", isOn: Binding(get: { lock.lockOnSleep }, set: {
                model.setLockPreferences(idle: lock.idleSecs, onSleep: $0, hideNotifications: lock.hideNotifications)
            }))
            ToggleRow(label: "Ẩn nội dung thông báo khi khoá", isOn: Binding(get: { lock.hideNotifications }, set: {
                model.setLockPreferences(idle: lock.idleSecs, onSleep: lock.lockOnSleep, hideNotifications: $0)
            }))
            HStack(spacing: 8) {
                SettingsButton(title: "Khoá ngay") { model.lockNow() }
                passcodeField
                SettingsButton(title: "Tắt khoá", danger: true) {
                    model.disableLock(passcode: passcode)
                    passcode = ""
                }
                .disabled(passcode.isEmpty)
            }
        } else {
            Text("Yêu cầu mật mã mỗi khi mở Zalo hoặc sau một thời gian không dùng.")
                .textStyle(.list).foregroundStyle(tokens.muted)
                .fixedSize(horizontal: false, vertical: true)
            ToggleRow(label: "Dùng mật mã tuỳ chọn", description: "Từ 4 đến 32 ký tự thay cho mã PIN 4 số.",
                      isOn: $custom)
            HStack(spacing: 8) {
                passcodeField
                SettingsButton(title: "Bật khoá") {
                    model.enableLock(passcode: passcode, custom: custom)
                    passcode = ""
                }
                .disabled(!valid)
            }
        }
        if let message = model.lockMessage {
            Text(message).textStyle(.caption).foregroundStyle(tokens.danger)
        }
    }

    private var valid: Bool {
        custom ? (4...32).contains(passcode.count) : passcode.count == 4 && passcode.allSatisfy(\.isASCII) && passcode.allSatisfy(\.isNumber)
    }

    private var passcodeField: some View {
        SecureField("", text: $passcode, prompt: Text(custom ? "Mật mã" : "Mã PIN").foregroundStyle(tokens.muted))
            .textFieldStyle(.plain).textStyle(.list)
            .padding(.horizontal, 12).frame(width: 160, height: 36)
            .controlSurface(radius: 8, fill: tokens.searchFill)
    }
}

struct ConnectionSettings: View {
    let model: ChatModel
    @State private var proxy = UserDefaults.standard.string(forKey: "proxy") ?? ""
    @State private var confirmWipe = false
    @Environment(\.tokens) private var tokens

    var body: some View {
        SectionHeading(title: "Kết nối").padding(.bottom, -SettingsLayout.rowGap)
        Text("Proxy HTTP hoặc SOCKS5, ví dụ socks5://127.0.0.1:1080. Để trống để kết nối trực tiếp.")
            .textStyle(.list).foregroundStyle(tokens.muted)
            .fixedSize(horizontal: false, vertical: true)
        HStack(spacing: 8) {
            TextField("", text: $proxy, prompt: Text("Không dùng proxy").foregroundStyle(tokens.muted))
                .textFieldStyle(.plain).textStyle(.list)
                .padding(.horizontal, 12).frame(height: 36)
                .controlSurface(radius: 8, fill: tokens.searchFill)
            SettingsButton(title: "Áp dụng") { model.applyProxy(proxy.trimmingCharacters(in: .whitespaces)) }
        }
        SectionRule().padding(.vertical, -SettingsLayout.rowGap)
        SectionHeading(title: "Dữ liệu trên máy").padding(.bottom, -SettingsLayout.rowGap)
        HStack(spacing: 20) {
            VStack(alignment: .leading, spacing: 4) {
                Text("Xoá dữ liệu và đăng xuất").textStyle(.list).foregroundStyle(tokens.settingsText)
                Text("Xoá tin nhắn, ảnh đã lưu và phiên đăng nhập của tài khoản này trên máy.")
                    .textStyle(.list).foregroundStyle(tokens.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }
            Spacer()
            SettingsButton(title: "Xoá dữ liệu", danger: true) { confirmWipe = true }
        }
        .confirmationDialog("Xoá toàn bộ dữ liệu trên máy?", isPresented: $confirmWipe) {
            Button("Xoá dữ liệu", role: .destructive) { model.wipeData() }
        } message: {
            Text("Không thể hoàn tác. Tin nhắn vẫn còn trên điện thoại và máy chủ Zalo.")
        }
    }
}

/// The disappearing-messages and delete items of a conversation menu.
struct ConversationDangerMenu: View {
    let chat: Chat
    let model: ChatModel

    var body: some View {
        Menu("Tin nhắn tự xoá") {
            Button(chat.vanish == nil ? "✓ Tắt" : "Tắt") { model.setVanish(chat, seconds: 0) }
            ForEach(vanishChoices, id: \.seconds) { choice in
                Button(chat.vanish == choice.seconds ? "✓ \(choice.title)" : choice.title) {
                    model.setVanish(chat, seconds: choice.seconds)
                }
            }
        }
        Button("Xoá cuộc trò chuyện…", role: .destructive) { model.confirmDelete = chat }
    }
}

// MARK: - App icon

/// The app icon the user picked. "Tự động" follows the system's light or dark appearance,
/// as macOS does for its own icons.
nonisolated enum AppIconChoice: String, CaseIterable, Identifiable, Sendable {
    case automatic, standard, dark, clearLight, clearDark, tintedLight, tintedDark

    var id: String { rawValue }

    var title: String {
        switch self {
        case .automatic: "Tự động"
        case .standard: "Mặc định"
        case .dark: "Tối"
        case .clearLight: "Trong suốt sáng"
        case .clearDark: "Trong suốt tối"
        case .tintedLight: "Nhuộm màu sáng"
        case .tintedDark: "Nhuộm màu tối"
        }
    }

    /// The image in Resources/AppIcons this choice shows.
    func file(systemDark: Bool) -> String {
        switch self {
        case .automatic: systemDark ? "Dark" : "Default"
        case .standard: "Default"
        case .dark: "Dark"
        case .clearLight: "ClearLight"
        case .clearDark: "ClearDark"
        case .tintedLight: "TintedLight"
        case .tintedDark: "TintedDark"
        }
    }
}

/// Puts the chosen icon in the Dock while the app runs. The bundle keeps the default icon
/// (changing the bundle itself would break its code signature), so Finder, Launchpad and a
/// Dock tile for a closed app show "Mặc định".
@MainActor
final class AppIconController {
    static let shared = AppIconController()

    private var choice = AppIconChoice.automatic
    private var images: [String: NSImage] = [:]
    private var observer: NSObjectProtocol?

    func apply(_ choice: AppIconChoice) {
        self.choice = choice
        if observer == nil {
            // "Tự động" follows the system appearance, which the Dock uses, not the app's own.
            observer = DistributedNotificationCenter.default().addObserver(
                forName: Notification.Name("AppleInterfaceThemeChangedNotification"), object: nil, queue: .main
            ) { _ in
                Task { @MainActor in AppIconController.shared.refresh() }
            }
        }
        refresh()
    }

    func image(_ file: String) -> NSImage? {
        if let cached = images[file] { return cached }
        let image = Bundle.main.url(forResource: file, withExtension: "png", subdirectory: "AppIcons")
            .flatMap(NSImage.init(contentsOf:))
        images[file] = image
        return image
    }

    private func refresh() {
        let file = choice.file(systemDark: Self.systemDark)
        // The default is the bundle icon already; nil hands the Dock back to it.
        NSApp.applicationIconImage = file == "Default" ? nil : image(file)
    }

    private static var systemDark: Bool {
        UserDefaults.standard.string(forKey: "AppleInterfaceStyle") == "Dark"
    }
}

/// Settings row for the app icon: the icons themselves to pick from, the chosen one's
/// name beside the label.
struct AppIconPicker: View {
    @Binding var selection: AppIconChoice
    @Environment(\.tokens) private var tokens
    @Environment(\.appMotion) private var motion

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Biểu tượng ứng dụng").textStyle(.list).foregroundStyle(tokens.settingsText)
                Spacer()
                Text(selection.title).textStyle(.caption).foregroundStyle(tokens.secondary)
                    .contentTransition(.opacity)
                    .animation(motion.feedback, value: selection)
            }
            HStack(spacing: 6) {
                ForEach(AppIconChoice.allCases) { choice in
                    tile(choice)
                }
            }
        }
        .padding(.vertical, 6)
    }

    private func tile(_ choice: AppIconChoice) -> some View {
        let chosen = selection == choice
        let shape = RoundedRectangle(cornerRadius: 12, style: .continuous)
        return Button {
            selection = choice
        } label: {
            ZStack {
                shape.strokeBorder(tokens.text.opacity(chosen ? 0.85 : 0), lineWidth: 2)
                    .animation(motion.feedback, value: chosen)
                preview(choice)
                    .frame(width: 44, height: 44)
            }
            .frame(width: 50, height: 50)
            .contentShape(shape)
        }
        .buttonStyle(PressFeedback())
        .help(choice.title)
        .accessibilityLabel(choice.title)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    @ViewBuilder
    private func preview(_ choice: AppIconChoice) -> some View {
        let icons = AppIconController.shared
        if choice == .automatic {
            // Half light, half dark: it changes with the system.
            ZStack {
                icon(icons.image("Default"))
                icon(icons.image("Dark"))
                    .mask(HStack(spacing: 0) { Color.clear; Color.black })
            }
        } else {
            icon(icons.image(choice.file(systemDark: false)))
        }
    }

    private func icon(_ image: NSImage?) -> some View {
        Group {
            if let image { Image(nsImage: image).resizable().interpolation(.high) } else { Color.clear }
        }
    }
}

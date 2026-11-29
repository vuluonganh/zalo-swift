import Foundation

nonisolated struct LiveCommand: Encodable, Sendable {
    let action: String
    var threadId: String?
    var messageId: String?
    var text: String?
    var video: Bool?
    var accept: Bool?
    var microphone: Bool?
    var camera: Bool?
    var enabled: Bool?
    /// `fetch_media`: "thumb", "full" or "avatar".
    var variant: String?
    /// `send_files`: absolute paths, sent with `caption`.
    var paths: [String]?
    var caption: String?
    var reaction: String?
    var targetId: String?
    var pin: Bool?
    var mute: Bool?
    var unread: Bool?
    var stickerId: UInt64?
    var cateId: UInt64?
    var stickerType: UInt32?
    var keyword: String?
    var path: String?
    var duration: Int?
    var phone: String?
    var userId: String?
    var pollId: String?
    var optionIds: [Int64]?
    var passcode: String?
    var custom: Bool?
    var idleSecs: Int?
    var lockOnSleep: Bool?
    var hideNotifications: Bool?
    var url: String?
    var password: String?
    var saved: Bool?
    var at: Int64?
    var userIds: [String]?
    var micDevice: String?
    var cameraDevice: String?
}

nonisolated struct LiveEvent: Decodable, Sendable {
    let event: String
    var name: String?
    var image: String?
    var chats: [Chat]?
    var removed: [String]?
    var threadId: String?
    var videoAvailable: Bool?
    var video: Bool?
    var state: String?
    var cancelled: Bool?
    var code: Int?
    var text: String?
    var path: String?
    var messageId: String?
    var variant: String?
    var packs: [StickerPack]?
    var items: [StickerItem]?
    var cateId: UInt64?
    var user: FoundUser?
    var members: [Member]?
    var profile: Profile?
    var poll: PollDetail?
    var options: [PollChoice]?
    var progress: Double?
    var lock: LockState?
    var accounts: [SavedAccount]?
    var link: LinkInfo?
    var savedItems: [SavedEntry]?
    var reminders: [ReminderEntry]?
    var posts: [TimelinePost]?
    var stats: ChatStats?
    var devices: Devices?
}

nonisolated struct LiveConnection: Sendable {
    let process: Process
    let output: FileHandle
    private let input: FileHandle
    private let writer = DispatchQueue(label: "local.zalo.swiftui.commands")

    @concurrent
    static func open(executable: URL, directory: URL) async throws -> Self {
        try FileManager.default.createDirectory(
            at: directory, withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700]
        )
        let process = Process()
        let commands = Pipe()
        let events = Pipe()
        process.executableURL = executable
        process.currentDirectoryURL = directory
        process.arguments = ["live"]
        process.standardOutput = events
        process.standardError = FileHandle.nullDevice
        process.standardInput = commands
        // Exclude optional desktop services from the private frontend's worker.
        var environment = ProcessInfo.processInfo.environment
        environment.removeValue(forKey: "ZALO_SWIFT_API_PORT")
        environment.removeValue(forKey: "CTDOZLITE_API_PORT")
        process.environment = environment
        try process.run()
        return Self(process: process, output: events.fileHandleForReading, input: commands.fileHandleForWriting)
    }

    func send(_ command: LiveCommand, onFailure: @escaping @Sendable () -> Void) {
        writer.async {
            do {
                let encoder = JSONEncoder()
                encoder.keyEncodingStrategy = .convertToSnakeCase
                var bytes = try encoder.encode(command)
                bytes.append(10)
                try input.write(contentsOf: bytes)
            } catch {
                onFailure()
            }
        }
    }

    func close() {
        writer.async { try? input.close() }
    }

    @concurrent
    static func decode(_ line: String) async throws -> LiveEvent? {
        guard line.hasPrefix("ZALO ") else { return nil }
        let decoder = JSONDecoder()
        decoder.keyDecodingStrategy = .convertFromSnakeCase
        return try decoder.decode(LiveEvent.self, from: Data(line.dropFirst(5).utf8))
    }
}

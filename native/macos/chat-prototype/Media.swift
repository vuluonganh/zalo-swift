import AppKit
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

// Photos, stickers, videos and attachments. Rust keeps every media URL; Swift asks for an
// image by message id and gets back a file in the media cache (see `ChatModel.requestMedia`).

nonisolated struct MediaInfo: Decodable, Sendable, Equatable {
    /// "photo", "sticker" or "video".
    let kind: String
    let caption: String?
    /// Album id shared by photos sent together.
    let album: String?
    let hasThumb: Bool?
    let link: LinkInfo?
    let call: CallInfo?

    var isPhoto: Bool { kind == "photo" }
    var isVoice: Bool { kind == "voice" }
    var isLink: Bool { kind == "link" }
    var isCall: Bool { kind == "call" }
    var isSticker: Bool { kind == "sticker" }
    var isVideo: Bool { kind == "video" }
}

enum MediaVariant: String, Sendable {
    case thumb, full, avatar
}

struct MediaKey: Hashable, Sendable {
    let thread: String
    let message: String
    let variant: MediaVariant
}

// MARK: - Decoding

/// A decoded bitmap; CGImage is immutable, so it can cross actors.
nonisolated struct LoadedImage: @unchecked Sendable {
    let cgImage: CGImage
    var size: CGSize { CGSize(width: cgImage.width, height: cgImage.height) }
}

private final class ImageBox {
    let image: LoadedImage
    init(_ image: LoadedImage) { self.image = image }
}

enum ImageLoader {
    private static let cache: NSCache<NSString, ImageBox> = {
        let cache = NSCache<NSString, ImageBox>()
        cache.countLimit = 300
        return cache
    }()

    /// The image at `url`, at most `maxPixel` on its long side, decoded off the main thread
    /// with its EXIF orientation applied. Cached by path and size.
    static func load(_ url: URL, maxPixel: Int) async -> LoadedImage? {
        let key = "\(url.path)#\(maxPixel)" as NSString
        if let hit = cache.object(forKey: key) { return hit.image }
        guard let image = await decode(url, maxPixel: maxPixel) else { return nil }
        cache.setObject(ImageBox(image), forKey: key)
        return image
    }

    @concurrent
    private static func decode(_ url: URL, maxPixel: Int) async -> LoadedImage? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: maxPixel,
            kCGImageSourceShouldCacheImmediately: true,
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
        else { return nil }
        return LoadedImage(cgImage: image)
    }
}

/// Fits `size` inside `maxSide`, keeping a short side of at least `minSide` where it can.
func fittedSize(_ size: CGSize, maxSide: CGFloat = 320, minSide: CGFloat = 120) -> CGSize {
    guard size.width > 0, size.height > 0 else { return CGSize(width: 240, height: 180) }
    let scale = min(maxSide / size.width, maxSide / size.height)
    var fitted = CGSize(width: size.width * scale, height: size.height * scale)
    let short = min(fitted.width, fitted.height)
    if short < minSide {
        let grow = min(minSide / short, maxSide / max(fitted.width, fitted.height) * 4)
        fitted = CGSize(width: min(maxSide, fitted.width * grow), height: min(maxSide, fitted.height * grow))
    }
    return CGSize(width: fitted.width.rounded(), height: fitted.height.rounded())
}

/// One cached image of a message: requests it once, decodes it off the main thread, and
/// shows `placeholder` until then.
private struct ImageRequest: Equatable {
    let key: MediaKey
    let path: URL?
    let maxPixel: Int
}

struct MediaImage<Placeholder: View>: View {
    let key: MediaKey
    let model: ChatModel
    var maxPixel = 960
    var onLoad: ((CGSize) -> Void)? = nil
    @ViewBuilder let placeholder: () -> Placeholder
    @State private var loaded: LoadedImage?

    var body: some View {
        let path = model.mediaPaths[key]
        Group {
            if let loaded {
                Image(decorative: loaded.cgImage, scale: 1).resizable().interpolation(.high)
            } else {
                placeholder()
            }
        }
        .task(id: ImageRequest(key: key, path: path, maxPixel: maxPixel)) {
            loaded = nil
            guard let path else {
                model.requestMedia(key)
                return
            }
            if let image = await ImageLoader.load(path, maxPixel: maxPixel), !Task.isCancelled {
                loaded = image
                onLoad?(image.size)
            }
        }
    }
}

// MARK: - Transcript bubbles

/// A shimmer-free placeholder: the incoming bubble colour, or a quiet icon once the image
/// is known to be unavailable.
private struct MediaPlaceholder: View {
    let failed: Bool
    @Environment(\.tokens) private var tokens

    var body: some View {
        Rectangle().fill(tokens.bubbleIn)
            .overlay {
                if failed {
                    Image(systemName: "photo").font(.system(size: 20)).foregroundStyle(tokens.muted)
                        .accessibilityLabel("Không tải được ảnh")
                }
            }
    }
}

/// A photo in the timeline: sized from its pixels once decoded, 16 pt corners, opening the
/// viewer on click.
struct PhotoBubble: View {
    let thread: String
    let message: Message
    let model: ChatModel
    @State private var size: CGSize?
    @Environment(\.tokens) private var tokens

    var body: some View {
        let key = MediaKey(thread: thread, message: message.id, variant: .thumb)
        let frame = size.map { fittedSize($0) } ?? CGSize(width: 240, height: 180)
        Button {
            model.openViewer(thread: thread, message: message.id)
        } label: {
            MediaImage(key: key, model: model, maxPixel: 960, onLoad: { size = $0 }) {
                MediaPlaceholder(failed: model.mediaFailed.contains(key))
            }
            .aspectRatio(contentMode: .fill)
            .frame(width: frame.width, height: frame.height)
            .clipShape(RoundedRectangle(cornerRadius: 16))
            .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(tokens.ring, lineWidth: 1) }
            .contentShape(RoundedRectangle(cornerRadius: 16))
        }
        .buttonStyle(.plain).interactivePointer()
        .accessibilityLabel(message.media?.caption ?? "Hình ảnh")
        .accessibilityHint("Mở trình xem ảnh")
        .contextMenu { PhotoMenu(thread: thread, message: message.id, model: model) }
    }
}

/// Photos sent together: a grid of square tiles, two or three across, 2 pt apart.
struct AlbumGrid: View {
    let thread: String
    let messages: [Message]
    let model: ChatModel
    private let width: CGFloat = 320
    private let gap: CGFloat = 2
    @Environment(\.tokens) private var tokens

    var body: some View {
        let columns = messages.count == 2 || messages.count == 4 ? 2 : 3
        let side = ((width - gap * CGFloat(columns - 1)) / CGFloat(columns)).rounded(.down)
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(side), spacing: gap), count: columns),
                  spacing: gap) {
            ForEach(messages) { message in
                let key = MediaKey(thread: thread, message: message.id, variant: .thumb)
                Button {
                    model.openViewer(thread: thread, message: message.id)
                } label: {
                    MediaImage(key: key, model: model, maxPixel: 480) {
                        MediaPlaceholder(failed: model.mediaFailed.contains(key))
                    }
                    .aspectRatio(contentMode: .fill)
                    .frame(width: side, height: side)
                    .clipped()
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain).interactivePointer()
                .accessibilityLabel("Hình ảnh")
                .contextMenu { PhotoMenu(thread: thread, message: message.id, model: model) }
            }
        }
        .frame(width: side * CGFloat(columns) + gap * CGFloat(columns - 1))
        .clipShape(RoundedRectangle(cornerRadius: 16))
        .overlay { RoundedRectangle(cornerRadius: 16).strokeBorder(tokens.ring, lineWidth: 1) }
    }
}

private struct PhotoMenu: View {
    let thread: String
    let message: String
    let model: ChatModel

    var body: some View {
        Button("Xem ảnh") { model.openViewer(thread: thread, message: message) }
        Button("Sao chép ảnh") { model.copyImage(thread: thread, message: message) }
        Button("Lưu về máy") { model.saveMedia(thread: thread, message: message) }
    }
}

/// A sticker: the image on its own, 130 pt, no bubble.
struct StickerView: View {
    let thread: String
    let message: Message
    let model: ChatModel

    var body: some View {
        let key = MediaKey(thread: thread, message: message.id, variant: .thumb)
        MediaImage(key: key, model: model, maxPixel: 260) {
            Color.clear.overlay {
                if model.mediaFailed.contains(key) {
                    Text("[Nhãn dán]").textStyle(.message).foregroundStyle(.secondary)
                }
            }
        }
        .aspectRatio(contentMode: .fit)
        .frame(width: 130, height: 130)
        .accessibilityLabel("Nhãn dán")
    }
}

/// A video: its poster frame with a play button; plays in Quick Look once downloaded.
struct VideoBubble: View {
    let thread: String
    let message: Message
    let model: ChatModel
    @State private var size: CGSize?
    @Environment(\.tokens) private var tokens

    var body: some View {
        let key = MediaKey(thread: thread, message: message.id, variant: .thumb)
        let frame = size.map { fittedSize($0, maxSide: 320, minSide: 160) } ?? CGSize(width: 280, height: 158)
        let loading = model.videosLoading.contains(MediaKey(thread: thread, message: message.id, variant: .full))
        Button {
            model.openVideo(thread: thread, message: message.id)
        } label: {
            ZStack {
                if message.media?.hasThumb == true {
                    MediaImage(key: key, model: model, maxPixel: 960, onLoad: { size = $0 }) {
                        Rectangle().fill(tokens.bubbleIn)
                    }
                    .aspectRatio(contentMode: .fill)
                } else {
                    Rectangle().fill(tokens.bubbleIn)
                }
                Rectangle().fill(.black.opacity(0.18))
                Circle().fill(.black.opacity(0.55)).frame(width: 48, height: 48)
                    .overlay {
                        if loading {
                            ProgressView().controlSize(.small).tint(.white)
                        } else {
                            Image(systemName: "play.fill").font(.system(size: 18)).foregroundStyle(.white)
                                .offset(x: 1.5)
                        }
                    }
            }
            .frame(width: frame.width, height: frame.height)
            .clipShape(RoundedRectangle(cornerRadius: 16))
            .contentShape(RoundedRectangle(cornerRadius: 16))
        }
        .buttonStyle(.plain).interactivePointer()
        .accessibilityLabel(loading ? "Đang tải video" : "Phát video")
        .contextMenu {
            Button("Phát video") { model.openVideo(thread: thread, message: message.id) }
            Button("Lưu về máy") { model.saveMedia(thread: thread, message: message.id) }
        }
    }
}

// MARK: - Photo viewer

struct ViewerState: Equatable {
    let thread: String
    var message: String
}

/// Full-window photo viewer: every photo of the conversation in order, zoom and pan, the
/// arrow keys between photos, Escape to close.
struct PhotoViewer: View {
    let state: ViewerState
    let chat: Chat
    let model: ChatModel
    @State private var zoom: CGFloat = 1
    @State private var steadyZoom: CGFloat = 1
    @State private var pan: CGSize = .zero
    /// A zoomed photo being dragged, for the closed-hand pointer.
    @State private var panning = false
    @State private var steadyPan: CGSize = .zero
    @State private var thumbSize: CGSize?
    @FocusState private var focused: Bool
    @Environment(\.appMotion) private var motion
    @State private var animateThumbnailScroll = true

    private var photos: [Message] { chat.messages.filter { $0.media?.isPhoto == true } }
    private var index: Int { photos.firstIndex { $0.id == state.message } ?? 0 }
    private var current: Message? { photos.indices.contains(index) ? photos[index] : nil }

    var body: some View {
        ZStack {
            Rectangle().fill(.black.opacity(0.94)).ignoresSafeArea()
                .onTapGesture { model.closeViewer() }
            if let current {
                photo(current)
                    .id(current.id)
                chrome(current)
            }
        }
        .focusable()
        .focusEffectDisabled()
        .focused($focused)
        .onAppear { focused = true }
        .onKeyPress(.leftArrow) { step(-1, animated: false); return .handled }
        .onKeyPress(.rightArrow) { step(1, animated: false); return .handled }
        .onKeyPress(.escape) { withoutAnimation { model.closeViewer() }; return .handled }
        .onKeyPress(characters: .init(charactersIn: "+=")) { _ in setZoom(zoom * 1.5, animated: false); return .handled }
        .onKeyPress(characters: .init(charactersIn: "-")) { _ in setZoom(zoom / 1.5, animated: false); return .handled }
        .onKeyPress(characters: .init(charactersIn: "0")) { _ in setZoom(1, animated: false); return .handled }
        .onChange(of: state.message) { resetZoom() }
        .accessibilityAddTraits(.isModal)
    }

    private func photo(_ message: Message) -> some View {
        GeometryReader { geometry in
            let full = MediaKey(thread: state.thread, message: message.id, variant: .full)
            let thumb = MediaKey(thread: state.thread, message: message.id, variant: .thumb)
            let bounds = CGSize(width: geometry.size.width - 160, height: geometry.size.height - 180)
            ZStack {
                // The thumbnail holds the place while the full-size photo loads.
                MediaImage(key: thumb, model: model, maxPixel: 960, onLoad: { thumbSize = $0 }) {
                    ProgressView().controlSize(.small).tint(.white)
                }
                .aspectRatio(contentMode: .fit)
                MediaImage(key: full, model: model, maxPixel: 4096) { Color.clear }
                    .aspectRatio(contentMode: .fit)
            }
            .frame(width: max(bounds.width, 1), height: max(bounds.height, 1))
            .scaleEffect(zoom)
            .offset(pan)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .contentShape(Rectangle())
            .gesture(MagnifyGesture()
                .onChanged { value in zoom = min(max(steadyZoom * value.magnification, 1), 6) }
                .onEnded { _ in steadyZoom = zoom; if zoom == 1 { resetZoom() } })
            .simultaneousGesture(DragGesture()
                .onChanged { value in
                    guard zoom > 1 else { return }
                    panning = true
                    pan = CGSize(width: steadyPan.width + value.translation.width,
                                 height: steadyPan.height + value.translation.height)
                }
                .onEnded { value in
                    panning = false
                    if zoom > 1 {
                        steadyPan = pan
                    } else if abs(value.translation.width) > 60 {
                        step(value.translation.width < 0 ? 1 : -1)
                    }
                })
            .onTapGesture(count: 2) { setZoom(zoom > 1 ? 1 : 2.5) }
            // A zoomed photo can be dragged around: open hand, closed while dragging.
            .pointerStyle(zoom > 1 ? (panning ? .grabActive : .grabIdle) : nil)
            .accessibilityLabel(message.media?.caption ?? "Hình ảnh \(index + 1) trên \(photos.count)")
        }
    }

    private func chrome(_ message: Message) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 0) {
                    Text(message.isOutgoing ? "Bạn" : chat.name)
                        .textStyle(TextStyle.list.weight(.medium))
                    Text("\(message.time) · \(index + 1)/\(photos.count)")
                        .textStyle(.caption).opacity(0.7)
                }
                .foregroundStyle(.white)
                Spacer()
                ViewerButton(symbol: "minus.magnifyingglass", title: "Thu nhỏ") { setZoom(zoom / 1.5) }
                    .disabled(zoom <= 1)
                ViewerButton(symbol: "plus.magnifyingglass", title: "Phóng to") { setZoom(zoom * 1.5) }
                    .disabled(zoom >= 6)
                ViewerButton(symbol: "doc.on.doc", title: "Sao chép ảnh") {
                    model.copyImage(thread: state.thread, message: message.id)
                }
                ViewerButton(symbol: "arrow.down.to.line", title: "Lưu về máy") {
                    model.saveMedia(thread: state.thread, message: message.id)
                }
                ViewerButton(symbol: "xmark", title: "Đóng") { model.closeViewer() }
            }
            .padding(.horizontal, 20)
            .padding(.top, 36)
            Spacer()
            HStack {
                ViewerButton(symbol: "chevron.left", title: "Ảnh trước", size: 44) { step(-1) }
                    .disabled(index == 0)
                Spacer()
                ViewerButton(symbol: "chevron.right", title: "Ảnh sau", size: 44) { step(1) }
                    .disabled(index + 1 >= photos.count)
            }
            .padding(.horizontal, 20)
            Spacer()
            if let caption = message.media?.caption, !caption.isEmpty {
                Text(caption).textStyle(.message).foregroundStyle(.white)
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 12).padding(.vertical, 8)
                    .background(.black.opacity(0.5), in: RoundedRectangle(cornerRadius: 12))
                    .padding(.bottom, 12)
            }
            if photos.count > 1 { strip }
        }
    }

    /// Thumbnails of every photo; the current one is outlined.
    private var strip: some View {
        ScrollViewReader { proxy in
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach(photos) { photo in
                        let key = MediaKey(thread: state.thread, message: photo.id, variant: .thumb)
                        Button {
                            model.viewer?.message = photo.id
                        } label: {
                            MediaImage(key: key, model: model, maxPixel: 160) {
                                Rectangle().fill(.white.opacity(0.12))
                            }
                            .aspectRatio(contentMode: .fill)
                            .frame(width: 48, height: 48)
                            .clipped()
                            .clipShape(RoundedRectangle(cornerRadius: 8))
                            .overlay {
                                RoundedRectangle(cornerRadius: 8)
                                    .strokeBorder(.white, lineWidth: photo.id == state.message ? 2 : 0)
                            }
                            .opacity(photo.id == state.message ? 1 : 0.6)
                        }
                        .buttonStyle(.plain).interactivePointer()
                        .id(photo.id)
                        .accessibilityLabel("Ảnh \((photos.firstIndex { $0.id == photo.id } ?? 0) + 1)")
                    }
                }
                .padding(.horizontal, 20)
            }
            .scrollIndicators(.never)
            .frame(height: 64)
            .padding(.bottom, 16)
            .onAppear { proxy.scrollTo(state.message, anchor: .center) }
            .onChange(of: state.message) {
                withAnimation(animateThumbnailScroll ? motion.scroll : nil) {
                    proxy.scrollTo(state.message, anchor: .center)
                }
                animateThumbnailScroll = true
            }
        }
    }

    private func step(_ delta: Int, animated: Bool = true) {
        let next = index + delta
        guard photos.indices.contains(next) else { return }
        animateThumbnailScroll = animated
        model.viewer?.message = photos[next].id
    }

    private func setZoom(_ value: CGFloat, animated: Bool = true) {
        let target = min(max(value, 1), 6)
        withAnimation(animated ? motion.scroll : nil) {
            zoom = target
            steadyZoom = target
            if target == 1 { pan = .zero; steadyPan = .zero }
        }
    }

    private func resetZoom() {
        zoom = 1; steadyZoom = 1; pan = .zero; steadyPan = .zero
    }
}

private struct ViewerButton: View {
    let symbol: String
    let title: String
    var size: CGFloat = 36
    let action: () -> Void
    @Environment(\.isEnabled) private var isEnabled
    @State private var hovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: size * 0.4, weight: .medium))
                .foregroundStyle(.white.opacity(isEnabled ? 1 : 0.3))
                .frame(width: size, height: size)
                .background(.white.opacity(hovered && isEnabled ? 0.18 : 0.08), in: Circle())
                .contentShape(Circle())
        }
        .buttonStyle(PressFeedback())
        .onHover { hovered = $0 }
        .help(title)
        .accessibilityLabel(title)
    }
}

// MARK: - Composer attachments

/// Files waiting in the composer: image thumbnails or file names, each removable.
struct StagedAttachments: View {
    let urls: [URL]
    let remove: (URL) -> Void
    /// Opens the preview at a file.
    var preview: ((URL) -> Void)? = nil
    @Environment(\.tokens) private var tokens

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 8) {
                ForEach(urls, id: \.self) { url in
                    ZStack(alignment: .topTrailing) {
                        Button { preview?(url) } label: {
                            if isStagedImage(url) {
                                LocalThumbnail(url: url)
                                    .frame(width: 56, height: 56)
                                    .clipShape(RoundedRectangle(cornerRadius: 10))
                            } else {
                                HStack(spacing: 6) {
                                    IconView(icon: .paperclip, size: 16).foregroundStyle(tokens.secondary)
                                    Text(url.lastPathComponent).textStyle(.caption).lineLimit(1)
                                        .frame(maxWidth: 140, alignment: .leading)
                                }
                                .padding(.horizontal, 10)
                                .frame(height: 56)
                                .background(tokens.bubbleIn, in: RoundedRectangle(cornerRadius: 10))
                            }
                        }
                        .buttonStyle(.plain).interactivePointer()
                        .help("Xem trước")
                        .accessibilityLabel("Xem trước \(url.lastPathComponent)")
                        Button { remove(url) } label: {
                            Image(systemName: "xmark").font(.system(size: 8, weight: .bold))
                                .foregroundStyle(.white)
                                .frame(width: 18, height: 18)
                                .background(.black.opacity(0.7), in: Circle())
                        }
                        .buttonStyle(.plain).interactivePointer()
                        .offset(x: 5, y: -5)
                        .accessibilityLabel("Bỏ \(url.lastPathComponent)")
                    }
                }
            }
            .padding(.top, 6).padding(.trailing, 6)
        }
        .scrollIndicators(.never)
    }

}

func isStagedImage(_ url: URL) -> Bool {
    UTType(filenameExtension: url.pathExtension)?.conforms(to: .image) == true
}

/// Before sending: the waiting files large, with a caption. Opens on paste and when a
/// waiting file is clicked. ← → move between files; ⌘V adds more; Return sends.
struct AttachmentPreview: View {
    @Bindable var model: ChatModel
    @Environment(\.tokens) private var tokens
    @FocusState private var captionFocused: Bool

    private var files: [URL] { model.selectedID.flatMap { model.staged[$0] } ?? [] }
    private var current: URL? {
        model.stagedPreview.flatMap { files.contains($0) ? $0 : nil } ?? files.first
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Text(title).textStyle(TextStyle.list.weight(.semibold)).foregroundStyle(tokens.text)
                Spacer()
                IconButton(icon: .crossSmall, title: "Đóng", glyph: 24) { model.stagedPreview = nil }
                    .keyboardShortcut(.cancelAction)
            }
            ZStack {
                RoundedRectangle(cornerRadius: 12).fill(tokens.bubbleIn)
                if let current {
                    if isStagedImage(current) {
                        PreviewImage(url: current).padding(8)
                    } else {
                        VStack(spacing: 10) {
                            IconView(icon: .paperclip, size: 40).foregroundStyle(tokens.secondary)
                            Text(current.lastPathComponent).textStyle(TextStyle.list.weight(.medium))
                                .foregroundStyle(tokens.text).multilineTextAlignment(.center)
                            if let size = try? current.resourceValues(forKeys: [.fileSizeKey]).fileSize {
                                Text(ByteCountFormatter.string(fromByteCount: Int64(size), countStyle: .file))
                                    .textStyle(.caption).foregroundStyle(tokens.muted)
                            }
                        }
                        .padding(24)
                    }
                }
            }
            .frame(height: 360)
            HStack(spacing: 8) {
                ScrollView(.horizontal) {
                    HStack(spacing: 8) {
                        ForEach(files, id: \.self) { file in
                            ZStack(alignment: .topTrailing) {
                                Button { model.stagedPreview = file } label: {
                                    Group {
                                        if isStagedImage(file) {
                                            LocalThumbnail(url: file)
                                        } else {
                                            IconView(icon: .paperclip, size: 18).foregroundStyle(tokens.secondary)
                                                .frame(maxWidth: .infinity, maxHeight: .infinity)
                                                .background(tokens.bubbleIn)
                                        }
                                    }
                                    .frame(width: 52, height: 52)
                                    .clipShape(RoundedRectangle(cornerRadius: 8))
                                    .overlay {
                                        RoundedRectangle(cornerRadius: 8)
                                            .strokeBorder(tokens.text, lineWidth: file == current ? 2 : 0)
                                    }
                                }
                                .buttonStyle(.plain).interactivePointer()
                                .accessibilityLabel(file.lastPathComponent)
                                Button { remove(file) } label: {
                                    Image(systemName: "xmark").font(.system(size: 8, weight: .bold))
                                        .foregroundStyle(.white)
                                        .frame(width: 18, height: 18)
                                        .background(.black.opacity(0.7), in: Circle())
                                }
                                .buttonStyle(.plain).interactivePointer()
                                .offset(x: 5, y: -5)
                                .accessibilityLabel("Bỏ \(file.lastPathComponent)")
                            }
                        }
                    }
                    .padding(.top, 6).padding(.trailing, 6)
                }
                .scrollIndicators(.never)
                ComposerSymbolButton(symbol: "plus", title: "Thêm ảnh hoặc tập tin") { model.pickFiles(images: false) }
            }
            TextField("", text: $model.draft, prompt: Text("Thêm chú thích…").foregroundStyle(tokens.muted),
                      axis: .vertical)
                .textFieldStyle(.plain).textStyle(.message)
                .lineLimit(1...4)
                .focused($captionFocused)
                .onSubmit(send)
                .padding(.horizontal, 12).padding(.vertical, 8)
                .background(tokens.searchFill, in: RoundedRectangle(cornerRadius: 10))
            HStack {
                Text("Nhấn ⌘V để dán thêm ảnh.").textStyle(.caption).foregroundStyle(tokens.muted)
                Spacer()
                SettingsButton(title: "Đóng") { model.stagedPreview = nil }
                PillButton(title: files.count > 1 ? "Gửi \(files.count) mục" : "Gửi", prominent: true, action: send)
                    .keyboardShortcut(.return, modifiers: [])
                    .disabled(files.isEmpty)
            }
        }
        .padding(20)
        .frame(width: 600)
        .background(tokens.elevated)
        .onAppear { captionFocused = true }
        .onKeyPress(.leftArrow) { step(-1) }
        .onKeyPress(.rightArrow) { step(1) }
        .onChange(of: files.isEmpty) { _, empty in if empty { model.stagedPreview = nil } }
    }

    private var title: String {
        let images = files.filter(isStagedImage).count
        if images == files.count { return images > 1 ? "Gửi \(images) ảnh" : "Gửi ảnh" }
        return files.count > 1 ? "Gửi \(files.count) tập tin" : "Gửi tập tin"
    }

    private func remove(_ file: URL) {
        let index = files.firstIndex(of: file) ?? 0
        model.unstage(file)
        let rest = files
        model.stagedPreview = rest.isEmpty ? nil : rest[min(index, rest.count - 1)]
    }

    private func step(_ delta: Int) -> KeyPress.Result {
        // Arrow keys belong to the caption while it holds text.
        guard model.draft.isEmpty, let current, let index = files.firstIndex(of: current) else { return .ignored }
        let next = index + delta
        guard files.indices.contains(next) else { return .handled }
        model.stagedPreview = files[next]
        return .handled
    }

    private func send() {
        model.sendStaged()
        model.stagedPreview = nil
    }
}

/// A staged image, decoded off the main thread at preview size.
private struct PreviewImage: View {
    let url: URL
    @State private var image: LoadedImage?

    var body: some View {
        Group {
            if let image {
                Image(decorative: image.cgImage, scale: 1).resizable().interpolation(.high)
                    .aspectRatio(contentMode: .fit)
            } else {
                ProgressView().controlSize(.small)
            }
        }
        .task(id: url) { image = await ImageLoader.load(url, maxPixel: 2048) }
        .accessibilityLabel(url.lastPathComponent)
    }
}

private struct LocalThumbnail: View {
    let url: URL
    @State private var image: LoadedImage?
    @Environment(\.tokens) private var tokens

    var body: some View {
        Group {
            if let image {
                Image(decorative: image.cgImage, scale: 1).resizable().aspectRatio(contentMode: .fill)
            } else {
                Rectangle().fill(tokens.bubbleIn)
            }
        }
        .task(id: url) { image = await ImageLoader.load(url, maxPixel: 160) }
    }
}

// MARK: - Model actions

extension ChatModel {
    func requestMedia(_ key: MediaKey) {
        guard mediaPaths[key] == nil, !mediaFailed.contains(key), !mediaPending.contains(key) else { return }
        mediaPending.insert(key)
        if demo {
            Task {
                let data = try? await backend.run(["media", key.message, key.variant.rawValue])
                let path = data.flatMap { String(data: $0, encoding: .utf8) }
                mediaArrived(key, path: path?.trimmingCharacters(in: .whitespacesAndNewlines))
            }
            return
        }
        var command = LiveCommand(action: "fetch_media", threadId: key.thread,
                                  messageId: key.message.isEmpty ? nil : key.message)
        command.variant = key.variant.rawValue
        if !sendCommand(command) { mediaPending.remove(key) }
    }

    func mediaArrived(_ key: MediaKey, path: String?) {
        mediaPending.remove(key)
        guard let path, !path.isEmpty else {
            mediaFailed.insert(key)
            if pendingCopy == key { pendingCopy = nil; error = "Không tải được ảnh." }
            return
        }
        let url = URL(fileURLWithPath: path, relativeTo: backend.directory).absoluteURL
        mediaPaths[key] = url
        if pendingCopy == key {
            pendingCopy = nil
            writeImageToPasteboard(url)
        }
    }

    func openViewer(thread: String, message: String) {
        viewer = ViewerState(thread: thread, message: message)
    }

    func closeViewer() {
        viewer = nil
    }

    /// Copies the full-size photo, fetching it first if needed.
    func copyImage(thread: String, message: String) {
        let full = MediaKey(thread: thread, message: message, variant: .full)
        if let url = mediaPaths[full] {
            writeImageToPasteboard(url)
        } else {
            pendingCopy = full
            mediaFailed.remove(full)
            requestMedia(full)
        }
    }

    private func writeImageToPasteboard(_ url: URL) {
        guard let image = NSImage(contentsOf: url) else {
            error = "Không sao chép được ảnh."
            return
        }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.writeObjects([image])
    }

    /// Saves a photo or video to Downloads (live) or where the user picks (demo).
    func saveMedia(thread: String, message: String) {
        if !demo {
            sendCommand(LiveCommand(action: "save_media", threadId: thread, messageId: message))
            return
        }
        Task {
            guard let data = try? await backend.run(["media", message, "full"]),
                  let path = String(data: data, encoding: .utf8)?
                    .trimmingCharacters(in: .whitespacesAndNewlines), !path.isEmpty else {
                error = "Không lưu được tập tin mẫu."
                return
            }
            let source = URL(fileURLWithPath: path)
            let panel = NSSavePanel()
            panel.nameFieldStringValue = source.lastPathComponent
            guard await panel.begin() == .OK, let destination = panel.url else { return }
            do {
                try? FileManager.default.removeItem(at: destination)
                try FileManager.default.copyItem(at: source, to: destination)
                savedFile = destination
            } catch {
                self.error = "Không lưu được tập tin."
            }
        }
    }

    func openVideo(thread: String, message: String) {
        if demo {
            error = "Bản thử nghiệm không có video mẫu."
            return
        }
        let key = MediaKey(thread: thread, message: message, variant: .full)
        guard !videosLoading.contains(key) else { return }
        if sendCommand(LiveCommand(action: "open_video", threadId: thread, messageId: message)) {
            videosLoading.insert(key)
        }
    }

    // MARK: Attachments

    func stage(_ urls: [URL]) {
        guard let selectedID else { return }
        let files = urls.filter { url in
            var directory: ObjCBool = false
            return url.isFileURL && FileManager.default.fileExists(atPath: url.path, isDirectory: &directory)
                && !directory.boolValue
        }
        guard !files.isEmpty else { return }
        var current = staged[selectedID] ?? []
        for file in files where !current.contains(file) { current.append(file) }
        if current.count > 30 {
            error = "Mỗi lần gửi tối đa 30 tập tin."
            current = Array(current.prefix(30))
        }
        staged[selectedID] = current
    }

    func unstage(_ url: URL) {
        guard let selectedID else { return }
        staged[selectedID]?.removeAll { $0 == url }
        if staged[selectedID]?.isEmpty == true { staged[selectedID] = nil }
    }

    /// Opens the file picker: images only, or any file.
    func pickFiles(images: Bool) {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = true
        panel.canChooseDirectories = false
        if images { panel.allowedContentTypes = [.image, .movie] }
        panel.begin { result in
            if result == .OK { self.stage(panel.urls) }
        }
    }

    /// Stages a pasted bitmap as a PNG in the temporary folder.
    func stagePasted(image: NSImage) {
        guard let tiff = image.tiffRepresentation,
              let png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:])
        else { return }
        _ = stagePasted(data: png, ext: "png")
    }

    /// Writes pasted image bytes to the temporary folder and stages them. Returns the file.
    private func stagePasted(data: Data, ext: String) -> URL? {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("Zalo Paste", isDirectory: true)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let stamp = Date().formatted(.iso8601.year().month().day().time(includingFractionalSeconds: false))
            .replacingOccurrences(of: ":", with: "-")
        // A short suffix keeps two pastes in the same second apart.
        let url = folder.appendingPathComponent("Ảnh dán \(stamp)-\(UUID().uuidString.prefix(4)).\(ext)")
        do {
            try data.write(to: url)
            stage([url])
            return url
        } catch {
            self.error = "Không dán được ảnh."
            return nil
        }
    }

    /// ⌘V into a conversation: copied files, or a copied image (screenshot, "Copy Image"
    /// in a browser or Preview), are staged and the preview opens. Returns false when the
    /// clipboard holds text, so the text field pastes it as usual.
    func pasteFromClipboard() -> Bool {
        guard selectedID != nil else { return false }
        let pasteboard = NSPasteboard.general
        if let urls = pasteboard.readObjects(forClasses: [NSURL.self],
                                             options: [.urlReadingFileURLsOnly: true]) as? [URL],
           !urls.isEmpty {
            stage(urls)
            stagedPreview = urls.last
            return true
        }
        let types = pasteboard.types ?? []
        let jpeg = NSPasteboard.PasteboardType("public.jpeg")
        guard let type = [.png, jpeg, .tiff].first(where: types.contains) else { return false }
        // Rich text with a picture in it (Pages, Word, a web page) still pastes as text.
        if let text = pasteboard.string(forType: .string)?.trimmingCharacters(in: .whitespacesAndNewlines),
           !text.isEmpty, !text.hasPrefix("http"), text.contains(" ") || text.contains("\n") {
            return false
        }
        guard let data = pasteboard.data(forType: type) else { return false }
        let file: URL?
        switch type {
        case .png: file = stagePasted(data: data, ext: "png")
        case jpeg: file = stagePasted(data: data, ext: "jpg")
        default:
            guard let png = NSBitmapImageRep(data: data)?.representation(using: .png, properties: [:]) else {
                return false
            }
            file = stagePasted(data: png, ext: "png")
        }
        if let file { stagedPreview = file }
        return file != nil
    }

    func sendStaged() {
        guard let selectedID, let files = staged[selectedID], !files.isEmpty else { return }
        if demo {
            error = "Bản thử nghiệm chưa gửi được tập tin."
            return
        }
        var command = LiveCommand(action: "send_files", threadId: selectedID)
        command.paths = files.map(\.path)
        command.caption = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if sendCommand(command) {
            staged[selectedID] = nil
            uploading[selectedID, default: 0] += files.count
            drafts[selectedID] = ""
        }
    }
}

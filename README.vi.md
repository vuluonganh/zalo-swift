# Zalo Swift

**[English](README.md)** · **Tiếng Việt**

Ứng dụng Zalo cho macOS viết bằng SwiftUI, chạy trên một lõi giao thức viết bằng Rust. Nhẹ, nhanh và theo đúng ngôn ngữ thiết kế của Mac.

[![Platform](https://img.shields.io/badge/platform-macOS%2015%2B-blue.svg)](https://github.com/vuluonganh/zalo-swift/releases)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org/)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

> [!NOTE]
> Dự án độc lập, phi thương mại, phục vụ học tập và nghiên cứu tương thích giao thức. Dự án **không** liên quan, hợp tác hay được bảo trợ bởi VNG Corporation hay Zalo. Tên "Zalo" chỉ dùng để mô tả dịch vụ mà ứng dụng kết nối tới. Bạn tự chịu trách nhiệm khi sử dụng.

---

## Tổng quan

`Zalo Swift` gồm hai phần:

- **Giao diện** — ứng dụng SwiftUI gốc cho macOS ([`native/macos/chat-prototype/`](native/macos/chat-prototype)), dùng font hệ thống, màu hệ thống, chế độ sáng/tối và các quy ước của macOS.
- **Lõi giao thức** — thư viện Rust ([`src/`](src)) lo đăng nhập, mã hóa, WebSocket, lưu trữ, đồng bộ và cuộc gọi. Ứng dụng SwiftUI nói chuyện với lõi qua một tiến trình cầu nối ([`src/gui/swift_bridge.rs`](src/gui/swift_bridge.rs)) bằng các dòng JSON.

```
SwiftUI app  ──JSON qua stdin/stdout──▶  cầu nối Rust  ──▶  lõi giao thức  ──▶  máy chủ Zalo
```

## Tính năng

**Nhắn tin**
- Đăng nhập bằng mã QR, lưu phiên trên máy.
- Chat 1-1, nhóm và Cloud của tôi; trả lời, chuyển tiếp, cảm xúc, ghim, thu hồi.
- Gửi văn bản, ảnh (dán thẳng từ clipboard và xem trước trước khi gửi), tập tin, nhãn dán; xem trước liên kết.
- `Return` để gửi, `Shift+Return` để xuống dòng; không gửi nhầm khi bộ gõ Telex/VNI đang ghép chữ.
- Danh sách chỉ hiện hội thoại gần đây, tự tải tin cũ hơn khi cuộn lên.

**Gọi thoại & video**
- Gọi 1-1 thoại và video, có thanh cuộc gọi thu gọn đi theo bạn giữa các hội thoại.
- Bản ghi cuộc gọi hiển thị thành thẻ trong khung chat, có nút gọi lại.
- VoiceOver đọc các thay đổi trạng thái cuộc gọi.

**Đồng bộ**
- Kéo lịch sử tin nhắn từ điện thoại (xác nhận trên điện thoại rồi nhận dữ liệu đã mã hóa).

**Giao diện**
- Màu theo bảng màu hệ thống của Apple, hỗ trợ sáng/tối và màu nhấn của macOS.
- Sáu chủ đề màu, trong đó có **Trung tính** (sắc đen).
- Sáu biểu tượng ứng dụng, chọn trong Cài đặt (có chế độ tự đổi theo sáng/tối).
- Hiệu ứng chuyển động tôn trọng tùy chọn *Giảm chuyển động* của hệ thống.

Bảng chi tiết những gì đang chạy và những gì còn giới hạn: [docs/TINH_NANG.md](docs/TINH_NANG.md).

## Cài đặt

Tải `.dmg` tại [GitHub Releases](https://github.com/vuluonganh/zalo-swift/releases), mở ra và kéo `Zalo Swift.app` vào `/Applications`. Hướng dẫn đầy đủ: [docs/CAI_DAT.md](docs/CAI_DAT.md).

## Tự biên dịch

Yêu cầu:
- macOS 15 trở lên
- Rust stable ([rustup.rs](https://rustup.rs/))
- Xcode Command Line Tools và CMake (để biên dịch tĩnh `libopus` và `sqlite3`)
- FFmpeg (tùy chọn, chỉ cần cho gọi video)

```bash
xcode-select --install
brew install cmake ffmpeg
git clone https://github.com/vuluonganh/zalo-swift.git zalo-swift
cd zalo-swift
sh native/macos/chat-prototype/build.sh
open "target/Zalo Swift.app"
```

Lệnh build dựng lõi Rust, biên dịch ứng dụng SwiftUI, đóng gói biểu tượng và ký ad-hoc thành `target/Zalo Swift.app`.

> Nếu CMake 4.0+ báo lỗi phiên bản tối thiểu trong `opus-sys`, đặt `CMAKE_POLICY_VERSION_MINIMUM=3.5` (script build đã tự đặt sẵn).

### Chế độ demo

Chạy với dữ liệu mẫu, không cần tài khoản — tiện để thử giao diện:

```bash
open -n "target/Zalo Swift.app" --args --demo --data /tmp/zalo-demo
```

Thêm `--demo-call=voice|video|voice-elsewhere|video-elsewhere|incoming` để mở sẵn một cuộc gọi giả lập.

## Dữ liệu & bảo mật

- Tin nhắn, phiên đăng nhập và bộ nhớ đệm chỉ lưu **trên máy của bạn**. Ứng dụng chỉ kết nối tới máy chủ của Zalo.
- `session.json` chứa cookie `zpw_sek`, khóa `zpw_enk` và định danh thiết bị — **không** chia sẻ hay commit file này. Các tệp dữ liệu cục bộ đã nằm trong `.gitignore`.
- Nên bật FileVault nếu dùng chung máy.

## Tài liệu

- [Cài đặt](docs/CAI_DAT.md) · [Hướng dẫn sử dụng](docs/HUONG_DAN_SU_DUNG.md) · [Tính năng & giới hạn](docs/TINH_NANG.md) · [Xử lý sự cố](docs/KHAC_PHUC_SU_CO.md)
- [Kiến trúc hệ thống](docs/KIEN_TRUC_HE_THONG.md) · [Ghi chú giao thức Zalo](docs/GIAO_THUC_ZALO.md)
- Ghi chú riêng của ứng dụng SwiftUI: [native/macos/chat-prototype/README.md](native/macos/chat-prototype/README.md)

## Ghi công

Lõi giao thức — đăng nhập, mã hóa tham số, WebSocket, lưu trữ, đồng bộ lịch sử và cuộc gọi — được kế thừa từ dự án **[ctdozlite](https://github.com/ctdoteam1110/ctdozlite)** của **ctdoteam1110**, do **TIPC1110** và **Đỗ Trung Thành ([@thanhdo1110](https://github.com/thanhdo1110))** cùng các cộng tác viên xây dựng. Cảm ơn họ đã nghiên cứu và viết lại cơ chế giao thức của Zalo bằng Rust. `Zalo Swift` phát triển tiếp phần giao diện macOS trên nền đó.

Thông báo bản quyền gốc được giữ nguyên trong [LICENSE-MIT](LICENSE-MIT) và [LICENSE-APACHE](LICENSE-APACHE) theo đúng điều khoản giấy phép.

### Phân tích tĩnh & tài nguyên bên thứ ba

- Để hiểu định dạng gói tin và luồng ký request, lõi giao thức dựa trên **phân tích tĩnh** gói cài đặt công khai của Zalo (ghi chú trong `re-notes/`). Kết quả chỉ dùng để viết lại độc lập; không phân phối lại mã máy hay tài nguyên gốc của Zalo trong bản phát hành.
- Bộ nhãn dán trong `src/assets/ami_fat_cat/` là tác phẩm của họa sĩ bên thứ ba, chỉ dùng để thử nghiệm giao diện.

Mọi tài nguyên trên sẽ được gỡ bỏ ngay khi chủ sở hữu yêu cầu — hãy mở [GitHub Issue](https://github.com/vuluonganh/zalo-swift/issues).

## Giấy phép

Phân phối theo giấy phép kép **[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE)**.

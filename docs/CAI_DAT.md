# Hướng dẫn cài đặt Zalo Swift

`Zalo Swift` hiện chỉ hỗ trợ **macOS**. Tải bản mới nhất tại **[GitHub Releases](https://github.com/vuluonganh/zalo-swift/releases)**; tên file chứa số phiên bản (dạng `x.y.z`).

> Trong các lệnh bên dưới, thay `<version>` bằng số phiên bản trong tên file bạn đã tải.

## Kiểm tra toàn vẹn (khuyến nghị)

Tải kèm `SHA256SUMS.txt`, đặt cùng thư mục với gói cài rồi chạy:

```bash
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
```

## Cài đặt trên macOS (Apple Silicon)

- **Mac Apple Silicon (chip M1 trở lên — ARM64):** tải `zalo-swift-<version>-macos-arm64.dmg`. Hiện chưa có bản cho Mac Intel.

Mở file `.dmg` vừa tải và kéo `Zalo Swift.app` vào `/Applications`.

Nếu macOS chặn ứng dụng chưa ký Apple Developer ID trả phí, bấm chuột phải vào app và chọn **Open**, hoặc chạy:

```bash
xattr -dr com.apple.quarantine "/Applications/Zalo Swift.app"
```

## Cập nhật thủ công

Bản Zalo này được cập nhật thủ công bằng gói cài đặt hoặc bản dựng do người duy trì cung cấp.

## Gỡ cài đặt

Xoá `Zalo Swift.app` khỏi `/Applications`. Dữ liệu (tin nhắn, phiên đăng nhập) nằm ở `~/Library/Application Support/ctdozlite`; xoá thư mục này nếu muốn xoá sạch.

## Tự biên dịch & đóng gói cục bộ từ mã nguồn

Xem mục **Tự biên dịch từ mã nguồn** trong [README](../README.md#tự-biên-dịch-từ-mã-nguồn-macos).

Để tự đóng gói bộ cài `.dmg` trên máy cá nhân với số phiên bản tự động đọc từ `Cargo.toml` (không làm bẩn sentinel `0.0.0` trong `packaging/macos/Info.plist`):

```bash
./packaging/package-local.sh
```

Gói sinh ra nằm trong thư mục `dist/`.

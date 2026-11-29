# ADR 0004: Cập nhật bản dựng thủ công

- **Trạng thái:** Đã chấp nhận
- **Ngày:** 2026-11-28

## Bối cảnh

Người duy trì bản Zalo này muốn tự quyết định phiên bản được phân phối. Ứng dụng từng tra cứu GitHub Releases của dự án gốc khi khởi động và có thể tải về gói thay thế bản đang chạy.

## Quyết định

Bỏ trình tự cập nhật và các điểm truy cập từ GUI, TUI và CLI. Người duy trì cung cấp bản dựng hoặc gói cài đặt để cập nhật thủ công.

## Hệ quả

CI tiếp tục tạo gói cài đặt và tệp `SHA256SUMS.txt` để xác minh gói tải về. Manifest cập nhật `latest.json` được loại bỏ. Quyết định này thay thế [ADR 0002](0002-self-updater.md).

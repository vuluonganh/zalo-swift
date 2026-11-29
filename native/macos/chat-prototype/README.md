# Zalo Swift trên macOS

SwiftUI dùng worker phiên Rust của bản desktop để đăng nhập bằng mã QR, đồng bộ hội thoại, gửi và nhận tin nhắn văn bản, tải tệp và gọi thoại hoặc video. Windows sử dụng bản Rust/egui.

## Chạy

Cần Rust, Xcode với Swift 6.2 trở lên và macOS 15 trở lên.

```sh
sh native/macos/chat-prototype/build.sh
open "target/Zalo Swift.app"
```

Quét mã QR trong ứng dụng Zalo trên điện thoại và xác nhận đăng nhập. Khi gọi, macOS sẽ hỏi quyền sử dụng micrô và camera. Gọi video cần FFmpeg mà worker Rust có thể tìm thấy. Nếu FFmpeg được cài ở vị trí khác, đặt biến môi trường `FFMPEG_PATH` thành đường dẫn tới tệp thực thi.

Phiên đăng nhập và cơ sở dữ liệu nằm trong `~/Library/Application Support/Zalo SwiftUI` để tiếp tục sử dụng hồ sơ hiện có. Dùng `--data <thư-mục>` để chọn hồ sơ riêng cho thử nghiệm. Dữ liệu mẫu cục bộ vẫn có thể mở bằng lệnh:

```sh
open -n "target/Zalo Swift.app" --args --demo
```

## Đo hiệu năng

```sh
python3 native/macos/chat-prototype/benchmark.py target/zalo-ui-benchmark.json
```

Mỗi lượt dùng cùng dữ liệu SQLite tổng hợp, gồm 3 hội thoại với 150 tin văn bản mỗi hội thoại. Hai giao diện chạy bản tối ưu trong cửa sổ 1020 × 720 pt. Kịch bản cuộn 2.880 pt trong 4 giây và yêu cầu cập nhật ở 60 Hz. Trình đo mở từng cửa sổ riêng và đổi thứ tự chạy giữa các lượt.

Tệp JSON chứa mẫu bộ nhớ vật lý của từng tiến trình ứng dụng và thời điểm thay đổi vị trí cuộn. Khoảng cách p95 được tính từ lần thay đổi vị trí đầu tiên trong mỗi khoảng 1/60 giây có chuyển động. Chỉ số này đo nhịp cập nhật của vị trí cuộn trong bài thử. Tiến trình Rust phụ của SwiftUI thoát sau khi nạp dữ liệu. Các số liệu áp dụng cho trò chuyện văn bản cục bộ. Đồng bộ mạng, mở bản xem trước và cuộc gọi cần các bài thử riêng.

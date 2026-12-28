# Lớp Nhỏ — điểm danh và học phí

Ứng dụng web tiếng Việt viết bằng Rust (Axum) với SQLite. SQLite miễn phí, lưu dữ liệu trong file `diem_danh.db` cạnh chương trình; không cần đăng ký dịch vụ cơ sở dữ liệu.

## Chạy ứng dụng

1. Cài Rust từ [rustup.rs](https://rustup.rs/) nếu máy chưa có.
2. Mở terminal tại thư mục dự án và chạy:

   ```powershell
   cargo run
   ```

3. Mở `http://127.0.0.1:3000`.

Lần chạy đầu Cargo tải các thư viện Rust cần thiết. Dữ liệu học sinh, buổi học và điểm danh được lưu cục bộ trong `diem_danh.db`.

## Cách dùng

- Thêm học sinh và nhập đơn giá học phí cho mỗi buổi.
- Tạo buổi học, sau đó bấm **Điểm danh** để đánh dấu học sinh có mặt.
- Mục **Báo cáo học phí** tính `số buổi có mặt × đơn giá/buổi`.
- Bấm **Xuất file CSV** để tải báo cáo, mở được bằng Excel hoặc Google Sheets.

Ứng dụng hiện phù hợp cho một giáo viên quản lý trên máy chủ/máy tính đơn lẻ. SQLite và toàn bộ thư viện đều miễn phí; nếu triển khai lên hosting miễn phí, cần chọn dịch vụ có ổ đĩa bền vững để file database không bị xóa khi khởi động lại.

Muốn truy cập riêng tư từ điện thoại/laptop ở mạng khác mà vẫn giữ SQLite trên máy chủ, xem mục **Dùng ứng dụng từ mạng khác miễn phí** trong [hướng dẫn build và triển khai](HUONG_DAN_XAY_DUNG_VA_DAY.md). Hướng dẫn dùng Tailscale Serve; máy tính chạy ứng dụng cần bật và các thiết bị truy cập cần vào cùng tailnet.

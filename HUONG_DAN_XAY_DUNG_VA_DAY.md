# Hướng dẫn xây dựng và đẩy ứng dụng Lớp Nhỏ

Tài liệu này hướng dẫn chạy ứng dụng trên máy Windows, tạo bản build, đưa mã nguồn lên GitHub bằng Git và chuẩn bị triển khai lên máy chủ. Ứng dụng dùng Rust/Axum và SQLite.

## 1. Ứng dụng gồm những gì?

- **Rust + Axum:** chạy web server và API.
- **SQLite:** lưu học sinh, buổi học và trạng thái điểm danh trong file `diem_danh.db`.
- **HTML/CSS/JavaScript:** giao diện trong thư mục `web/`.
- **CSV:** xuất báo cáo học phí, có thể mở bằng Excel hoặc Google Sheets.

Không cần cài dịch vụ database riêng hoặc trả phí để chạy SQLite. Khi đưa ứng dụng lên hosting, hãy chọn nơi có ổ đĩa lưu trữ bền vững; nếu hosting xóa file khi khởi động lại thì dữ liệu SQLite cũng có thể mất.

## 2. Cài công cụ cần thiết

### Rust

Trên Windows, cài Rust bằng rustup từ [rustup.rs](https://rustup.rs/). Trong quá trình cài, chọn cấu hình mặc định. Nếu được hỏi về Visual Studio C++ Build Tools, cài **Desktop development with C++** từ Visual Studio Installer rồi mở lại terminal.

Kiểm tra cài đặt trong PowerShell:

```powershell
rustc --version
cargo --version
```

### Git

Cài Git for Windows từ [git-scm.com](https://git-scm.com/download/win), sau đó kiểm tra:

```powershell
git --version
```

Để đẩy lên GitHub, cần có tài khoản GitHub. Có thể dùng GitHub CLI (`gh`) để đăng nhập, hoặc tạo repository trên website GitHub rồi cấu hình remote bằng HTTPS/SSH.

## 3. Chạy ứng dụng ở chế độ phát triển

Mở PowerShell tại thư mục chứa `Cargo.toml`. Ví dụ:

```powershell
Set-Location "D:\DiemDanh"
cargo run
```

Lần đầu tiên, Cargo sẽ tải các crate Rust được khai báo trong `Cargo.toml`, biên dịch chúng rồi chạy server. Khi terminal hiện:

```text
Mở http://127.0.0.1:3000
```

mở địa chỉ đó trong trình duyệt. Giữ cửa sổ terminal mở trong lúc dùng ứng dụng. Nhấn `Ctrl+C` để dừng server.

### Thử luồng sử dụng

1. Vào **Học sinh** → **Thêm học sinh**. Nhập tên và đơn giá mỗi buổi.
2. Vào **Buổi học** → **Tạo buổi học**, điền tên và ngày.
3. Mở buổi đó → **Điểm danh**, đánh dấu học sinh có mặt.
4. Vào **Báo cáo học phí** để xem phép tính `số buổi có mặt × đơn giá/buổi`.
5. Bấm **Xuất file CSV** để tải báo cáo.

Ứng dụng bắt đầu với danh sách trống. SQLite tạo file `diem_danh.db` ở thư mục làm việc hiện tại khi server chạy lần đầu.

## 4. Build bản release

Từ thư mục dự án:

```powershell
cargo build --release
```

File chương trình được tạo tại:

```text
target\release\diem-danh.exe
```

Khi chạy file `.exe`, cần đặt thư mục `web` cạnh file chạy, vì server phục vụ giao diện từ thư mục `web`. Ví dụ tạo một thư mục phát hành:

```powershell
New-Item -ItemType Directory -Force release-package | Out-Null
Copy-Item target\release\diem-danh.exe release-package\
Copy-Item -Recurse web release-package\web
```

Sau đó chạy:

```powershell
Set-Location release-package
.\diem-danh.exe
```

File `diem_danh.db` sẽ được tạo trong thư mục hiện tại khi chạy. Sao lưu file này định kỳ nếu có dữ liệu thật.

## 5. Chuẩn bị Git để đẩy mã lên GitHub

Mở PowerShell tại thư mục dự án:

```powershell
Set-Location "D:\DiemDanh"
```

Tạo `.gitignore` trước khi đưa file vào Git. Nội dung nên gồm:

```gitignore
/target/
/diem_danh.db
/diem_danh.db-shm
/diem_danh.db-wal
.env
```

Các dòng này loại build artifacts, cơ sở dữ liệu chứa thông tin lớp học và biến môi trường riêng khỏi commit. Nếu đã có dữ liệu thật trong `diem_danh.db`, đừng xóa file đó; `.gitignore` chỉ ngăn việc thêm file vào Git trong các lần tiếp theo.

Kiểm tra nội dung và trạng thái:

```powershell
Get-Content .gitignore
git status --short
```

Khởi tạo repository và tạo commit đầu tiên:

```powershell
git init
git add Cargo.toml Cargo.lock README.md HUONG_DAN_XAY_DUNG_VA_DAY.md src web .gitignore
git status
git commit -m "Tao ung dung diem danh va tinh hoc phi"
```

Xem lại `git status` trước khi commit. Đảm bảo không thấy `diem_danh.db`, token, mật khẩu hay dữ liệu cá nhân của học sinh trong danh sách file được thêm.

## 6. Tạo GitHub repository và push

Trên GitHub, tạo repository trống, ví dụ tên `diem-danh-lop-hoc`. Nếu đã có commit local, không chọn tạo README, license hoặc `.gitignore` tự động trên GitHub để tránh cần ghép lịch sử ban đầu.

Thay URL dưới đây bằng URL repository của bạn:

```powershell
git branch -M main
git remote add origin https://github.com/TEN_TAI_KHOAN/diem-danh-lop-hoc.git
git push -u origin main
```

GitHub sẽ xác thực qua trình duyệt, Git Credential Manager hoặc SSH tùy cấu hình Git. Không đưa access token trực tiếp vào file mã nguồn hoặc commit.

Nếu remote `origin` đã tồn tại, xem URL hiện tại:

```powershell
git remote -v
```

Nếu cần đổi URL:

```powershell
git remote set-url origin https://github.com/TEN_TAI_KHOAN/diem-danh-lop-hoc.git
git push -u origin main
```

## 7. Những lần cập nhật tiếp theo

Sau khi chỉnh sửa mã nguồn:

```powershell
git status
git add src web README.md HUONG_DAN_XAY_DUNG_VA_DAY.md Cargo.toml Cargo.lock
git commit -m "Mo ta ngan gon thay doi"
git push
```

Trước khi commit, xem lại `git status` để chắc chắn file database không bị đưa vào commit.

## 8. Dùng ứng dụng từ mạng khác miễn phí

Với ứng dụng hiện tại, cách đơn giản và riêng tư là để máy tính đang chạy Rust làm máy chủ, rồi dùng **Tailscale Serve** để kết nối các thiết bị khác qua mạng Tailscale. Máy tính chủ cần luôn bật và có Internet; nếu tắt hoặc dừng ứng dụng, các thiết bị khác sẽ không truy cập được. Không cần mở cổng router.

Tailscale Personal hiện miễn phí cho tối đa 6 người dùng và không giới hạn thiết bị. Mỗi thiết bị truy cập (ví dụ máy tính chủ, laptop và điện thoại) cần cài Tailscale và đăng nhập vào cùng tailnet. Tailscale Serve cấp URL HTTPS riêng chỉ dùng được trong tailnet; không dùng **Funnel**, vì Funnel công khai dịch vụ ra Internet. [Gói Personal của Tailscale](https://tailscale.com/pricing?plan=personal), [hướng dẫn Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve).

### Cài và kết nối máy tính chủ

1. Cài Tailscale từ [tailscale.com/download](https://tailscale.com/download) trên máy Windows đang chạy ứng dụng.
2. Mở Tailscale, đăng nhập bằng tài khoản cá nhân và xác nhận thiết bị đã kết nối.
3. Khởi động web server từ thư mục dự án:

   ```powershell
   cargo run
   ```

4. Mở **PowerShell với quyền Administrator** ở máy tính chủ, chạy:

   ```powershell
   tailscale serve 3000
   ```

   Nếu Tailscale yêu cầu bật HTTPS cho tailnet, mở liên kết nó đưa ra và chấp thuận. Terminal sẽ in URL dạng `https://ten-may.ten-tailnet.ts.net`. Giữ cửa sổ `cargo run` và cửa sổ `tailscale serve` hoạt động. Có thể xem cấu hình đang chạy bằng `tailscale serve status`.

### Mở từ điện thoại hoặc máy tính ở mạng khác

1. Cài Tailscale trên thiết bị đó từ [tailscale.com/download](https://tailscale.com/download) (có bản cho điện thoại).
2. Đăng nhập đúng tài khoản/tailnet đã dùng ở máy chủ.
3. Mở URL `https://...ts.net` được in ở bước trên.

Chỉ thiết bị/người dùng được thêm vào tailnet mới vào được trang. Không gửi URL kèm quyền đăng nhập cho người không cần dùng danh sách học sinh.

### Tự chạy Serve ở chế độ nền

Sau khi lệnh foreground `tailscale serve 3000` hoạt động, có thể dừng bằng `Ctrl+C` rồi cấu hình chế độ nền:

```powershell
tailscale serve --bg 3000
tailscale serve status
```

Để tắt chia sẻ:

```powershell
tailscale serve --https=443 off
```

Nếu lệnh tắt báo không tìm thấy cấu hình, chạy `tailscale serve --help` và tắt port được liệt kê trong `tailscale serve status`. Tailscale Serve vẫn yêu cầu app Rust chạy trên cổng 3000.

**Điểm cần biết:** đây là truy cập từ xa qua máy tính của bạn, chưa phải hosting luôn bật. SQLite vẫn nằm trên máy chủ tại `diem_danh.db`, vì vậy dữ liệu không bị gửi lên Render hay Supabase; hãy giữ máy chủ bật và sao lưu database. Nếu muốn trang hoạt động cả khi máy tính của bạn tắt, cần thuê máy chủ/hosting có lưu trữ bền vững hoặc chuyển cơ sở dữ liệu sang dịch vụ cloud. Các gói hosting miễn phí thường có giới hạn và có thể ngủ hoặc xóa file local.

## 9. Triển khai ứng dụng lên máy chủ cloud

### Chạy trên một máy chủ Linux

Cài Rust trên máy build Linux hoặc dùng CI để tạo binary Linux. Binary Windows `.exe` không chạy trực tiếp trên Linux. Sau khi build được binary đúng hệ điều hành, chuyển các thành phần sau lên máy chủ:

- binary `diem-danh`;
- thư mục `web/`;
- thư mục có quyền ghi để tạo và giữ `diem_danh.db`.

Chạy binary từ thư mục có `web/`. Cần thiết lập dịch vụ (ví dụ systemd) để tự khởi động lại sau reboot, và reverse proxy HTTPS (ví dụ Caddy hoặc Nginx) nếu mở cho Internet.

**Lưu ý cấu hình hiện tại:** server bind vào `127.0.0.1:3000`, nên chỉ truy cập được từ chính máy chủ. Muốn cho người khác truy cập qua mạng, cần điều chỉnh bind address, cấu hình firewall và reverse proxy. Không nên mở ứng dụng trực tiếp ra Internet khi chưa bổ sung đăng nhập và phân quyền.

### Chọn hosting miễn phí

Hosting miễn phí thay đổi theo thời gian và nhiều gói miễn phí không giữ file cục bộ lâu dài. Trước khi triển khai, kiểm tra dịch vụ có hỗ trợ đồng thời:

1. Chạy binary Rust hoặc Docker;
2. mount persistent disk/volume;
3. cho phép ghi SQLite database vào volume đó;
4. giữ ứng dụng hoạt động theo chính sách của gói.

Nếu dịch vụ không cung cấp ổ đĩa bền vững, không dùng file SQLite cục bộ làm nơi lưu dữ liệu duy nhất. Có thể chuyển sang PostgreSQL miễn phí do nhà cung cấp hỗ trợ, nhưng cần cập nhật cấu hình và mã kết nối database trước khi deploy.

## 10. Backup và bảo vệ dữ liệu

- Dừng ứng dụng hoặc dùng SQLite backup API trước khi sao chép file database đang được ghi.
- Giữ bản sao `diem_danh.db` ở nơi an toàn, hạn chế người có quyền truy cập.
- Không commit database chứa tên, số điện thoại hoặc dữ liệu học sinh lên GitHub.
- Bản hiện tại chưa có đăng nhập, phân quyền, sao lưu tự động hay mã hóa database. Chỉ dùng trong môi trường phù hợp; trước khi đưa lên Internet để nhiều người truy cập, hãy bổ sung các phần này.

## 11. Xử lý lỗi thường gặp

### `cargo` không được nhận diện

Đóng rồi mở lại PowerShell sau khi cài Rust. Kiểm tra `cargo --version`; nếu vẫn lỗi, xác nhận thư mục `%USERPROFILE%\.cargo\bin` nằm trong `PATH`.

### Cổng 3000 đang được dùng

Đóng tiến trình cũ đang chạy ứng dụng hoặc đổi port trong `src/main.rs`, sau đó build/chạy lại.

### Trang web báo lỗi tải dữ liệu

Đảm bảo server Rust còn chạy, truy cập đúng `http://127.0.0.1:3000`, và thư mục `web` nằm cạnh thư mục làm việc mà server đang chạy.

### Dữ liệu biến mất sau khi đổi thư mục chạy

SQLite đang dùng đường dẫn tương đối `diem_danh.db`, nên file được tạo trong thư mục làm việc hiện tại. Chạy ứng dụng từ cùng thư mục lưu database hoặc cập nhật mã nguồn để cấu hình đường dẫn tuyệt đối ổn định.

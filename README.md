# Disk Usage

Ứng dụng macOS cho biết ổ đĩa đang bị thứ gì chiếm chỗ, thư mục nào phình ra theo thời gian, và có thể dọn gì mà không mất dữ liệu quan trọng.

Viết bằng Rust, gồm một app giao diện (dùng [gpui](https://www.gpui.rs)) và một công cụ dòng lệnh `diskusage`, dùng chung lịch sử quét. Giao diện bằng tiếng Việt.

## Tính năng

- **Ổ đĩa:** xem nhanh còn trống bao nhiêu và những thư mục nào chiếm nhiều chỗ nhất.
- **Duyệt thư mục:** đi từng cấp trong thư mục home, mục lớn nhất nằm trên cùng. Có thể chọn nhiều mục để mở trong Finder hoặc chuyển vào Thùng rác.
- **Thay đổi:** so sánh lần quét mới nhất với lần trước đó, 24 giờ, 7 ngày hoặc 30 ngày trước. App chỉ ra thư mục tăng, giảm nhiều nhất và vẽ biểu đồ tổng dung lượng.
- **Dọn dẹp:** gợi ý những thứ có thể xoá, chia nhóm theo mức độ an toàn và kèm lý do.
- **Tự quét theo lịch:** mặc định lúc 9:00 và 21:00 khi bật, chạy cả khi app đang đóng.

### Mức độ an toàn khi dọn dẹp

| Mức | Ý nghĩa | Ví dụ |
| --- | --- | --- |
| An toàn | Tự tạo lại khi cần, không mất dữ liệu | Cache ứng dụng, log, Xcode DerivedData |
| Tái tạo được | Lấy lại được nhưng tốn thời gian build hoặc tải | `node_modules`, `target` của Rust, cache npm/Cargo/Gradle |
| Cần xem lại | Có thể còn thứ bạn cần | Mô hình AI, file cài đặt trong Downloads, bản sao lưu iPhone, ổ đĩa ảo Docker |

Chỉ những mục từ 10 MB trở lên mới được gợi ý. App không tự xoá gì: bạn chọn, xác nhận, rồi app chuyển vào Thùng rác. Dung lượng chỉ thực sự được giải phóng khi bạn dọn sạch Thùng rác.

### Dữ liệu trình duyệt được bảo vệ

Hồ sơ, cookie, lịch sử và cache của các trình duyệt phổ biến (Safari, Chrome, Arc, Edge, Brave, Firefox…) không bao giờ được gợi ý xoá. Dữ liệu đăng nhập của các app Electron cũng vậy. App từ chối chuyển chúng, hoặc thư mục trình duyệt chứa chúng, vào Thùng rác.

## Cài đặt

### Tải bản dựng sẵn

Cần macOS 12 trở lên và máy dùng chip Apple (M1 trở lên).

1. Tải [Disk-Usage-macOS-arm64.dmg](https://github.com/hudy9x/disk-usage/releases/latest/download/Disk-Usage-macOS-arm64.dmg), hoặc chọn phiên bản ở trang [Releases](https://github.com/hudy9x/disk-usage/releases).
2. Mở file, kéo Disk Usage vào Applications rồi mở từ đó.
3. Lần đầu, macOS sẽ chặn vì app chưa được Apple xác minh (notarize). Vào **Cài đặt hệ thống › Quyền riêng tư & Bảo mật**, kéo xuống và bấm **Vẫn mở** (Open Anyway).

App hướng dẫn cấp quyền ở lần mở đầu, sau đó bạn bấm quét. Bản tải sẵn được ký ad-hoc, nên sau mỗi lần cập nhật phiên bản, bạn phải làm lại bước 3 và cấp lại quyền Full Disk Access.

### Tự build

Cần Rust bản stable mới và Xcode Command Line Tools.

```bash
./scripts/bundle.sh
```

Kết quả nằm ở `dist/Disk Usage.app`, có kèm sẵn CLI. Kéo app vào thư mục Applications rồi mở, không cần chạy thêm script nào.

Script ký app bằng chứng chỉ "Apple Development" đầu tiên tìm thấy. Muốn dùng chứng chỉ khác thì đặt biến `DISKUSAGE_SIGN_IDENTITY`. Nếu không có chứng chỉ nào, app được ký ad-hoc và bạn phải cấp lại quyền sau mỗi lần build.

### Cấp quyền Full Disk Access

Thiếu quyền này, macOS sẽ hỏi lại ở mỗi lần quét, và lần quét theo lịch có thể bị treo để chờ trả lời. App hiện màn hình hướng dẫn khi chưa có quyền; bạn cũng có thể tự bật trong **Cài đặt hệ thống › Quyền riêng tư & Bảo mật › Truy cập toàn bộ ổ đĩa**.

Quyền cấp cho app áp dụng cho cả lần quét theo lịch. Nếu chạy CLI từ terminal, hãy cấp quyền cho ứng dụng terminal đó.

Nếu không thấy Disk Usage trong danh sách, hãy thoát hẳn Cài đặt hệ thống (Cmd+Q) rồi mở lại, hoặc kéo app từ Finder vào danh sách.

### Bật lịch tự quét

Lịch tắt sẵn khi cài mới. Bấm nút đồng hồ ở góc trên bên phải của app để bật và chọn giờ.

Hãy đặt app vào Applications trước khi bật lịch. Lịch ghi nhớ vị trí của app, nên nếu chuyển app đi chỗ khác thì phải lưu lại lịch.

Đóng cửa sổ hoặc bấm Cmd+Q là thoát hẳn app, không để lại icon trên thanh menu. Lịch vẫn chạy khi app đã tắt; lần quét đang chạy dở trong app thì dừng.

### Gỡ cài đặt

Chạy các lệnh sau khi app vẫn còn trong Applications, để gỡ lịch và quyền:

```bash
"/Applications/Disk Usage.app/Contents/MacOS/diskusage" schedule remove
tccutil reset All local.diskusage.app
```

Sau đó thoát app và chuyển nó vào Thùng rác. Muốn xoá cả lịch sử quét và log thì xoá thêm các file trong bảng ở phần [Cách hoạt động](#cách-hoạt-động). Lịch sử quét đã xoá thì không khôi phục được.

## Dùng dòng lệnh

Khi phát triển, thay `diskusage` bằng `cargo run --release -p diskusage-cli --`.

| Lệnh | Công dụng |
| --- | --- |
| `diskusage scan` | Quét thư mục home và lưu kết quả; thêm `--root <thư mục>` để quét nơi khác |
| `diskusage list` | Liệt kê các lần quét đã lưu |
| `diskusage show` | In cây thư mục của lần quét mới nhất; chỉnh bằng `--depth` và `--top` |
| `diskusage diff --since 7d` | Xem thư mục nào tăng, giảm; nhận `prev`, `24h`, `7d`, `30d` |
| `diskusage cleanup` | Liệt kê gợi ý dọn dẹp, không xoá gì |
| `diskusage schedule install --hours 9,21` | Bật lịch tự quét |
| `diskusage schedule status` | Xem trạng thái lịch |
| `diskusage schedule remove` | Tắt lịch tự quét |

## Cách hoạt động

- **Đo dung lượng:** tính dung lượng thực chiếm trên đĩa, nên file thưa như `Docker.raw` không bị tính quá. Hard link chỉ tính một lần. Không đi theo symlink hay sang ổ đĩa khác.
- **Lịch sử:** mỗi lần quét chỉ lưu tổng dung lượng của thư mục ở hai cấp đầu và các thư mục sâu hơn từ 50 MB, để cơ sở dữ liệu luôn nhỏ. File lẻ không được lưu, nên gợi ý về file cài đặt trong Downloads chỉ có ngay sau khi quét trong app, không có trong `diskusage cleanup`.
- **Lịch tự quét:** là một launchd agent chạy CLI với mức ưu tiên thấp. Lần quét bị lỡ lúc máy ngủ sẽ chạy khi máy thức dậy.

| Dữ liệu | Vị trí |
| --- | --- |
| Lịch sử quét (SQLite) | `~/Library/Application Support/disk-usage/history.db` |
| Lịch tự quét | `~/Library/LaunchAgents/local.diskusage.scan.plist` |
| Log của lịch | `~/Library/Logs/disk-usage-scan.log` |

## Phát triển

| Thư mục | Nội dung |
| --- | --- |
| `crates/core` | Quét, lưu lịch sử, so sánh, quy tắc dọn dẹp, lịch launchd |
| `crates/cli` | Công cụ dòng lệnh `diskusage` |
| `crates/app` | App giao diện |
| `docs/index.html` | Trang giới thiệu, đăng qua GitHub Pages |
| `scripts/bundle.sh` | Build, đóng gói và ký app |
| `scripts/release.sh` | Tạo file `.dmg` để đăng lên GitHub Releases |
| `scripts/icon.sh` | Tạo lại `AppIcon.icns` sau khi sửa file SVG của icon |

Chạy app trực tiếp từ mã nguồn:

```bash
cargo run --release -p diskusage-app
```

Chạy test:

```bash
cargo test --workspace
```

Quy tắc dọn dẹp và danh sách dữ liệu được bảo vệ nằm trong `crates/core/src/cleanup.rs`.

## Giấy phép

Phát hành theo giấy phép [MIT](LICENSE).

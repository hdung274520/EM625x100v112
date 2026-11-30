# Nplay AIM — phần mềm cấu hình chuột

Phần mềm cấu hình cho chuột gaming **Nplay AIM10** (mã thiết bị M220, cảm biến PixArt PAW3325),
thay thế `GamingMS.exe` của hãng. Viết bằng Rust, không cần Wine.

Hỗ trợ đầu thu không dây USB `248a:5b2f` và cáp USB `248a:5b2e`.

> Đây là dự án cộng đồng, viết bằng cách dịch ngược giao thức HID. Dự án không liên kết với hãng sản xuất chuột.

| Hệ điều hành | Tình trạng |
|---|---|
| Linux (đã dùng trên Fedora, KDE Wayland) | Đầy đủ |
| Windows | Mới kiểm tra biên dịch: chưa có icon khay, ô DPI, tự khởi động. Cần bản Windows dùng được thì lấy bản Python/Qt cũ ở commit [`5a7f14d`](https://github.com/hdung274520/EM625x100v112/tree/5a7f14d/windows-native) |

## Cài đặt trên Fedora

Cần [Rust](https://rustup.rs) và `gcc`.

```bash
cargo install cargo-generate-rpm      # một lần
cargo build --release
cargo generate-rpm                    # tạo target/generate-rpm/nplayaim-*.rpm
sudo dnf install ./target/generate-rpm/nplayaim-*.rpm
```

Gói cài lệnh `nplayaim`, mục **Nplay AIM** trong menu ứng dụng, udev rule (không cần quyền root khi dùng)
và mục **tự chạy nền khi đăng nhập**. App bắt đầu chạy từ lần đăng nhập kế tiếp; muốn chạy ngay thì mở
từ menu ứng dụng. Nếu app báo không có quyền, rút đầu thu ra rồi cắm lại.

Muốn tắt tự chạy: **Tùy chọn → Chạy nền khi đăng nhập**.
Cập nhật: tăng `version` trong `Cargo.toml`, làm lại ba lệnh cuối.
Gỡ: `sudo dnf remove nplayaim` (hồ sơ trong `~/.config/nplayaim` được giữ lại).

## Tính năng

- **Nút bấm:** gán 6 nút — chuột, DPI vòng lặp/tăng/giảm, khóa DPI, phím bắn, nhấn ba lần, phím đơn hoặc
  tổ hợp phím, phím media, macro, chuyển hiệu ứng đèn, tắt nút.
- **DPI:** 6 mức (200–10000), bật/tắt từng mức, màu đèn báo cho từng mức, tự đồng bộ khi bấm nút DPI trên chuột.
- **Đèn LED:** tắt, nhịp thở, đứng yên, neon.
- **Tần số:** 125 / 250 / 500 / 1000 Hz.
- **Nguồn:** % pin và trạng thái sạc, thời gian tự ngủ, tắt đèn khi di chuột, cảnh báo pin yếu (≤ 15 %).
- **Macro:** ghi phím, chuột và cuộn kèm độ trễ thực, sửa từng sự kiện, tối đa 125 sự kiện.
- **Hồ sơ:** 5 hồ sơ, đổi tên, nhập/xuất JSON. Chuyển hồ sơ sẽ ghi toàn bộ cấu hình vào chuột.

Mọi thay đổi được ghi vào chuột ngay. Nếu lúc đó chuột đang ngủ, app tự đồng bộ khi chuột thức dậy.
Hồ sơ lưu tại `~/.config/nplayaim/state.json`.

### Chạy nền

Đóng cửa sổ thì app vẫn ở khay hệ thống. Menu khay: chọn mức DPI, đổi hồ sơ, cách hiển thị DPI, thoát.

- **Hiện nhanh** (mặc định): khi đổi DPI, một ô hiện số ở góc dưới phải trong 2,5 giây. Nơi không hỗ trợ
  Wayland layer-shell (GNOME, X11) thì hiện thông báo.
- **Luôn hiện:** vẽ số DPI lên icon khay.

### Giao diện

Màu đi theo hệ thống và tự đổi trong vài giây: trên KDE lấy cả bảng màu, desktop khác lấy sáng/tối và màu
nhấn. Chữ luôn được chỉnh để đủ tương phản.

### Dòng lệnh

```bash
nplayaim info                      # pin, firmware, mức DPI hiện tại
nplayaim dpi 800 1600 3200 --current 2
nplayaim polling 1000
nplayaim apply 2                   # ghi hồ sơ 2 vào chuột
nplayaim reset                     # khôi phục cài đặt gốc
```

### Hạn chế

Khi ghi macro, bàn phím số được ghi thành phím hàng chính (thư viện giao diện không phân biệt).

## Phát triển

```bash
cargo run                                   # giao diện
cargo test
cargo clippy --all-targets -- -D warnings
```

Chạy từ mã nguồn mà chưa cài gói thì cần udev rule:

```bash
sudo install -m 644 packaging/70-nplayaim.rules /etc/udev/rules.d/
sudo udevadm control --reload && sudo udevadm trigger
```

```
src/            lõi (protocol, actions, profile, core, palette, device) và gui/
tests/          so gói tin với phần mềm gốc và với hồ sơ mẫu
packaging/      udev rule, mục menu, mục tự khởi động
PROTOCOL.md     giao thức HID đã dịch ngược
```

## Giấy phép

MIT. Font nhúng trong `assets/fonts/`: Be Vietnam Pro và Chakra Petch (OFL), icon Phosphor (MIT).

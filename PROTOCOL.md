# Giao thức HID của Nplay AIM10 / M220

Mỗi lệnh là một HID feature report dài 33 byte, report ID `0x0c`, gửi tới giao diện vendor `0xff00`:

```
0c 01 CMD 00 SEQ 01 LEN DATA…
```

| CMD | Dữ liệu |
|---|---|
| `04` | phím: `slot, b0, b1, b2`. Slot: trái 0, phải 1, giữa 2, lùi 3, tiến 4, DPI 5 |
| `05` | DPI: `(mức_hiện_tại<<4)\|số_mức_bật, mask, 6 × u16le mã` (mã = chỉ số trong bảng PAW3325 + 1) |
| `06` | màu đèn DPI: 8 × RGB |
| `07` | polling: chu kỳ ms (1/2/4/8) |
| `08` | đèn: `mode, (độ_sáng<<4)\|tốc_độ, [n, n×RGB]` |
| `0b` | `phút_ngủ, tắt_đèn_khi_di_chuyển` |
| `0c` | `đánh_thức_bằng_chuyển_động` |
| `0e` | macro: byte 5 = `(chunk<<4)\|số_chunk`, `slot`, 25 byte sự kiện (3 byte mỗi sự kiện) |
| `0f` | `ff` = khôi phục cài đặt gốc |
| `20` | hỏi thông tin. Đọc phản hồi bằng GET_FEATURE: model `[8:12]`, firmware `[12:14]`, cảm biến `[15]`, DPI `[16]`, pin `[18]`, sạc `[19]`, online `[21]` |

Mã chức năng phím: `10 mask` chuột, `30 chu_kỳ lần` phím bắn, `40 01/02/03` DPI vòng lặp/tăng/giảm,
`50 n` khóa DPI (DPI = (n+1)×100), `60 04` đổi hiệu ứng, `70 mods key` tổ hợp phím, `80 usage_le` media,
`90 (mode<<4)|slot count` macro, `00` tắt.

`tests/captured.rs` so sánh gói tin của chương trình với 24 gói tin thật bắt được từ phần mềm gốc.

Đầu thu bỏ qua lệnh có `SEQ` trùng với lệnh ngay trước, nên mỗi tiến trình bắt đầu từ một số khác nhau.

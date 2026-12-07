# PC Monitor

Phần mềm desktop nhẹ viết bằng **Rust** (`eframe` / `egui`) dành cho Windows, giúp theo dõi **nhiệt độ, nguồn điện và tài nguyên hệ thống** (CPU, RAM, GPU, ổ đĩa và tiến trình) theo thời gian thực.

## Tính năng chính

- **Đa ngôn ngữ (8 ngôn ngữ)**: Hỗ trợ chuyển đổi trực tiếp trên thanh tiêu đề và tự động ghi nhớ tuỳ chọn (`%APPDATA%\PC_Monitor\config.json`):
  - Tiếng Việt (`VI`), English (`EN`), 简体中文 (`ZH`), 日本語 (`JA`), 한국어 (`KO`), Français (`FR`), Deutsch (`DE`), Español (`ES`).
  - Tự động nạp font fallback CJK từ Windows (`Segoe UI`, `Microsoft YaHei`, `Yu Gothic`, `Malgun Gothic`).
- **Tổng quan (Overview)**: Hiển thị nhanh thông tin máy, uptime, mức sử dụng CPU/RAM/GPU/ổ đĩa và biểu đồ lịch sử.
- **Nhiệt độ & Nguồn điện (Thermal & Power)**: Thu thập cảm biến nhiệt độ, pin/nguồn điện qua Windows API và WMI.
- **CPU & RAM**: Chi tiết mức sử dụng CPU theo nhân, bộ nhớ RAM đang dùng, khả dụng và thông tin từng thanh DIMM.
- **GPU & Ổ đĩa**: Thông tin GPU (DXGI / NVML) và trạng thái ổ đĩa vật lý / phân vùng logic.
- **Tiến trình (Processes)**: Theo dõi danh sách tiến trình, hỗ trợ sắp xếp theo CPU hoặc RAM.
- **Xuất báo cáo JSON**:
  - Trực tiếp từ giao diện ứng dụng (`pc_monitor_report_<timestamp>.json`).
  - Qua dòng lệnh:
    ```powershell
    PC_Monitor.exe --dump snapshot.json
    ```

## Tải xuống bản build sẵn

Tải file `PC_Monitor.exe` mới nhất tại mục [Releases](https://github.com/markrejci19/pc-monitor/releases).

## Build từ mã nguồn

Yêu cầu:
- Windows 10/11
- [Rust toolchain](https://rustup.rs/) (edition 2021)

```powershell
git clone https://github.com/markrejci19/pc-monitor.git
cd pc-monitor
cargo build --release
```

File thực thi sau khi build nằm tại `target\release\PC_Monitor.exe`.

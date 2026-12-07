# PC Monitor

Phần mềm desktop nhẹ viết bằng **Rust** (`eframe` / `egui`) dành cho Windows, giúp theo dõi **nhiệt độ, nguồn điện và tài nguyên hệ thống** (CPU, RAM, GPU, ổ đĩa và tiến trình) theo thời gian thực.

## Tính năng chính

- **Tổng quan (Overview)**: Hiển thị nhanh thông tin máy, uptime, mức sử dụng CPU/RAM/GPU/ổ đĩa và biểu đồ lịch sử.
- **Nhiệt độ & Nguồn điện (Thermal & Power)**: Thu thập cảm biến nhiệt độ, pin/nguồn điện qua Windows API và WMI.
- **CPU & RAM**: Chi tiết mức sử dụng CPU theo nhân, bộ nhớ RAM đang dùng và khả dụng.
- **GPU & Ổ đĩa**: Thông tin GPU (DXGI / native GPU probe) và trạng thái phân vùng/ổ đĩa.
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

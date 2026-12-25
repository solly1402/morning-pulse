<div align="center">

# ☕ Morning Pulse 🦀

**Trợ lý AI viết bằng Rust tự động tổng hợp, dịch & phân tích chuyên sâu tin tức Công Nghệ + Bóng Đá Thế Giới mỗi sáng**

[![Daily Digest Workflow](https://img.shields.io/badge/GitHub_Actions-Automated_05%3A45_AM-2088FF?style=for-the-badge&logo=github-actions&logoColor=white)](./.github/workflows/daily_digest.yml)
[![Rust 2021](https://img.shields.io/badge/Rust-100%25_Async_Tokio-DEA584?style=for-the-badge&logo=rust&logoColor=black)](./Cargo.toml)
[![Gemini 3 AI](https://img.shields.io/badge/AI-Google_Gemini_3_%7C_OpenAI-8E75B2?style=for-the-badge&logo=googlegemini&logoColor=white)](https://aistudio.google.com/)
[![License: MIT](https://img.shields.io/badge/License-MIT-success?style=for-the-badge)](./LICENSE)

*Mỗi sáng thức dậy lúc **05:45** với một bản tin tạp chí tiếng Việt sắc sảo gửi thẳng về **Discord**, **Telegram** và lưu trữ ngay trên **GitHub** — vận hành siêu tốc bằng **Rust (`tokio` + `reqwest`)** trên GitHub Actions.*

[📚 Xem Kho Lưu Trữ Bản Tin Hàng Ngày (Daily Digests)](./digests/README.md)

</div>

---

## ✨ Tính năng nổi bật (v2.0 — Rust Edition)

- ⚡ **Hiệu năng Async Rust 100%:**
  - Biên dịch ra một file thực thi duy nhất (`morning-pulse`), thu thập đồng thời tất cả nguồn tin và đọc sâu song song hàng chục bài báo + bình luận chỉ trong vài giây với `tokio` & `futures`.
- 🔍 **Đa nguồn tin chất lượng + Chống rỗng chuyên mục thông minh:**
  - 🚀 **GitHub Trending:** Các dự án mã nguồn mở tăng sao nhanh nhất ngày kèm ảnh thẻ OpenGraph chính chủ.
  - 🟧 **Hacker News:** Các bài viết kỹ thuật trang nhất kèm tóm tắt bình luận sôi nổi từ cộng đồng HN.
  - 👽 **Cộng đồng Dev & Reddit:** Tổng hợp `r/programming`, `r/technology`, `r/LocalLLaMA`, `r/soccer` (kèm cơ chế tự động chuyển sang *Lobste.rs* & *DEV.to* khi chạy trên IP Datacenter bị Reddit chặn).
  - 📰 **Báo Công Nghệ:** *TechCrunch*, *The Verge*, *VnExpress Số Hóa*.
  - ⚽ **Bóng Đá Thế Giới:** *BBC Sport Football*, *The Guardian Football*, *VnExpress Thể Thao*.
  - 🧹 **Over-fetch & Lọc trùng 7 ngày (`seen_history.json`):** Quét dư ứng viên và lọc bỏ URL đã gửi trước khi cắt `limit`, đồng thời dọn sạch tracking params (`utm_*`, `at_medium`...) giúp mọi chuyên mục luôn đầy ắp tin mới 100%.
- 🌤️ **Trợ Lý Đầu Ngày & Nhịp Đập Thị Trường:**
  - 📅 **Lịch Âm Việt Nam** (thuật toán thiên văn GMT+7) + nhắc ngày Rằm, Mùng 1 và các dịp lễ lớn.
  - 😷 **Thời tiết & Chỉ số bụi mịn AQI** tại **Biên Hoà (Đồng Nai)**, **TP.HCM**, **Hà Nội**.
  - 💰 **Tỷ giá thời gian thực:** `USD/VND`, `Vàng (XAU/oz)`, `Bitcoin (BTC)`, `Ethereum (ETH)` hoạt động toàn cầu.
  - ⭐ **Radar Đội Bóng Yêu Thích:** Thứ hạng tiếng Việt, chuỗi icon phong độ 5 trận gần nhất (`🟢` Thắng · `🟡` Hòa · `🔴` Thua) và lịch đá sân nhà/sân khách tiếp theo.
- 🧠 **Biên tập tạp chí & Góc Nâng Tầm Mỗi Sáng bằng Gemini 3:**
  - Dịch 100% tiêu đề sang tiếng Việt, tách riêng nhãn độ nóng (`` `🔥 CHẤN ĐỘNG` ``, `` `🛠️ ĐÁNG THỬ` ``...) khỏi hyperlink để không bao giờ vỡ link Markdown.
  - Cấu trúc tóm tắt 3 tầng thoáng mắt: **📌 Cốt lõi** · **🔍 Chi tiết** · **🗣️ Góc nhìn**.
  - **🏆 Đọc lướt 30 giây (Top 3)** + **💡 Mỗi sáng 1 Kiến thức đắt giá & 🇬🇧 3 Thuật ngữ tiếng Anh chuyên ngành**.
- 📬 **Đa kênh hiển thị tối ưu:**
  - 💬 **Discord Webhook:** Bố cục Magazine Cards có ảnh bìa `og:image`, thanh **Mục lục nhảy nhanh** (TOC), nút nhảy lên đầu bản tin và vạch chốt sổ cuối ngày.
  - 📱 **Telegram Bot:** Định dạng HTML `<blockquote>` sạch đẹp, tự động ghim (Auto-Pin) tin mở đầu mỗi sáng.
  - 📄 **GitHub Daily Digest:** Xuất bản `digests/YYYY-MM-DD.md` và tự động phân nhóm mục lục `digests/README.md` theo từng tháng.

---

## 🗂️ Cấu trúc dự án

```text
morning-pulse/
├── .github/workflows/
│   └── daily_digest.yml          # CI/CD biên dịch Rust (có cache) & chạy tự động mỗi sáng
├── digests/                      # Kho lưu trữ bản tin Markdown hàng ngày & lịch sử lọc trùng
├── src/
│   ├── main.rs                   # Điểm chạy chính (Tokio async runtime & unit tests)
│   ├── config.rs                 # Đọc config.yaml & biến môi trường (.env)
│   ├── models.rs                 # Kiểu dữ liệu mạnh (NewsItem, DigestSection, MorningDigest)
│   ├── utils.rs                  # Xử lý UTF-8 an toàn, làm sạch URL & chuẩn hóa badge/title
│   ├── scrapers/                 # Bộ thu thập async (GitHub, HN, Reddit/Dev, RSS, Thời tiết, Lịch Âm)
│   ├── summarizer/               # Bộ biên tập AI (Gemini 3 cascade + OpenAI fallback)
│   └── notifiers/                # Bộ xuất bản giao diện mới (Discord, Telegram, Markdown)
├── Cargo.toml                    # Cấu hình dependencies Rust
├── config.yaml                   # Tùy chỉnh nguồn tin, CLB bóng đá yêu thích & model AI
└── .env.example                  # Mẫu biến môi trường
```

---

## 🚀 Hướng dẫn chạy trên máy cá nhân (Local)

```bash
# 1. Tạo file .env từ mẫu và điền API Key / Webhook
cp .env.example .env

# 2. Chạy bộ kiểm thử đơn vị (Unit Tests)
cargo test

# 3. Chạy thử chế độ Dry-Run (Thu thập tin + AI tóm tắt + Xuất Markdown, không bắn Discord/Telegram)
cargo run --release -- --dry-run

# 4. Chạy đầy đủ (Gửi bản tin trực tiếp qua Discord & Telegram)
cargo run --release
```

---

## 📄 Giấy phép (License)

Dự án được phân phối dưới giấy phép **MIT License**.

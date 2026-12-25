use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use log::info;

use crate::models::MorningDigest;

fn format_md_summary(summary: &str) -> String {
    let mut lines = Vec::new();
    for raw_line in summary.lines() {
        let line = raw_line.trim().trim_start_matches('•').trim();
        if line.is_empty() {
            continue;
        }
        let styled = if let Some(rest) = line.strip_prefix("📌 Cốt lõi:") {
            format!("> 📌 **Cốt lõi:** {}", rest.trim())
        } else if let Some(rest) = line.strip_prefix("🔍 Chi tiết:") {
            format!("> 🔍 **Chi tiết:** {}", rest.trim())
        } else if let Some(rest) = line.strip_prefix("🗣️ Góc nhìn:") {
            format!("> 🗣️ **Góc nhìn:** {}", rest.trim())
        } else if let Some(rest) = line.strip_prefix("🗣️ Góc nhìn & Tranh luận:") {
            format!("> 🗣️ **Góc nhìn:** {}", rest.trim())
        } else if let Some(rest) = line.strip_prefix("💡 Đáng chú ý:") {
            format!("> 💡 **Đáng chú ý:** {}", rest.trim())
        } else {
            format!("> {}", line)
        };
        lines.push(styled);
    }
    lines.join("\n")
}

pub fn render_digest_markdown(digest: &MorningDigest) -> String {
    let total_items: usize = digest.sections.iter().map(|s| s.items.len()).sum();
    let mut lines = vec![
        format!("# ☕ Morning Pulse — Bản Tin Sáng `{}`", digest.date_str),
        String::new(),
        format!("> {}", digest.greeting),
        ">".to_string(),
        format!(
            "> 📊 **{} tin mới** · 🗂️ **{} chuyên mục** · ⏱️ **~{} phút đọc**",
            total_items,
            digest.sections.len(),
            digest.reading_time_min
        ),
        String::new(),
    ];

    if !digest.date_lunar_line.is_empty()
        || !digest.weather_summary.is_empty()
        || !digest.market_ticker.is_empty()
        || !digest.club_radar.is_empty()
        || !digest.football_matches.is_empty()
    {
        lines.push("## 🌤️ Trợ Lý Đầu Ngày & Nhịp Đập Thị Trường".to_string());
        lines.push(String::new());
        if !digest.date_lunar_line.is_empty() {
            lines.push(digest.date_lunar_line.clone());
            lines.push(String::new());
        }
        if !digest.weather_summary.is_empty() {
            lines.push(digest.weather_summary.clone());
            lines.push(String::new());
        }
        if !digest.market_ticker.is_empty() {
            lines.push("### 💰 Nhịp Đập Thị Trường".to_string());
            lines.push(String::new());
            lines.push(format!("• {}", digest.market_ticker));
            lines.push(String::new());
        }
        if !digest.club_radar.is_empty() || !digest.football_matches.is_empty() {
            lines.push("### ⚽ Tâm Điểm Sân Cỏ & Radar Đội Bóng".to_string());
            lines.push(String::new());
            if !digest.club_radar.is_empty() {
                lines.push(digest.club_radar.clone());
                lines.push(String::new());
            }
            if !digest.football_matches.is_empty() {
                lines.push("**🗓️ Lịch & Kết quả đáng chú ý hôm nay:**".to_string());
                lines.push(digest.football_matches.clone());
                lines.push(String::new());
            }
        }
        lines.push("---".to_string());
        lines.push(String::new());
    }

    if !digest.top_highlights.is_empty() {
        lines.push("## 🏆 Đọc Lướt 30 Giây — Top 3 Tin Không Thể Bỏ Lỡ".to_string());
        lines.push(String::new());
        for (idx, hl) in digest.top_highlights.iter().enumerate() {
            let badge_str = hl
                .badge
                .as_deref()
                .filter(|b| !b.is_empty())
                .map(|b| format!(" · `{}`", b))
                .unwrap_or_default();
            lines.push(format!(
                "{}. `{}`{} **[{}]({})**",
                idx + 1,
                hl.category_label,
                badge_str,
                hl.title,
                hl.url
            ));
            lines.push(format!("   > {}", hl.takeaway));
            lines.push(String::new());
        }
        lines.push("---".to_string());
        lines.push(String::new());
    }

    lines.push("## 📌 Bức Tranh Toàn Cảnh".to_string());
    lines.push(String::new());
    lines.push(digest.ai_overview.clone());
    lines.push(String::new());
    lines.push("---".to_string());
    lines.push(String::new());

    for sec in &digest.sections {
        lines.push(format!("## {} {}", sec.emoji, sec.title));
        lines.push(String::new());
        if !sec.ai_commentary.is_empty() {
            lines.push(format!("> 💡 **Góc nhìn AI:** *{}*", sec.ai_commentary));
            lines.push(String::new());
        }

        for (idx, item) in sec.items.iter().enumerate() {
            lines.push(format!("### {}. [{}]({})", idx + 1, item.title, item.url));

            let mut pills = Vec::new();
            if let Some(b) = &item.badge {
                if !b.is_empty() {
                    pills.push(format!("`{}`", b));
                }
            }
            if let Some(meta) = &item.extra_meta {
                if !meta.is_empty() {
                    pills.push(format!("`{}`", meta));
                }
            } else if !item.source.is_empty() {
                pills.push(format!("`{}`", item.source));
            }
            if let Some(sc) = &item.score {
                if !sc.is_empty() {
                    pills.push(format!("`{}`", sc));
                }
            }
            if let Some(comm) = &item.comments_url {
                if !comm.is_empty() && comm != &item.url {
                    pills.push(format!("[💬 Thảo luận]({})", comm));
                }
            }

            if !pills.is_empty() {
                lines.push(format!("🏷️ {}", pills.join(" · ")));
                lines.push(String::new());
            }

            if !item.summary.is_empty() {
                lines.push(format_md_summary(&item.summary));
                lines.push(String::new());
            }
        }

        lines.push("---".to_string());
        lines.push(String::new());
    }

    if !digest.concept_of_the_day.is_empty() || !digest.daily_vocab.is_empty() {
        lines.push("## 🧠 Góc Nâng Tầm Mỗi Sáng".to_string());
        lines.push(String::new());
        if !digest.concept_of_the_day.is_empty() {
            lines.push("### 💡 Mỗi Sáng 1 Kiến Thức Đắt Giá".to_string());
            lines.push(String::new());
            lines.push(format!("> {}", digest.concept_of_the_day));
            lines.push(String::new());
        }
        if !digest.daily_vocab.is_empty() {
            lines.push("### 🇬🇧 3 Thuật Ngữ Tiếng Anh Chuyên Ngành".to_string());
            lines.push(String::new());
            for v in &digest.daily_vocab {
                lines.push(format!("- {}", v));
            }
            lines.push(String::new());
        }
        lines.push("---".to_string());
        lines.push(String::new());
    }

    lines.push("*Bản tin được biên tập tự động bởi **Morning Pulse (Rust Edition 🦀)**.*".to_string());
    lines.join("\n") + "\n"
}

fn is_date_digest_filename(name: &str) -> bool {
    if name.len() != 13 || !name.ends_with(".md") {
        return false;
    }
    let stem = &name[..10];
    let bytes = stem.as_bytes();
    bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
}

pub fn save_markdown_digest(
    digest: &MorningDigest,
    base_dir: &Path,
    rel_dir: &str,
) -> Result<PathBuf> {
    let out_dir = base_dir.join(rel_dir);
    fs::create_dir_all(&out_dir)?;

    let file_path = out_dir.join(format!("{}.md", digest.date_str));
    let md_content = render_digest_markdown(digest);
    fs::write(&file_path, md_content)?;

    // Gom nhóm kho lưu trữ theo từng Tháng (YYYY-MM) để trang digests/README.md luôn gọn đẹp dù có hàng trăm bản tin
    let mut by_month: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut total_count = 0usize;

    if let Ok(entries) = fs::read_dir(&out_dir) {
        for entry in entries.flatten() {
            if entry.path().is_file() {
                if let Some(fname) = entry.file_name().to_str() {
                    if is_date_digest_filename(fname) {
                        let date_stem = fname[..10].to_string();
                        let ym = fname[..7].to_string(); // YYYY-MM
                        by_month.entry(ym).or_default().push(date_stem);
                        total_count += 1;
                    }
                }
            }
        }
    }

    let mut index_lines = vec![
        "# 📚 Kho Lưu Trữ Bản Tin Hàng Ngày (Daily Digests)".to_string(),
        String::new(),
        format!(
            "> Tổng cộng **{} bản tin** đã được lưu trữ tự động (sắp xếp từ mới nhất).",
            total_count
        ),
        String::new(),
    ];

    for (ym, mut dates) in by_month.into_iter().rev() {
        dates.sort_by(|a, b| b.cmp(a));
        let parts: Vec<&str> = ym.split('-').collect();
        let header_label = if parts.len() == 2 {
            format!("Tháng {}/{}", parts[1], parts[0])
        } else {
            ym
        };
        index_lines.push(format!("### 🗓️ {} ({} bản tin)", header_label, dates.len()));
        index_lines.push(String::new());
        for d in dates {
            index_lines.push(format!("- 📅 **[{}](./{}.md)**", d, d));
        }
        index_lines.push(String::new());
    }

    fs::write(out_dir.join("README.md"), index_lines.join("\n"))?;
    info!("📄 Đã xuất bản trang Daily Digest: {}", file_path.display());
    Ok(file_path)
}

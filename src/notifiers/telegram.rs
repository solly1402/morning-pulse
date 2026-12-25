use std::time::Duration;

use log::{debug, error, info, warn};
use regex::Regex;
use reqwest::Client;
use serde_json::{json, Value};

use crate::models::{DigestSection, MorningDigest};
use crate::utils::{escape_html, num_badge, truncate_chars};

const MAX_TELEGRAM_CHARS: usize = 3650;

async fn discover_chat_id(client: &Client, bot_token: &str) -> String {
    let url = format!("https://api.telegram.org/bot{}/getUpdates", bot_token);
    if let Ok(resp) = client.get(&url).timeout(Duration::from_secs(10)).send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(results) = val["result"].as_array() {
                    for upd in results.iter().rev() {
                        let chat = if !upd["message"].is_null() {
                            &upd["message"]["chat"]
                        } else {
                            &upd["my_chat_member"]["chat"]
                        };
                        if let Some(cid) = chat["id"].as_i64() {
                            info!("🔍 Đã tự động tìm thấy Telegram Chat ID: {}", cid);
                            return cid.to_string();
                        }
                    }
                }
            }
        }
    }
    String::new()
}

/// Chuyển Markdown đơn giản sang HTML chuẩn Telegram, tuyệt đối không tạo thẻ lồng chéo gây lỗi 400.
fn md_to_telegram_html(text: &str) -> String {
    let escaped = escape_html(text);

    let re_code = Regex::new(r"`([^`\n]+?)`").unwrap();
    let step1 = re_code.replace_all(&escaped, "<code>$1</code>");

    let re_bold = Regex::new(r"\*\*([^\*\n]+?)\*\*").unwrap();
    let step2 = re_bold.replace_all(&step1, "<b>$1</b>");

    let re_italic = Regex::new(r"\*([^\*\n]+?)\*").unwrap();
    let step3 = re_italic.replace_all(&step2, "<i>$1</i>");

    let re_link = Regex::new(r#"\[([^\[\]\n]+?)\]\((https?://[^\)\s]+)\)"#).unwrap();
    let step4 = re_link.replace_all(&step3, r#"<a href="$2">$1</a>"#);

    step4.into_owned()
}

fn format_summary_html(summary: &str) -> String {
    let mut lines = Vec::new();
    for raw_line in summary.lines() {
        let line = raw_line.trim().trim_start_matches('•').trim();
        if line.is_empty() {
            continue;
        }
        let escaped = escape_html(line);
        let styled = if let Some(rest) = escaped.strip_prefix("📌 Cốt lõi:") {
            format!("📌 <b>Cốt lõi:</b> {}", rest.trim())
        } else if let Some(rest) = escaped.strip_prefix("🔍 Chi tiết:") {
            format!("🔍 <b>Chi tiết:</b> {}", rest.trim())
        } else if let Some(rest) = escaped.strip_prefix("🗣️ Góc nhìn:") {
            format!("🗣️ <b>Góc nhìn:</b> {}", rest.trim())
        } else if let Some(rest) = escaped.strip_prefix("🗣️ Góc nhìn &amp; Tranh luận:") {
            format!("🗣️ <b>Góc nhìn:</b> {}", rest.trim())
        } else if let Some(rest) = escaped.strip_prefix("💡 Đáng chú ý:") {
            format!("💡 <b>Đáng chú ý:</b> {}", rest.trim())
        } else {
            escaped
        };
        lines.push(styled);
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("<blockquote>{}</blockquote>", lines.join("\n"))
    }
}

fn build_section_messages(sec: &DigestSection) -> Vec<String> {
    let mut header_lines = vec![
        "━━━━━━━━━━━━━━━━━━━━".to_string(),
        format!("{} <b>{}</b>", sec.emoji, escape_html(&sec.title.to_uppercase())),
        "━━━━━━━━━━━━━━━━━━━━".to_string(),
    ];
    if !sec.ai_commentary.is_empty() {
        header_lines.push(format!("💡 <i>{}</i>", escape_html(&sec.ai_commentary)));
    }
    let header_str = header_lines.join("\n");

    let mut item_blocks = Vec::new();
    for (i, item) in sec.items.iter().enumerate() {
        let num = num_badge(i + 1);
        let title_esc = escape_html(&item.title);
        let url_esc = escape_html(&item.url);

        let mut pills = Vec::new();
        if let Some(b) = &item.badge {
            if !b.is_empty() {
                pills.push(format!("<code>{}</code>", escape_html(b)));
            }
        }
        if let Some(meta) = &item.extra_meta {
            if !meta.is_empty() {
                pills.push(format!("<code>{}</code>", escape_html(meta)));
            }
        } else if !item.source.is_empty() {
            pills.push(format!("<code>{}</code>", escape_html(&item.source)));
        }
        if let Some(sc) = &item.score {
            if !sc.is_empty() {
                pills.push(format!("<code>{}</code>", escape_html(sc)));
            }
        }
        if let Some(comm) = &item.comments_url {
            if !comm.is_empty() && comm != &item.url {
                pills.push(format!(r#"<a href="{}">💬 Thảo luận</a>"#, escape_html(comm)));
            }
        }

        let mut b_lines = vec![format!(r#"{} <a href="{}"><b>{}</b></a>"#, num, url_esc, title_esc)];
        if !pills.is_empty() {
            b_lines.push(pills.join(" · "));
        }
        let quote_html = format_summary_html(&item.summary);
        if !quote_html.is_empty() {
            b_lines.push(quote_html);
        }
        item_blocks.push(b_lines.join("\n"));
    }

    let mut messages = Vec::new();
    let mut current_msg = header_str;
    for ib in item_blocks {
        let candidate = format!("{}\n\n{}", current_msg, ib);
        if candidate.chars().count() <= MAX_TELEGRAM_CHARS {
            current_msg = candidate;
        } else {
            messages.push(current_msg);
            current_msg = format!(
                "<b>{} {} (tiếp)</b>\n\n{}",
                sec.emoji,
                escape_html(&sec.title.to_uppercase()),
                ib
            );
        }
    }
    if !current_msg.is_empty() {
        messages.push(current_msg);
    }
    messages
}

fn build_header_messages(digest: &MorningDigest) -> Vec<String> {
    let total_items: usize = digest.sections.iter().map(|s| s.items.len()).sum();
    let mut part1 = vec![
        format!(
            "<pre>╔════════════════════════════════════╗\n║   ☀️ MORNING PULSE • {}   ║\n╚════════════════════════════════════╝</pre>",
            escape_html(&digest.display_date)
        ),
        format!(
            "📊 <code>{} tin mới</code> · 🗂️ <code>{} mục</code> · ⏱️ <code>~{} phút đọc</code>",
            total_items,
            digest.sections.len(),
            digest.reading_time_min
        ),
    ];

    if !digest.date_lunar_line.is_empty() {
        part1.push(md_to_telegram_html(&digest.date_lunar_line));
    }
    part1.push(String::new());

    if !digest.weather_summary.is_empty() || !digest.market_ticker.is_empty() {
        part1.push("🌤️ <b>THỜI TIẾT &amp; NHỊP ĐẬP THỊ TRƯỜNG</b>".to_string());
        let mut assistant_blocks = Vec::new();
        if !digest.weather_summary.is_empty() {
            assistant_blocks.push(md_to_telegram_html(&digest.weather_summary));
        }
        if !digest.market_ticker.is_empty() {
            assistant_blocks.push(md_to_telegram_html(&digest.market_ticker));
        }
        part1.push(format!("<blockquote>{}</blockquote>", assistant_blocks.join("\n\n")));
        part1.push(String::new());
    }

    if !digest.club_radar.is_empty() || !digest.football_matches.is_empty() {
        part1.push("⚽ <b>RADAR ĐỘI BÓNG &amp; LỊCH ĐẤU</b>".to_string());
        let mut fb_blocks = Vec::new();
        if !digest.club_radar.is_empty() {
            fb_blocks.push(md_to_telegram_html(&digest.club_radar));
        }
        if !digest.football_matches.is_empty() {
            fb_blocks.push(format!(
                "<b>🗓️ Trận đấu tâm điểm:</b>\n{}",
                md_to_telegram_html(&digest.football_matches)
            ));
        }
        part1.push(format!("<blockquote>{}</blockquote>", fb_blocks.join("\n\n")));
    }

    let mut part2 = Vec::new();
    if !digest.top_highlights.is_empty() {
        part2.push("🏆 <b>ĐỌC LƯỚT 30 GIÂY — TOP 3 KHÔNG THỂ BỎ LỠ</b>".to_string());
        let mut hl_blocks = Vec::new();
        for (i, hl) in digest.top_highlights.iter().enumerate() {
            let badge_html = hl
                .badge
                .as_deref()
                .filter(|b| !b.is_empty())
                .map(|b| format!(" · <code>{}</code>", escape_html(b)))
                .unwrap_or_default();
            hl_blocks.push(format!(
                r#"{} <code>{}</code>{} <a href="{}"><b>{}</b></a>
└ {}"#,
                num_badge(i + 1),
                escape_html(&hl.category_label),
                badge_html,
                escape_html(&hl.url),
                escape_html(&hl.title),
                escape_html(&hl.takeaway)
            ));
        }
        part2.push(format!("<blockquote>{}</blockquote>", hl_blocks.join("\n\n")));
        part2.push(String::new());
    }

    part2.push("📌 <b>BỨC TRANH TOÀN CẢNH</b>".to_string());
    part2.push(format!(
        "<blockquote>{}</blockquote>",
        md_to_telegram_html(&digest.ai_overview)
    ));

    let p1_str = part1.join("\n").trim().to_string();
    let p2_str = part2.join("\n").trim().to_string();
    let combined = format!("{}\n\n{}", p1_str, p2_str);

    if combined.chars().count() <= MAX_TELEGRAM_CHARS {
        vec![combined]
    } else {
        vec![p1_str, p2_str]
    }
}

fn build_learning_html(digest: &MorningDigest) -> Option<String> {
    if digest.concept_of_the_day.is_empty() && digest.daily_vocab.is_empty() {
        return None;
    }

    let mut lines = vec![
        "━━━━━━━━━━━━━━━━━━━━".to_string(),
        "🧠 <b>GÓC NÂNG TẦM MỖI SÁNG</b>".to_string(),
        "━━━━━━━━━━━━━━━━━━━━".to_string(),
    ];

    if !digest.concept_of_the_day.is_empty() {
        lines.push("💡 <b>Mỗi sáng 1 Kiến thức đắt giá:</b>".to_string());
        lines.push(format!(
            "<blockquote>{}</blockquote>",
            md_to_telegram_html(&digest.concept_of_the_day)
        ));
        lines.push(String::new());
    }

    if !digest.daily_vocab.is_empty() {
        lines.push("🇬🇧 <b>3 Thuật ngữ Tiếng Anh chuyên ngành:</b>".to_string());
        let vocab_items: Vec<String> = digest
            .daily_vocab
            .iter()
            .map(|v| format!("• {}", md_to_telegram_html(v)))
            .collect();
        lines.push(format!("<blockquote>{}</blockquote>", vocab_items.join("\n\n")));
    }

    Some(lines.join("\n").trim().to_string())
}

fn build_closing_html(digest: &MorningDigest) -> String {
    let total_items: usize = digest.sections.iter().map(|s| s.items.len()).sum();
    let date_esc = escape_html(&digest.date_str);
    let disp_esc = escape_html(&digest.display_date);
    [
        format!(
            "<pre>╔════════════════════════════════════╗\n║  🏁 KẾT THÚC BẢN TIN {}  ║\n╚════════════════════════════════════╝</pre>",
            disp_esc
        ),
        format!("✅ <b>Đã cập nhật xong {} tin tức mới sáng {}!</b>", total_items, disp_esc),
        format!(
            r#"📚 <a href="https://github.com/solly1402/morning-pulse/blob/main/digests/{}.md">Xem bản lưu trữ đầy đủ trên GitHub</a>"#,
            date_esc
        ),
        "📌 <i>Mẹo: Chạm vào thanh <b>Tin nhắn đã ghim (Pinned Message)</b> ở góc trên màn hình để nhảy thẳng về đầu bản tin sáng nay!</i>".to_string(),
        "☕ <i>Chúc bạn một ngày làm việc hiệu quả! Hẹn gặp lại vào 05:45 sáng mai.</i>".to_string(),
        "██████████████████████████████".to_string(),
    ]
    .join("\n")
}

pub async fn send_telegram_digest(
    client: &Client,
    digest: &MorningDigest,
    bot_token: &str,
    chat_id: &str,
) -> bool {
    if bot_token.trim().is_empty() {
        info!("Bỏ qua Telegram: Chưa cấu hình TELEGRAM_BOT_TOKEN.");
        return false;
    }

    let effective_chat_id = if !chat_id.trim().is_empty() {
        chat_id.trim().to_string()
    } else {
        discover_chat_id(client, bot_token).await
    };

    if effective_chat_id.is_empty() {
        warn!("⚠️ Chưa tìm thấy TELEGRAM_CHAT_ID. Bạn hãy mở t.me/solly1402_bot và bấm 'Start' nhé!");
        return false;
    }

    let mut messages = build_header_messages(digest);
    for sec in &digest.sections {
        messages.extend(build_section_messages(sec));
    }
    if let Some(learn_msg) = build_learning_html(digest) {
        messages.push(learn_msg);
    }
    messages.push(build_closing_html(digest));

    let api_url = format!("https://api.telegram.org/bot{}/sendMessage", bot_token);
    let pin_url = format!("https://api.telegram.org/bot{}/pinChatMessage", bot_token);
    let mut success = true;
    let mut first_message_id: Option<i64> = None;

    for (idx, msg) in messages.iter().enumerate() {
        let mut sent = false;
        for attempt in 0..3 {
            match client
                .post(&api_url)
                .timeout(Duration::from_secs(30))
                .json(&json!({
                    "chat_id": effective_chat_id,
                    "text": msg,
                    "parse_mode": "HTML",
                    "disable_web_page_preview": true
                }))
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    if status.as_u16() == 429 && attempt < 2 {
                        let wait_sec = resp
                            .json::<Value>()
                            .await
                            .ok()
                            .and_then(|v| v["parameters"]["retry_after"].as_u64())
                            .unwrap_or(3);
                        tokio::time::sleep(Duration::from_secs(wait_sec + 1)).await;
                        continue;
                    }
                    if status.is_success() {
                        if idx == 0 {
                            if let Ok(val) = resp.json::<Value>().await {
                                first_message_id = val["result"]["message_id"].as_i64();
                            }
                        }
                        sent = true;
                        break;
                    } else if attempt == 2 {
                        let err_body = resp.text().await.unwrap_or_default();
                        error!(
                            "Lỗi gửi Telegram (msg {}): HTTP {} - {}",
                            idx + 1,
                            status,
                            truncate_chars(&err_body, 200)
                        );
                    }
                }
                Err(err) => {
                    if attempt == 2 {
                        error!("Lỗi kết nối Telegram (msg {}): {}", idx + 1, err);
                    } else {
                        tokio::time::sleep(Duration::from_millis(1200)).await;
                    }
                }
            }
        }
        if !sent {
            success = false;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    if let Some(mid) = first_message_id {
        match client
            .post(&pin_url)
            .timeout(Duration::from_secs(15))
            .json(&json!({
                "chat_id": effective_chat_id,
                "message_id": mid,
                "disable_notification": true
            }))
            .send()
            .await
        {
            Ok(_) => info!("📌 Đã tự động ghim (Pin) tin nhắn mở đầu bản tin hôm nay trên Telegram."),
            Err(err) => debug!("Không thể ghim tin nhắn Telegram: {}", err),
        }
    }

    if success {
        info!(
            "Đã gửi thành công bản tin + Góc nâng tầm + vạch cuối ngày qua Telegram ({} tin nhắn).",
            messages.len()
        );
    }
    success
}

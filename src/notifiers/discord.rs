use std::time::Duration;

use log::{debug, error, info, warn};
use reqwest::Client;
use serde_json::{json, Value};

use crate::models::{DigestSection, MorningDigest, NewsItem};
use crate::utils::{num_badge, truncate_chars};

const DIVIDER: &str = "⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯";
const MAX_ITEMS_PER_CARD: usize = 3;
const MAX_CARD_CHARS: usize = 3450;

fn format_summary_quote(summary: &str) -> String {
    if summary.trim().is_empty() {
        return String::new();
    }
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

fn format_item_block(idx: usize, item: &NewsItem) -> String {
    let num = num_badge(idx);
    // Tiêu đề sạch 100% không có ngoặc vuông lồng bên trong -> Discord luôn render link xanh mượt mà
    let mut lines = vec![format!("### {} [{}]({})", num, item.title, item.url)];

    // Thanh pill metadata gọn gàng: Badge độ nóng · Nguồn/Ngôn ngữ · Điểm/Star · Link thảo luận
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
        lines.push(pills.join("  ·  "));
    }

    let quote = format_summary_quote(&item.summary);
    if !quote.is_empty() {
        lines.push(quote);
    }

    lines.join("\n")
}

fn build_section_embeds(sec: &DigestSection, display_date: &str) -> Vec<Value> {
    let mut pages: Vec<Vec<(String, Option<String>)>> = Vec::new();
    let mut current_page: Vec<(String, Option<String>)> = Vec::new();
    let mut current_chars = sec.ai_commentary.chars().count() + 60;

    for (i, item) in sec.items.iter().enumerate() {
        let block = format_item_block(i + 1, item);
        let block_chars = block.chars().count();
        let sep_chars = if current_page.is_empty() { 0 } else { 26 };

        if !current_page.is_empty()
            && (current_page.len() >= MAX_ITEMS_PER_CARD
                || current_chars + sep_chars + block_chars > MAX_CARD_CHARS)
        {
            pages.push(current_page);
            current_page = vec![(block, item.image_url.clone())];
            current_chars = block_chars;
        } else {
            current_page.push((block, item.image_url.clone()));
            current_chars += sep_chars + block_chars;
        }
    }
    if !current_page.is_empty() {
        pages.push(current_page);
    }

    let total_pages = pages.len();
    let mut embeds = Vec::new();

    for (p_idx, entries) in pages.into_iter().enumerate() {
        let page_num = p_idx + 1;
        let mut desc_parts = Vec::new();
        if page_num == 1 && !sec.ai_commentary.is_empty() {
            desc_parts.push(format!("💡 ***Góc nhìn AI:** {}*", sec.ai_commentary));
            desc_parts.push(DIVIDER.to_string());
        }

        let blocks: Vec<String> = entries.iter().map(|(b, _)| b.clone()).collect();
        desc_parts.push(blocks.join(&format!("\n\n{}\n\n", DIVIDER)));
        let description = truncate_chars(&desc_parts.join("\n\n"), 4000);

        let card_image = entries
            .iter()
            .filter_map(|(_, img)| img.as_deref())
            .find(|u| u.starts_with("https://"))
            .map(str::to_string);

        let page_suffix = if total_pages > 1 {
            format!(" ({}/{})", page_num, total_pages)
        } else {
            String::new()
        };

        let mut emb = json!({
            "title": format!("{} {}{}", sec.emoji, sec.title.to_uppercase(), page_suffix),
            "description": description,
            "color": sec.color,
            "footer": {
                "text": format!("☕ Morning Pulse  •  {}{}  •  {}", sec.title, page_suffix, display_date)
            }
        });

        if let Some(img_url) = card_image {
            emb["image"] = json!({ "url": img_url });
        }
        embeds.push(emb);
    }

    embeds
}

fn build_overview_embed(digest: &MorningDigest, toc_links: &[String]) -> Value {
    let total_items: usize = digest.sections.iter().map(|s| s.items.len()).sum();
    let mut parts = Vec::new();

    // 1. Lời chào + Thanh thông số đọc nhanh + Lịch Âm
    let mut intro_lines = vec![
        digest.greeting.clone(),
        format!(
            "📊 **`{} tin mới`**  ·  🗂️ **`{} chuyên mục`**  ·  ⏱️ **`~{} phút đọc`**",
            total_items,
            digest.sections.len(),
            digest.reading_time_min
        ),
    ];
    if !digest.date_lunar_line.is_empty() {
        intro_lines.push(digest.date_lunar_line.clone());
    }
    parts.push(intro_lines.join("\n"));

    // 2. Thanh Mục Lục Nhảy Nhanh (Table of Contents)
    if !toc_links.is_empty() {
        parts.push(format!(
            "### 🧭 MỤC LỤC NHẢY NHANH\n{}",
            toc_links.join("  ·  ")
        ));
    }

    // 3. Thời tiết & Thị trường
    let mut assistant_blocks = Vec::new();
    if !digest.weather_summary.is_empty() {
        assistant_blocks.push(format!("### 🌤️ THỜI TIẾT & CHẤT LƯỢNG KHÔNG KHÍ\n{}", digest.weather_summary));
    }
    if !digest.market_ticker.is_empty() {
        assistant_blocks.push(format!("### 💰 NHỊP ĐẬP THỊ TRƯỜNG\n{}", digest.market_ticker));
    }
    if !assistant_blocks.is_empty() {
        parts.push(assistant_blocks.join("\n\n"));
    }

    // 4. Radar Đội Bóng Yêu Thích & Lịch Thi Đấu (không bị trùng tiêu đề)
    if !digest.club_radar.is_empty() || !digest.football_matches.is_empty() {
        let mut fb_lines = vec!["### ⚽ TÂM ĐIỂM SÂN CỎ & RADAR ĐỘI BÓNG".to_string()];
        if !digest.club_radar.is_empty() {
            fb_lines.push(digest.club_radar.clone());
        }
        if !digest.football_matches.is_empty() {
            fb_lines.push(format!("**🗓️ Lịch & Kết quả đáng chú ý hôm nay:**\n{}", digest.football_matches));
        }
        parts.push(fb_lines.join("\n"));
    }

    // 5. Đọc lướt 30 giây — Top 3 Tin Không Thể Bỏ Lỡ (không còn lỗi lồng 2 ngoặc vuông!)
    if !digest.top_highlights.is_empty() {
        let mut hl_lines = vec!["### 🏆 ĐỌC LƯỚT 30 GIÂY — TOP 3 KHÔNG THỂ BỎ LỠ".to_string()];
        for (idx, hl) in digest.top_highlights.iter().enumerate() {
            let badge_pill = hl
                .badge
                .as_deref()
                .filter(|b| !b.is_empty())
                .map(|b| format!(" · `{}`", b))
                .unwrap_or_default();
            hl_lines.push(format!(
                "{} `{}`{} **[{}]({})**\n> {}",
                num_badge(idx + 1),
                hl.category_label,
                badge_pill,
                hl.title,
                hl.url,
                hl.takeaway
            ));
        }
        parts.push(hl_lines.join("\n\n"));
    }

    // 6. Bức tranh toàn cảnh
    parts.push(format!("### 📌 BỨC TRANH TOÀN CẢNH\n{}", digest.ai_overview));

    let desc = truncate_chars(&parts.join(&format!("\n\n{}\n\n", DIVIDER)), 4000);

    json!({
        "title": format!("☀️ MORNING PULSE — BẢN TIN SÁNG {}", digest.display_date),
        "description": desc,
        "color": 0xF59E0B,
        "footer": {
            "text": format!("🌅 Điểm bắt đầu bản tin ngày {} ({})", digest.display_date, digest.date_str)
        }
    })
}

fn build_learning_embed(digest: &MorningDigest) -> Option<Value> {
    if digest.concept_of_the_day.is_empty() && digest.daily_vocab.is_empty() {
        return None;
    }

    let mut parts = Vec::new();
    if !digest.concept_of_the_day.is_empty() {
        parts.push(format!(
            "### 💡 MỖI SÁNG 1 KIẾN THỨC ĐẮT GIÁ\n> {}",
            digest.concept_of_the_day
        ));
    }
    if !digest.daily_vocab.is_empty() {
        let vocab_lines: Vec<String> = digest
            .daily_vocab
            .iter()
            .map(|v| format!("> • {}", v))
            .collect();
        parts.push(format!(
            "### 🇬🇧 3 THUẬT NGỮ TIẾNG ANH CHUYÊN NGÀNH\n{}",
            vocab_lines.join("\n")
        ));
    }

    let desc = truncate_chars(&parts.join(&format!("\n\n{}\n\n", DIVIDER)), 4000);
    Some(json!({
        "title": format!("🧠 GÓC NÂNG TẦM MỖI SÁNG ({})", digest.display_date),
        "description": desc,
        "color": 0xEC4899,
        "footer": {
            "text": format!("🚀 Mỗi ngày giỏi hơn 1% cùng Morning Pulse  •  {}", digest.display_date)
        }
    }))
}

fn build_closing_payload(
    digest: &MorningDigest,
    jump_url: Option<&str>,
    toc_links: &[String],
) -> Value {
    let total_items: usize = digest.sections.iter().map(|s| s.items.len()).sum();
    let banner_text = format!(
        "```\n╔══════════════════════════════════════════════════════════╗\n║   🏁 KẾT THÚC BẢN TIN NGÀY {} • HẾT TIN HÔM NAY   ║\n╚══════════════════════════════════════════════════════════╝\n```",
        digest.date_str
    );

    let mut lines = Vec::new();
    if let Some(j_url) = jump_url {
        lines.push(format!(
            "⬆️ **Điều hướng nhanh:** [**Nhấn vào đây để nhảy thẳng lên đầu bản tin hôm nay ({})**]({})",
            digest.display_date, j_url
        ));
    }
    if !toc_links.is_empty() {
        lines.push(format!("🧭 **Nhảy tới chuyên mục:** {}", toc_links.join("  ·  ")));
    }
    lines.push(format!(
        "📊 **Tổng kết:** Đã điểm qua **{} tin tức mới** thuộc **{} chuyên mục**.",
        total_items,
        digest.sections.len()
    ));
    lines.push(format!(
        "📚 **Lưu trữ trên GitHub:** [Xem bản đầy đủ ngày {}](https://github.com/solly1402/morning-pulse/blob/main/digests/{}.md)",
        digest.date_str, digest.date_str
    ));
    lines.push("☕ *Chúc bạn một ngày làm việc tràn đầy năng lượng! Hẹn gặp lại vào **05:45 sáng mai**.*".to_string());

    json!({
        "username": "Morning Pulse ☕",
        "content": banner_text,
        "embeds": [{
            "title": format!("✅ ĐÃ CẬP NHẬT XONG BẢN TIN NGÀY {}", digest.display_date),
            "description": lines.join("\n"),
            "color": 0x6366F1,
            "footer": {
                "text": format!("🔒 Vạch ngăn cách ngày {} — Các tin phía trên thuộc bản tin sáng {}", digest.display_date, digest.display_date)
            }
        }]
    })
}

async fn post_discord_with_retry(client: &Client, url: &str, payload: &Value) -> Result<Value, String> {
    for attempt in 0..3 {
        match client
            .post(url)
            .timeout(Duration::from_secs(25))
            .json(payload)
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.as_u16() == 429 && attempt < 2 {
                    let wait_ms = resp
                        .json::<Value>()
                        .await
                        .ok()
                        .and_then(|v| v["retry_after"].as_f64())
                        .map(|s| (s * 1000.0) as u64 + 300)
                        .unwrap_or(2000);
                    tokio::time::sleep(Duration::from_millis(wait_ms)).await;
                    continue;
                }
                if status.is_success() {
                    let val = resp.json::<Value>().await.unwrap_or_else(|_| json!({}));
                    return Ok(val);
                }
                let body = resp.text().await.unwrap_or_default();
                return Err(format!("HTTP {}: {}", status, truncate_chars(&body, 200)));
            }
            Err(err) => {
                if attempt == 2 {
                    return Err(err.to_string());
                }
                tokio::time::sleep(Duration::from_millis(1200)).await;
            }
        }
    }
    Err("Quá số lần thử gửi Discord".to_string())
}

pub async fn send_discord_digest(client: &Client, digest: &MorningDigest, webhook_url: &str) -> bool {
    if webhook_url.trim().is_empty() {
        info!("Bỏ qua Discord: Chưa cấu hình DISCORD_WEBHOOK_URL.");
        return false;
    }

    let mut guild_id: Option<String> = None;
    let mut channel_id: Option<String> = None;
    if let Ok(resp) = client
        .get(webhook_url)
        .timeout(Duration::from_secs(10))
        .send()
        .await
    {
        if let Ok(info_val) = resp.json::<Value>().await {
            guild_id = info_val["guild_id"].as_str().map(str::to_string);
            channel_id = info_val["channel_id"].as_str().map(str::to_string);
        }
    }

    let wait_url = format!("{}?wait=true", webhook_url);
    let mut success = true;
    let mut first_msg_id: Option<String> = None;
    let mut jump_url: Option<String> = None;
    let mut section_jump_links: Vec<String> = Vec::new();

    // 1. Gửi thẻ Mở đầu (Hero Card)
    let hero_payload = json!({
        "username": "Morning Pulse ☕",
        "content": format!("🌅 **`══════════ ☀️ BẮT ĐẦU BẢN TIN SÁNG {} ☀️ ══════════`**", digest.display_date),
        "embeds": [build_overview_embed(digest, &[])]
    });

    match post_discord_with_retry(client, &wait_url, &hero_payload).await {
        Ok(msg_data) => {
            first_msg_id = msg_data["id"].as_str().map(str::to_string);
            if channel_id.is_none() {
                channel_id = msg_data["channel_id"].as_str().map(str::to_string);
            }
            if let (Some(gid), Some(cid), Some(mid)) = (&guild_id, &channel_id, &first_msg_id) {
                jump_url = Some(format!("https://discord.com/channels/{}/{}/{}", gid, cid, mid));
            }
            tokio::time::sleep(Duration::from_millis(650)).await;
        }
        Err(err) => {
            error!("Lỗi khi gửi thẻ mở đầu Discord: {}", err);
            success = false;
        }
    }

    // 2. Gửi lần lượt từng chuyên mục (gửi từng thẻ hoặc cặp 2 thẻ <= 4800 ký tự)
    for sec in &digest.sections {
        let embeds = build_section_embeds(sec, &digest.display_date);
        for (idx, emb) in embeds.into_iter().enumerate() {
            let payload = json!({
                "username": "Morning Pulse ☕",
                "embeds": [emb]
            });
            match post_discord_with_retry(client, &wait_url, &payload).await {
                Ok(msg_data) => {
                    if idx == 0 {
                        if let (Some(gid), Some(cid), Some(mid)) =
                            (&guild_id, &channel_id, msg_data["id"].as_str())
                        {
                            let sec_url = format!("https://discord.com/channels/{}/{}/{}", gid, cid, mid);
                            section_jump_links.push(format!("[{} {}]({})", sec.emoji, sec.title, sec_url));
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(600)).await;
                }
                Err(err) => {
                    error!("Lỗi khi gửi chuyên mục {} lên Discord: {}", sec.title, err);
                    success = false;
                }
            }
        }
    }

    // 3. Gửi thẻ Góc Nâng Tầm Mỗi Sáng
    if let Some(learning_emb) = build_learning_embed(digest) {
        let payload = json!({
            "username": "Morning Pulse ☕",
            "embeds": [learning_emb]
        });
        match post_discord_with_retry(client, &wait_url, &payload).await {
            Ok(msg_data) => {
                if let (Some(gid), Some(cid), Some(mid)) =
                    (&guild_id, &channel_id, msg_data["id"].as_str())
                {
                    let learn_url = format!("https://discord.com/channels/{}/{}/{}", gid, cid, mid);
                    section_jump_links.push(format!("[🧠 Góc Học Tập]({})", learn_url));
                }
                tokio::time::sleep(Duration::from_millis(600)).await;
            }
            Err(err) => warn!("Không thể gửi thẻ Góc Nâng Tầm lên Discord: {}", err),
        }
    }

    // 4. PATCH lại thẻ Mở đầu để đính kèm thanh Mục Lục Nhảy Nhanh
    if let Some(mid) = &first_msg_id {
        if !section_jump_links.is_empty() {
            let patch_url = format!("{}/messages/{}", webhook_url, mid);
            let updated_overview = build_overview_embed(digest, &section_jump_links);
            if let Err(err) = client
                .patch(&patch_url)
                .timeout(Duration::from_secs(15))
                .json(&json!({ "embeds": [updated_overview] }))
                .send()
                .await
            {
                debug!("Không thể cập nhật Mục lục vào thẻ mở đầu Discord: {}", err);
            }
        }
    }

    // 5. Gửi vạch phân chia kết thúc bản tin trong ngày
    let closing_payload = build_closing_payload(digest, jump_url.as_deref(), &section_jump_links);
    if let Err(err) = post_discord_with_retry(client, &wait_url, &closing_payload).await {
        error!("Lỗi khi gửi vạch phân chia cuối ngày trên Discord: {}", err);
        success = false;
    }

    if success {
        info!("Đã gửi thành công bản tin tạp chí + Ảnh bìa + Góc học tập + Mục lục qua Discord.");
    }
    success
}

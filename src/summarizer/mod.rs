use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::{DateTime, FixedOffset};
use log::{info, warn};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::config::AppConfig;
use crate::models::{DigestSection, MorningDigest, NewsItem, TopHighlight};
use crate::utils::{collapse_whitespace, split_badge_and_sanitize_title, truncate_chars};

pub const SECTION_DEFINITIONS: &[(&str, &str, &str, u32)] = &[
    ("github", "GitHub Trending", "🚀", 0x2DBA4E),
    ("hackernews", "Hacker News", "🟧", 0xFF6600),
    ("reddit", "Cộng đồng Dev & Reddit", "👽", 0xFF4500),
    ("tech_news", "Báo Công Nghệ", "📰", 0x0088CC),
    ("football", "Bóng Đá Thế Giới", "⚽", 0x1DB954),
];

const SECTION_SYSTEM_INSTRUCTION: &str = r#"Bạn là "Morning Pulse", một Tổng biên tập điểm tin buổi sáng kỳ cựu, sắc sảo và am hiểu sâu sắc về Công nghệ (Lập trình, AI, Open Source) cũng như Bóng đá thế giới.

Nhiệm vụ của bạn là đọc danh sách các bài viết của một chuyên mục (kèm nội dung trích xuất từ bài gốc và bình luận cộng đồng nếu có), sau đó dịch toàn bộ sang tiếng Việt và biên tập thành bản tóm tắt chuyên sâu, súc tích, dễ đọc lướt.

YÊU CẦU BẮT BUỘC:
1. `badge`: Chọn 1 nhãn độ nóng ngắn gọn phù hợp nhất (KHÔNG có dấu ngoặc vuông):
   Ví dụ: "🔥 CHẤN ĐỘNG", "🛠️ ĐÁNG THỬ", "⚡ ĐỘT PHÁ", "⚠️ CẢNH BÁO", "💰 THƯƠNG VỤ", "💬 TRANH CÃI", "⚽ TÂM ĐIỂM", "🚨 BIẾN CĂNG".
2. `title_vi`: Dịch tiêu đề sang tiếng Việt tự nhiên, hấp dẫn, chuẩn văn phong báo chí hiện đại (KHÔNG lặp lại nhãn độ nóng và KHÔNG dùng dấu ngoặc vuông `[` `]`).
   - Riêng mục `github` (GitHub Trending), giữ tên repo ở đầu rồi nối bằng dấu gạch ngang: ví dụ `"owner / repo — Công cụ tự động hóa..."`.
3. Tóm tắt chuyên sâu tách thành 3 trường rõ ràng (tổng cộng khoảng 75 - 115 từ mỗi bài):
   - `core`: 1-2 câu nêu rõ chuyện gì đang xảy ra hoặc dự án/công cụ này giải quyết bài toán gì.
   - `detail`: 1-2 câu cung cấp số liệu cụ thể, tính năng kỹ thuật, diễn biến trận đấu hoặc chi tiết đắt giá nhất trong bài.
   - `community`: 1-2 câu tóm tắt phản ứng khen/chê, tranh luận trái chiều của cộng đồng quốc tế hoặc ý nghĩa thực tế của sự kiện.

Trả về JSON hợp lệ theo đúng cấu trúc sau:
{
  "commentary": "1-2 câu nhận xét tổng quan, sắc sảo bằng tiếng Việt về xu hướng nổi bật nhất của chuyên mục này hôm nay.",
  "items": [
    {
      "badge": "🔥 CHẤN ĐỘNG",
      "title_vi": "Tiêu đề đã dịch sang tiếng Việt",
      "core": "...",
      "detail": "...",
      "community": "..."
    }
  ]
}"#;

const LEARNING_SYSTEM_INSTRUCTION: &str = r#"Bạn là người cố vấn công nghệ và ngôn ngữ buổi sáng của "Morning Pulse".
Dựa trên danh sách các tiêu đề tin tức Công nghệ & Bóng đá sáng nay, hãy tạo góc "Mỗi Sáng 1 Kiến Thức Đắt Giá & 3 Từ Vựng Chuyên Ngành" giúp người đọc vừa cập nhật tin tức vừa giỏi lên mỗi ngày trong 15 giây.

Trả về JSON hợp lệ theo đúng cấu trúc sau:
{
  "concept_of_the_day": "Chọn 1 khái niệm Kỹ thuật / System Design / Kiến trúc AI xuất hiện hoặc liên quan mật thiết tới tin tức sáng nay. Trình bày ngắn gọn 3-4 câu mở đầu bằng **Tên khái niệm:** theo sau là lời giải thích nguyên lý cực kỳ dễ hiểu bằng ví dụ thực tế và lý do lập trình viên nên nắm vững (không dùng ký hiệu mũi tên ->).",
  "daily_vocab": [
    "🇬🇧 **Thuật ngữ 1 (Tech/Engineering)** *(loại từ)*: Nghĩa tiếng Việt ngắn gọn — *Ví dụ câu ngắn gắn với ngữ cảnh công nghệ.*",
    "🇬🇧 **Thuật ngữ 2 (AI/Software)** *(loại từ)*: Nghĩa tiếng Việt ngắn gọn — *Ví dụ câu ngắn gắn với ngữ cảnh lập trình.*",
    "🇬🇧 **Thuật ngữ 3 (Football/Sports Idiom)** *(loại từ)*: Nghĩa tiếng Việt ngắn gọn — *Ví dụ câu ngắn gắn với ngữ cảnh bóng đá quốc tế.*"
  ]
}"#;

#[derive(Debug, Serialize)]
struct PromptItem<'a> {
    index: usize,
    title: &'a str,
    source: &'a str,
    raw_content_and_comments: String,
    score: &'a str,
}

#[derive(Debug, Deserialize)]
struct AiSectionResponse {
    #[serde(default)]
    commentary: String,
    #[serde(default)]
    items: Vec<AiItemEntry>,
}

#[derive(Debug, Deserialize)]
struct AiItemEntry {
    #[serde(default)]
    badge: Option<String>,
    #[serde(default)]
    title_vi: String,
    #[serde(default)]
    core: String,
    #[serde(default)]
    detail: String,
    #[serde(default)]
    community: String,
    #[serde(default)]
    summary_vi: String,
}

#[derive(Debug, Deserialize)]
struct AiLearningResponse {
    #[serde(default)]
    concept_of_the_day: String,
    #[serde(default)]
    daily_vocab: Vec<String>,
}

fn strip_markdown_json_fence(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        return rest.trim_end_matches("```").trim();
    }
    if let Some(rest) = trimmed.strip_prefix("```") {
        return rest.trim_end_matches("```").trim();
    }
    trimmed
}

async fn call_gemini_json(
    client: &Client,
    api_key: &str,
    models: &[String],
    temperature: f32,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String> {
    let mut last_err = anyhow!("Không có model Gemini nào được cấu hình");

    for model in models {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model, api_key
        );
        let body = json!({
            "system_instruction": { "parts": [{ "text": system_prompt }] },
            "contents": [{ "role": "user", "parts": [{ "text": user_prompt }] }],
            "generationConfig": {
                "temperature": temperature,
                "responseMimeType": "application/json"
            }
        });

        for attempt in 0..2 {
            match client
                .post(&url)
                .timeout(Duration::from_secs(65))
                .json(&body)
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    if (status.as_u16() == 503 || status.as_u16() == 429) && attempt == 0 {
                        tokio::time::sleep(Duration::from_millis(2200)).await;
                        continue;
                    }
                    if !status.is_success() {
                        last_err = anyhow!("Model {} trả về HTTP {}", model, status);
                        break;
                    }
                    match resp.json::<Value>().await {
                        Ok(val) => {
                            let mut extracted = String::new();
                            if let Some(parts) = val["candidates"][0]["content"]["parts"].as_array() {
                                for p in parts {
                                    if p.get("thought").and_then(|t| t.as_bool()).unwrap_or(false) {
                                        continue;
                                    }
                                    if let Some(t) = p["text"].as_str() {
                                        if !t.trim().is_empty() {
                                            extracted = t.trim().to_string();
                                        }
                                    }
                                }
                            }
                            if !extracted.is_empty() {
                                return Ok(strip_markdown_json_fence(&extracted).to_string());
                            }
                            last_err = anyhow!("Model {} trả về nội dung rỗng", model);
                        }
                        Err(err) => {
                            last_err = anyhow!("Lỗi đọc JSON từ model {}: {}", model, err);
                        }
                    }
                }
                Err(err) => {
                    last_err = anyhow!("Lỗi kết nối model {}: {}", model, err);
                    if attempt == 0 {
                        tokio::time::sleep(Duration::from_millis(1500)).await;
                    }
                }
            }
        }
        warn!("Model {} bận ({}), chuyển sang model dự phòng...", model, last_err);
    }

    Err(last_err)
}

async fn call_openai_json(
    client: &Client,
    api_key: &str,
    base_url: &str,
    model: &str,
    temperature: f32,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String> {
    let url = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let body = json!({
        "model": model,
        "temperature": temperature,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });

    let resp = client
        .post(&url)
        .timeout(Duration::from_secs(65))
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await?;

    if !resp.status().is_success() {
        return Err(anyhow!("OpenAI API trả về HTTP {}", resp.status()));
    }
    let val: Value = resp.json().await?;
    let content = val["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| anyhow!("OpenAI phản hồi rỗng"))?;
    Ok(strip_markdown_json_fence(content).to_string())
}

async fn call_llm_json(
    client: &Client,
    cfg: &AppConfig,
    models: &[String],
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String> {
    let provider = cfg.ai.provider.to_lowercase();
    if provider == "gemini" && !cfg.secrets.gemini_api_key.is_empty() {
        call_gemini_json(
            client,
            &cfg.secrets.gemini_api_key,
            models,
            cfg.ai.temperature,
            system_prompt,
            user_prompt,
        )
        .await
    } else if !cfg.secrets.openai_api_key.is_empty() {
        call_openai_json(
            client,
            &cfg.secrets.openai_api_key,
            &cfg.secrets.openai_base_url,
            &cfg.secrets.openai_model,
            cfg.ai.temperature,
            system_prompt,
            user_prompt,
        )
        .await
    } else {
        Err(anyhow!("Chưa cấu hình GEMINI_API_KEY hoặc OPENAI_API_KEY"))
    }
}

fn build_structured_summary(entry: &AiItemEntry) -> String {
    let core = collapse_whitespace(&entry.core);
    let detail = collapse_whitespace(&entry.detail);
    let comm = collapse_whitespace(&entry.community);

    let mut lines = Vec::new();
    if !core.is_empty() {
        lines.push(format!("📌 Cốt lõi: {}", core));
    }
    if !detail.is_empty() {
        lines.push(format!("🔍 Chi tiết: {}", detail));
    }
    if !comm.is_empty() {
        lines.push(format!("🗣️ Góc nhìn: {}", comm));
    }

    if !lines.is_empty() {
        lines.join("\n")
    } else {
        entry.summary_vi.trim().to_string()
    }
}

pub fn extract_first_takeaway(summary: &str) -> String {
    let first_line = summary
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    let stripped = first_line
        .trim_start_matches('•')
        .trim()
        .trim_start_matches("📌 Cốt lõi:")
        .trim_start_matches("📌 **Cốt lõi:**")
        .trim();
    truncate_chars(stripped, 190)
}

pub async fn build_morning_digest(
    client: &Client,
    raw_items: Vec<NewsItem>,
    cfg: &AppConfig,
    now_vn: &DateTime<FixedOffset>,
) -> MorningDigest {
    let date_str = now_vn.format("%Y-%m-%d").to_string();
    let display_date = now_vn.format("%d/%m/%Y").to_string();

    let mut sections = Vec::new();
    for &(key, title, emoji, color) in SECTION_DEFINITIONS {
        let mut cat_items: Vec<NewsItem> = raw_items
            .iter()
            .filter(|it| it.category == key)
            .cloned()
            .collect();
        if !cat_items.is_empty() {
            // Đảm bảo tiêu đề gốc không chứa ngoặc vuông làm vỡ link Markdown ngay cả khi chạy không AI
            for it in &mut cat_items {
                let (b, clean_t) = split_badge_and_sanitize_title(&it.title, it.badge.as_deref());
                it.badge = b;
                it.title = clean_t;
            }
            sections.push(DigestSection {
                key: key.to_string(),
                title: title.to_string(),
                emoji: emoji.to_string(),
                color,
                items: cat_items,
                ai_commentary: String::new(),
            });
        }
    }

    let total_items: usize = sections.iter().map(|s| s.items.len()).sum();
    let greeting = format!(
        "Chào buổi sáng! Bản tin công nghệ & bóng đá chuyên sâu ngày **{}** đã sẵn sàng cho bạn ☕",
        display_date
    );
    let default_overview = format!(
        "Tổng hợp **{} tin tức & xu hướng mới nhất** sáng nay từ GitHub Trending, Hacker News, Cộng đồng Dev, Báo Công Nghệ và Bóng Đá Thế Giới.",
        total_items
    );

    let mut models = vec![cfg.ai.gemini_model.clone()];
    for fb in &cfg.ai.gemini_fallback_models {
        if !models.contains(fb) {
            models.push(fb.clone());
        }
    }

    let has_ai_key = !cfg.secrets.gemini_api_key.is_empty() || !cfg.secrets.openai_api_key.is_empty();
    let mut overview_lines = Vec::new();
    let mut concept_of_the_day = String::new();
    let mut daily_vocab = Vec::new();

    if cfg.ai.enabled && has_ai_key && !sections.is_empty() {
        for sec in &mut sections {
            info!(
                "🧠 Đang dịch, gắn nhãn & tóm tắt chuyên sâu mục [{} {}]...",
                sec.emoji, sec.title
            );
            let payload: Vec<PromptItem> = sec
                .items
                .iter()
                .enumerate()
                .map(|(idx, it)| PromptItem {
                    index: idx,
                    title: &it.title,
                    source: &it.source,
                    raw_content_and_comments: truncate_chars(&it.summary, 1050),
                    score: it.score.as_deref().unwrap_or(""),
                })
                .collect();

            let user_prompt = format!(
                "Chuyên mục: {} (key: {})\nHãy biên tập JSON cho {} bài viết theo đúng thứ tự index:\n{}",
                sec.title,
                sec.key,
                sec.items.len(),
                serde_json::to_string_pretty(&payload).unwrap_or_default()
            );

            match call_llm_json(client, cfg, &models, SECTION_SYSTEM_INSTRUCTION, &user_prompt).await {
                Ok(json_text) => match serde_json::from_str::<AiSectionResponse>(&json_text) {
                    Ok(parsed) => {
                        sec.ai_commentary = collapse_whitespace(&parsed.commentary);
                        for (idx, item) in sec.items.iter_mut().enumerate() {
                            if let Some(entry) = parsed.items.get(idx) {
                                let (badge, clean_title) = split_badge_and_sanitize_title(
                                    if entry.title_vi.trim().is_empty() {
                                        &item.title
                                    } else {
                                        &entry.title_vi
                                    },
                                    entry.badge.as_deref(),
                                );
                                item.badge = badge;
                                if !clean_title.is_empty() {
                                    item.title = clean_title;
                                }
                                let built_sum = build_structured_summary(entry);
                                if !built_sum.is_empty() {
                                    item.summary = built_sum;
                                }
                            }
                        }
                        if !sec.ai_commentary.is_empty() {
                            overview_lines.push(format!(
                                "• **{} {}:** {}",
                                sec.emoji, sec.title, sec.ai_commentary
                            ));
                        }
                    }
                    Err(err) => warn!("Lỗi parse JSON AI cho mục {}: {}", sec.title, err),
                },
                Err(err) => warn!("Không thể tóm tắt mục {} bằng AI: {}", sec.title, err),
            }

            tokio::time::sleep(Duration::from_millis(900)).await;
        }

        // Góc nâng tầm mỗi sáng (1 Kiến thức + 3 Từ vựng)
        info!("💡 Đang tạo góc 'Mỗi Sáng 1 Kiến Thức Đắt Giá & 3 Từ Vựng Chuyên Ngành'...");
        let headlines: Vec<String> = sections
            .iter()
            .flat_map(|s| {
                s.items.iter().take(2).map(move |it| {
                    format!(
                        "[{}] {}: {}",
                        s.title,
                        it.title,
                        truncate_chars(&it.summary, 180)
                    )
                })
            })
            .collect();

        let learning_prompt = format!(
            "Dưới đây là các chủ đề tin tức nổi bật sáng nay:\n{}\n\nHãy tạo `concept_of_the_day` và `daily_vocab` theo đúng cấu trúc JSON.",
            headlines.join("\n")
        );

        match call_llm_json(
            client,
            cfg,
            &models,
            LEARNING_SYSTEM_INSTRUCTION,
            &learning_prompt,
        )
        .await
        {
            Ok(json_text) => match serde_json::from_str::<AiLearningResponse>(&json_text) {
                Ok(parsed) => {
                    concept_of_the_day = collapse_whitespace(&parsed.concept_of_the_day);
                    daily_vocab = parsed
                        .daily_vocab
                        .into_iter()
                        .map(|v| collapse_whitespace(&v))
                        .filter(|v| !v.is_empty())
                        .collect();
                }
                Err(err) => warn!("Lỗi parse JSON Góc học tập: {}", err),
            },
            Err(err) => warn!("Không thể tạo Góc học tập: {}", err),
        }
    } else if !has_ai_key {
        info!("Chưa cấu hình GEMINI_API_KEY hoặc OPENAI_API_KEY -> Hiển thị bản tin gốc đã làm sạch.");
    }

    let ai_overview = if overview_lines.is_empty() {
        default_overview
    } else {
        overview_lines.join("\n\n")
    };

    // Trích xuất Top 3 Tin Không Thể Bỏ Lỡ (1 Open Source, 1 Công nghệ, 1 Bóng đá) với cấu trúc sạch, không lồng ngoặc vuông
    let priority_order = [
        ("github", "🚀 Mã nguồn mở"),
        ("tech_news", "📰 Công nghệ"),
        ("football", "⚽ Bóng đá"),
        ("hackernews", "🟧 Hacker News"),
        ("reddit", "👽 Cộng đồng Dev"),
    ];
    let mut top_highlights = Vec::new();
    for (key, label) in priority_order {
        if let Some(sec) = sections.iter().find(|s| s.key == key) {
            if let Some(first_item) = sec.items.first() {
                top_highlights.push(TopHighlight {
                    category_label: label.to_string(),
                    badge: first_item.badge.clone(),
                    title: first_item.title.clone(),
                    url: first_item.url.clone(),
                    takeaway: extract_first_takeaway(&first_item.summary),
                });
                if top_highlights.len() >= 3 {
                    break;
                }
            }
        }
    }

    // Ước tính thời gian đọc lướt tiếng Việt (trung bình ~380 âm tiết / phút)
    let total_words: usize = sections
        .iter()
        .flat_map(|s| s.items.iter())
        .map(|it| it.title.split_whitespace().count() + it.summary.split_whitespace().count())
        .sum::<usize>()
        + ai_overview.split_whitespace().count();
    let reading_time_min = ((total_words as f64 / 380.0).ceil() as usize).max(2);

    MorningDigest {
        date_str,
        display_date,
        greeting,
        reading_time_min,
        ai_overview,
        sections,
        top_highlights,
        date_lunar_line: String::new(),
        weather_summary: String::new(),
        market_ticker: String::new(),
        club_radar: String::new(),
        football_matches: String::new(),
        concept_of_the_day,
        daily_vocab,
    }
}

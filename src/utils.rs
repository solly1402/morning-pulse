use scraper::Html;
use url::Url;

/// Cắt chuỗi an toàn theo số lượng ký tự Unicode (UTF-8 char boundary safe), không bao giờ panic với tiếng Việt/emoji.
pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    let char_count = s.chars().count();
    if char_count <= max_chars {
        return s.to_string();
    }
    if max_chars <= 3 {
        return s.chars().take(max_chars).collect();
    }
    let truncated: String = s.chars().take(max_chars - 3).collect();
    format!("{}...", truncated.trim_end())
}

/// Xóa thẻ HTML và chuẩn hóa khoảng trắng thừa.
pub fn strip_html_tags(raw_html: &str, max_chars: usize) -> String {
    if raw_html.trim().is_empty() {
        return String::new();
    }
    let doc = Html::parse_fragment(raw_html);
    let raw_text: String = doc.root_element().text().collect::<Vec<_>>().join(" ");
    let collapsed = collapse_whitespace(&raw_text);
    if max_chars > 0 {
        truncate_chars(&collapsed, max_chars)
    } else {
        collapsed
    }
}

/// Gom mọi khoảng trắng liên tiếp (space, tab, newline) thành 1 dấu cách duy nhất.
pub fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Làm sạch các tham số tracking (utm_*, at_medium, at_campaign, fbclid...) khỏi URL để link gọn đẹp & chống trùng chính xác.
pub fn clean_tracking_url(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    let Ok(mut parsed) = Url::parse(trimmed) else {
        return trimmed.to_string();
    };

    let pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| {
            let kl = k.to_lowercase();
            !kl.starts_with("utm_")
                && !matches!(
                    kl.as_str(),
                    "at_medium"
                        | "at_campaign"
                        | "fbclid"
                        | "gclid"
                        | "mc_cid"
                        | "mc_eid"
                        | "ref"
                        | "ref_src"
                )
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    if pairs.is_empty() {
        parsed.set_query(None);
    } else {
        let mut serializer = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in pairs {
            serializer.append_pair(&k, &v);
        }
        let q = serializer.finish();
        parsed.set_query(Some(&q));
    }

    parsed.to_string()
}

/// Chuẩn hóa URL để làm key so sánh chống trùng lặp (bỏ dấu `/` cuối và bỏ fragment `#...`).
pub fn canonical_url_key(raw_url: &str) -> String {
    let cleaned = clean_tracking_url(raw_url);
    if let Ok(mut parsed) = Url::parse(&cleaned) {
        parsed.set_fragment(None);
        return parsed.to_string().trim_end_matches('/').to_string();
    }
    cleaned.trim_end_matches('/').to_string()
}

/// Tách nhãn cảm xúc ở đầu tiêu đề (ví dụ `"[🔥 CHẤN ĐỘNG] Tiêu đề..."`) thành `(Option<badge>, clean_title)`
/// đồng thời thay thế ngoặc vuông `[` `]` còn sót bên trong tiêu đề thành `(` `)` để KHÔNG BAO GIỜ làm hỏng cú pháp `[Title](url)` trên Discord & Markdown!
pub fn split_badge_and_sanitize_title(raw_title: &str, existing_badge: Option<&str>) -> (Option<String>, String) {
    let mut text = collapse_whitespace(raw_title);
    let mut extracted_badge = existing_badge
        .map(|b| b.trim().trim_matches(|c| c == '[' || c == ']').trim().to_string())
        .filter(|b| !b.is_empty());

    // Nếu tiêu đề bắt đầu bằng [NHÃN ...], bóc nhãn ra riêng
    while text.starts_with('[') {
        if let Some(end_idx) = text.find(']') {
            let inside = text[1..end_idx].trim();
            // Chỉ coi là badge nếu ngắn (<= 28 ký tự)
            if !inside.is_empty() && inside.chars().count() <= 28 {
                if extracted_badge.is_none() {
                    extracted_badge = Some(inside.to_string());
                }
                text = text[end_idx + 1..].trim().to_string();
                continue;
            }
        }
        break;
    }

    // Thay mọi ngoặc vuông còn lại trong tiêu đề bằng ngoặc tròn để không bao giờ vỡ link Markdown [Title](url)
    let safe_title = text.replace('[', "(").replace(']', ")");
    (extracted_badge, safe_title)
}

/// Escape ký tự HTML cho Telegram HTML parse_mode.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Định dạng số nguyên có dấu phẩy ngăn cách hàng nghìn (ví dụ: `26045` -> `"26,045"`).
pub fn format_thousands(n: i64) -> String {
    let neg = n < 0;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if neg {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

pub fn num_badge(idx: usize) -> String {
    const EMOJIS: [&str; 10] = ["1️⃣", "2️⃣", "3️⃣", "4️⃣", "5️⃣", "6️⃣", "7️⃣", "8️⃣", "9️⃣", "🔟"];
    if (1..=10).contains(&idx) {
        EMOJIS[idx - 1].to_string()
    } else {
        format!("#{}", idx)
    }
}

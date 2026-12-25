use std::time::Duration;

use futures::stream::{self, StreamExt};
use log::info;
use reqwest::Client;
use scraper::{Html, Selector};
use serde::Deserialize;
use url::Url;

use crate::models::NewsItem;
use crate::utils::{collapse_whitespace, strip_html_tags, truncate_chars};

async fn extract_snippet_and_image(client: &Client, url_str: &str, max_chars: usize) -> (String, Option<String>) {
    if !url_str.starts_with("http") {
        return (String::new(), None);
    }
    let lower = url_str.to_lowercase();
    if [".pdf", ".mp4", "youtube.com", "youtu.be"]
        .iter()
        .any(|ext| lower.contains(ext))
    {
        return (String::new(), None);
    }
    if [".jpg", ".jpeg", ".png", ".webp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        return (String::new(), Some(url_str.to_string()));
    }

    let Ok(resp) = client
        .get(url_str)
        .timeout(Duration::from_secs(7))
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-US,en;q=0.9,vi;q=0.8")
        .send()
        .await
    else {
        return (String::new(), None);
    };

    if !resp.status().is_success() {
        return (String::new(), None);
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();
    if !content_type.contains("html") && !content_type.contains("xml") {
        return (String::new(), None);
    }

    let Ok(full_html) = resp.text().await else {
        return (String::new(), None);
    };
    let html_slice = truncate_chars(&full_html, 150_000);
    let doc = Html::parse_document(&html_slice);

    // 1. Trích xuất og:image hoặc twitter:image
    let mut found_image = None;
    let img_selectors = [
        r#"meta[property="og:image"]"#,
        r#"meta[name="twitter:image"]"#,
        r#"meta[property="twitter:image"]"#,
    ];
    for sel_str in img_selectors {
        if let Ok(sel) = Selector::parse(sel_str) {
            if let Some(meta) = doc.select(&sel).next() {
                if let Some(raw_img) = meta.value().attr("content") {
                    let trimmed = raw_img.trim();
                    let resolved = if trimmed.starts_with("//") {
                        Some(format!("https:{}", trimmed))
                    } else if trimmed.starts_with('/') {
                        Url::parse(url_str)
                            .ok()
                            .and_then(|base| base.join(trimmed).ok())
                            .map(|u| u.to_string())
                    } else if trimmed.starts_with("https://") {
                        Some(trimmed.to_string())
                    } else {
                        None
                    };
                    if resolved.is_some() {
                        found_image = resolved;
                        break;
                    }
                }
            }
        }
    }

    let mut parts = Vec::new();

    // 2. Lấy og:description / meta description
    for sel_str in [r#"meta[property="og:description"]"#, r#"meta[name="description"]"#] {
        if let Ok(sel) = Selector::parse(sel_str) {
            if let Some(meta) = doc.select(&sel).next() {
                if let Some(content) = meta.value().attr("content") {
                    let clean_desc = collapse_whitespace(content);
                    if clean_desc.chars().count() > 30 {
                        parts.push(clean_desc);
                        break;
                    }
                }
            }
        }
    }

    // 3. Lấy đoạn văn nội dung chính
    let content_selectors = if url_str.contains("github.com/") {
        vec!["article.markdown-body p", "article.markdown-body li"]
    } else {
        vec!["article p", "main p", "p"]
    };

    let mut p_collected = 0usize;
    for sel_str in content_selectors {
        if let Ok(sel) = Selector::parse(sel_str) {
            for el in doc.select(&sel).take(16) {
                let text = collapse_whitespace(&el.text().collect::<Vec<_>>().join(" "));
                if text.chars().count() > 48 {
                    if !parts.iter().any(|existing| existing.contains(&text)) {
                        parts.push(text);
                        p_collected += 1;
                    }
                }
                if p_collected >= 6 {
                    break;
                }
            }
        }
        if p_collected >= 4 {
            break;
        }
    }

    let combined = collapse_whitespace(&parts.join(" "));
    (truncate_chars(&combined, max_chars), found_image)
}

#[derive(Debug, Deserialize)]
struct HnItemResponse {
    #[serde(default)]
    children: Vec<HnCommentChild>,
}

#[derive(Debug, Deserialize)]
struct HnCommentChild {
    text: Option<String>,
}

async fn fetch_hn_top_comments(client: &Client, comments_url: &str) -> String {
    let Some((_, id_part)) = comments_url.split_once("id=") else {
        return String::new();
    };
    let item_id = id_part.trim();
    if item_id.is_empty() {
        return String::new();
    }

    let api_url = format!("https://hn.algolia.com/api/v1/items/{}", item_id);
    let Ok(resp) = client
        .get(&api_url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
    else {
        return String::new();
    };
    if !resp.status().is_success() {
        return String::new();
    }
    let Ok(data) = resp.json::<HnItemResponse>().await else {
        return String::new();
    };

    let mut comments = Vec::new();
    for child in data.children.into_iter().take(6) {
        if let Some(raw_html) = child.text {
            let clean = strip_html_tags(&raw_html, 220);
            if clean.chars().count() > 40 {
                comments.push(clean);
            }
        }
        if comments.len() >= 3 {
            break;
        }
    }
    comments.join(" // ")
}

async fn fetch_reddit_top_comments(client: &Client, comments_url: &str) -> String {
    if !comments_url.contains("reddit.com") {
        return String::new();
    }
    let rss_url = format!("{}/.rss?limit=6", comments_url.trim_end_matches('/'));
    let Ok(resp) = client
        .get(&rss_url)
        .timeout(Duration::from_secs(6))
        .header(
            "User-Agent",
            "linux:morning-pulse-reader:v2.0.0 (by /u/dev_reader)",
        )
        .send()
        .await
    else {
        return String::new();
    };
    if !resp.status().is_success() {
        return String::new();
    }
    let Ok(bytes) = resp.bytes().await else {
        return String::new();
    };
    let Ok(feed) = feed_rs::parser::parse(&bytes[..]) else {
        return String::new();
    };

    let mut comments = Vec::new();
    for entry in feed.entries.into_iter().skip(1).take(5) {
        let raw = entry
            .content
            .and_then(|c| c.body)
            .or_else(|| entry.summary.map(|s| s.content))
            .unwrap_or_default();
        let clean = strip_html_tags(&raw, 220);
        if clean.chars().count() > 35 {
            comments.push(clean);
        }
        if comments.len() >= 3 {
            break;
        }
    }
    comments.join(" // ")
}

pub async fn enrich_items_with_article_content(client: &Client, items: &mut [NewsItem]) {
    info!(
        "📖 Đang đọc sâu bài viết, lấy ảnh bìa & bình luận cộng đồng song song ({} tin)...",
        items.len()
    );

    let enriched: Vec<NewsItem> = stream::iter(items.iter().cloned())
        .map(|mut item| {
            let c = client.clone();
            async move {
                let (snippet, img_opt) = extract_snippet_and_image(&c, &item.url, 1000).await;
                if let Some(img) = img_opt {
                    item.image_url = Some(img);
                }
                if !snippet.is_empty() {
                    if !item.summary.is_empty() && !snippet.contains(&item.summary) {
                        item.summary = format!("{} | Nội dung bài viết: {}", item.summary, snippet);
                    } else {
                        item.summary = snippet;
                    }
                }

                let comm_text = if item.category == "hackernews" {
                    if let Some(cu) = &item.comments_url {
                        fetch_hn_top_comments(&c, cu).await
                    } else {
                        String::new()
                    }
                } else if let Some(cu) = &item.comments_url {
                    if cu.contains("reddit.com") {
                        fetch_reddit_top_comments(&c, cu).await
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };

                if !comm_text.is_empty() {
                    item.summary = format!("{} | Bình luận nổi bật của cộng đồng: {}", item.summary, comm_text);
                }

                item
            }
        })
        .buffer_unordered(10)
        .collect()
        .await;

    for (slot, updated) in items.iter_mut().zip(enriched.into_iter()) {
        *slot = updated;
    }
}

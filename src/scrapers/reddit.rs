use std::collections::HashMap;
use std::time::Duration;

use log::{info, warn};
use regex::Regex;
use reqwest::Client;
use scraper::{Html, Selector};
use serde::Deserialize;
use uuid::Uuid;

use crate::config::RedditConfig;
use crate::models::NewsItem;
use crate::utils::{clean_tracking_url, collapse_whitespace, strip_html_tags, truncate_chars};

fn reddit_user_agent() -> String {
    let uid = &Uuid::new_v4().simple().to_string()[..8];
    format!("linux:morning-pulse-{}:v2.0.0 (by /u/dev_reader_{})", uid, uid)
}

fn clean_reddit_summary(raw_html: &str, max_chars: usize) -> String {
    let text = strip_html_tags(raw_html, 0);
    let re = Regex::new(r"(?i)submitted by\s+/u/\S+.*").unwrap();
    let cleaned = collapse_whitespace(&re.replace(&text, ""));
    truncate_chars(&cleaned, max_chars)
}

fn extract_external_url(raw_html: &str, fallback_link: &str) -> String {
    if raw_html.trim().is_empty() {
        return fallback_link.to_string();
    }
    let doc = Html::parse_fragment(raw_html);
    let a_sel = Selector::parse("a[href]").unwrap();
    for a_el in doc.select(&a_sel) {
        let label = a_el.text().collect::<Vec<_>>().join("").to_lowercase();
        if label.contains("[link]") {
            if let Some(href) = a_el.value().attr("href") {
                let h = href.trim();
                if h.starts_with("http") {
                    return clean_tracking_url(h);
                }
            }
        }
    }
    fallback_link.to_string()
}

fn is_football_sub(sub_lower: &str) -> bool {
    matches!(
        sub_lower,
        "soccer" | "football" | "premierleague" | "championsleague" | "reddevils" | "realmadrid"
    )
}

async fn try_fetch_multireddit_rss(
    client: &Client,
    host: &str,
    subreddits: &[String],
    candidate_per_sub: usize,
    limit_per_sub: usize,
) -> Vec<NewsItem> {
    let combined = subreddits.join("+");
    let total_fetch = (subreddits.len() * (candidate_per_sub + 4)).max(35);
    let url = format!("https://{}/r/{}/hot/.rss?limit={}", host, combined, total_fetch);

    let mut resp_opt = None;
    for attempt in 0..2 {
        match client
            .get(&url)
            .header("User-Agent", reddit_user_agent())
            .header(
                "Accept",
                "application/atom+xml, application/xml, text/xml;q=0.9, */*;q=0.8",
            )
            .send()
            .await
        {
            Ok(r) if r.status().as_u16() == 429 && attempt == 0 => {
                tokio::time::sleep(Duration::from_secs(2)).await;
                continue;
            }
            Ok(r) if r.status().is_success() => {
                resp_opt = Some(r);
                break;
            }
            _ => break,
        }
    }

    let Some(resp) = resp_opt else {
        return Vec::new();
    };
    let Ok(bytes) = resp.bytes().await else {
        return Vec::new();
    };
    let Ok(feed) = feed_rs::parser::parse(&bytes[..]) else {
        return Vec::new();
    };

    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut results = Vec::new();

    for entry in feed.entries {
        let title = entry
            .title
            .map(|t| collapse_whitespace(&t.content))
            .unwrap_or_default();
        let reddit_link = entry
            .links
            .first()
            .map(|l| l.href.trim().to_string())
            .unwrap_or_default();
        if title.is_empty() || reddit_link.is_empty() {
            continue;
        }

        let sub_name = entry
            .categories
            .first()
            .map(|c| c.term.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| subreddits[0].clone());
        let sub_key = sub_name.to_lowercase();

        let count = counts.entry(sub_key.clone()).or_insert(0);
        if *count >= candidate_per_sub {
            continue;
        }

        let raw_html = entry
            .content
            .and_then(|c| c.body)
            .or_else(|| entry.summary.map(|s| s.content))
            .unwrap_or_default();

        let target_url = extract_external_url(&raw_html, &reddit_link);
        let summary = clean_reddit_summary(&raw_html, 220);
        let category = if is_football_sub(&sub_key) {
            "football"
        } else {
            "reddit"
        };

        let mut item = NewsItem::new(title, target_url, format!("r/{}", sub_name), category);
        item.summary = if summary.is_empty() {
            format!("Chủ đề đang được thảo luận sôi nổi trên r/{}.", sub_name)
        } else {
            summary
        };
        item.comments_url = Some(reddit_link);
        item.extra_meta = Some(format!("r/{}", sub_name));
        item.source_group = format!("reddit:{}", sub_key);
        item.group_limit = limit_per_sub;

        // Lấy ảnh media thumbnail nếu có trong Atom entry
        if let Some(media) = entry.media.first() {
            if let Some(thumb) = media.thumbnails.first() {
                if thumb.image.uri.starts_with("https://") {
                    item.image_url = Some(thumb.image.uri.clone());
                }
            }
        }

        results.push(item);
        *count += 1;
    }

    results
}

#[derive(Debug, Deserialize)]
struct LobstersStory {
    title: String,
    url: String,
    short_id_url: String,
    score: i64,
    comment_count: i64,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct DevToArticle {
    title: String,
    url: String,
    description: Option<String>,
    positive_reactions_count: i64,
    comments_count: i64,
    cover_image: Option<String>,
}

/// Fallback chất lượng cao (Lobste.rs + DEV Community) khi chạy trên IP Datacenter (GitHub Actions Azure) bị Reddit chặn 403.
async fn fetch_dev_community_fallback(client: &Client, target_limit: usize) -> Vec<NewsItem> {
    let mut items = Vec::new();

    // 1. Lobste.rs Hottest
    if let Ok(resp) = client.get("https://lobste.rs/hottest.json").send().await {
        if resp.status().is_success() {
            if let Ok(stories) = resp.json::<Vec<LobstersStory>>().await {
                for st in stories.into_iter().take(10) {
                    let target_url = if st.url.trim().is_empty() {
                        st.short_id_url.clone()
                    } else {
                        clean_tracking_url(&st.url)
                    };
                    let tag_badge = st
                        .tags
                        .first()
                        .map(|t| format!("Lobste.rs • #{}", t))
                        .unwrap_or_else(|| "Lobste.rs".to_string());

                    let mut item = NewsItem::new(collapse_whitespace(&st.title), target_url, "Lobste.rs", "reddit");
                    item.summary = format!(
                        "Bài thảo luận kỹ thuật nổi bật trên cộng đồng Lobste.rs ({} điểm, {} bình luận).",
                        st.score, st.comment_count
                    );
                    item.score = Some(format!("⬆️ {} • 💬 {}", st.score, st.comment_count));
                    item.comments_url = Some(st.short_id_url);
                    item.extra_meta = Some(tag_badge);
                    item.source_group = "community:lobsters".to_string();
                    item.group_limit = (target_limit / 2).max(3);
                    items.push(item);
                }
            }
        }
    }

    // 2. DEV Community Top Daily
    if let Ok(resp) = client
        .get("https://dev.to/api/articles?top=1&per_page=10")
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(articles) = resp.json::<Vec<DevToArticle>>().await {
                for art in articles.into_iter().take(10) {
                    let mut item = NewsItem::new(
                        collapse_whitespace(&art.title),
                        clean_tracking_url(&art.url),
                        "DEV Community",
                        "reddit",
                    );
                    item.summary = art
                        .description
                        .unwrap_or_else(|| "Bài viết nổi bật trong ngày trên cộng đồng DEV.to.".to_string());
                    item.score = Some(format!(
                        "❤️ {} • 💬 {}",
                        art.positive_reactions_count, art.comments_count
                    ));
                    item.extra_meta = Some("DEV.to".to_string());
                    item.image_url = art.cover_image.filter(|u| u.starts_with("https://"));
                    item.source_group = "community:devto".to_string();
                    item.group_limit = (target_limit / 2).max(3);
                    items.push(item);
                }
            }
        }
    }

    items
}

pub async fn fetch_reddit_posts(client: &Client, cfg: &RedditConfig) -> Vec<NewsItem> {
    if !cfg.enabled {
        return Vec::new();
    }

    let subreddits: Vec<String> = cfg
        .subreddits
        .iter()
        .map(|s| s.trim().trim_start_matches("r/").trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    if subreddits.is_empty() {
        return Vec::new();
    }

    let candidate_per_sub = (cfg.limit_per_sub * 3).max(6);

    // Thử www.reddit.com trước, sau đó thử old.reddit.com
    let mut items = try_fetch_multireddit_rss(
        client,
        "www.reddit.com",
        &subreddits,
        candidate_per_sub,
        cfg.limit_per_sub,
    )
    .await;

    if items.is_empty() {
        items = try_fetch_multireddit_rss(
            client,
            "old.reddit.com",
            &subreddits,
            candidate_per_sub,
            cfg.limit_per_sub,
        )
        .await;
    }

    if !items.is_empty() {
        info!(
            "Đã quét {} ứng viên từ Reddit ({}).",
            items.len(),
            subreddits
                .iter()
                .map(|s| format!("r/{}", s))
                .collect::<Vec<_>>()
                .join(", ")
        );
        return items;
    }

    // Nếu IP Datacenter của GitHub Actions bị Reddit chặn 403, tự động chuyển sang Lobste.rs + DEV.to để chuyên mục Cộng Đồng luôn có tin chất lượng!
    warn!("Reddit chặn truy cập từ IP hiện tại (403/429) -> Kích hoạt nguồn Cộng đồng Dev dự phòng (Lobste.rs & DEV.to)...");
    let fallback_total = cfg.limit_per_sub * subreddits.len().max(2);
    let fallback_items = fetch_dev_community_fallback(client, fallback_total).await;
    info!(
        "Đã quét {} ứng viên từ Cộng đồng Dev dự phòng (Lobste.rs & DEV.to).",
        fallback_items.len()
    );
    fallback_items
}

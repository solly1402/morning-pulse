use log::{info, warn};
use reqwest::Client;
use serde::Deserialize;

use crate::config::HackerNewsConfig;
use crate::models::NewsItem;
use crate::utils::clean_tracking_url;

#[derive(Debug, Deserialize)]
struct AlgoliaResponse {
    #[serde(default)]
    hits: Vec<AlgoliaHit>,
}

#[derive(Debug, Deserialize)]
struct AlgoliaHit {
    title: Option<String>,
    url: Option<String>,
    #[serde(rename = "objectID")]
    object_id: Option<String>,
    #[serde(default)]
    points: i64,
    #[serde(default)]
    num_comments: i64,
}

pub async fn fetch_hacker_news(client: &Client, cfg: &HackerNewsConfig) -> Vec<NewsItem> {
    if !cfg.enabled {
        return Vec::new();
    }

    let candidate_limit = (cfg.limit * 3).max(18);
    let url = format!(
        "https://hn.algolia.com/api/v1/search?tags=front_page&hitsPerPage={}",
        candidate_limit
    );

    let mut items = Vec::new();
    match client.get(&url).send().await {
        Ok(resp) if resp.status().is_success() => match resp.json::<AlgoliaResponse>().await {
            Ok(data) => {
                for hit in data.hits {
                    let (Some(title), Some(obj_id)) = (hit.title, hit.object_id) else {
                        continue;
                    };
                    let title_trimmed = title.trim();
                    if title_trimmed.is_empty() {
                        continue;
                    }

                    let hn_link = format!("https://news.ycombinator.com/item?id={}", obj_id);
                    let article_url = hit
                        .url
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(clean_tracking_url)
                        .unwrap_or_else(|| hn_link.clone());

                    let mut item = NewsItem::new(title_trimmed, article_url, "Hacker News", "hackernews");
                    item.summary = format!(
                        "Chủ đề nổi bật trên trang nhất Hacker News ({} điểm, {} bình luận).",
                        hit.points, hit.num_comments
                    );
                    item.score = Some(format!("🔥 {} pts • 💬 {}", hit.points, hit.num_comments));
                    item.comments_url = Some(hn_link);
                    item.extra_meta = Some("Hacker News".to_string());
                    item.source_group = "hacker_news".to_string();
                    item.group_limit = cfg.limit;
                    items.push(item);
                }
            }
            Err(err) => warn!("Lỗi đọc JSON từ Hacker News: {}", err),
        },
        Ok(resp) => warn!("Hacker News API trả về HTTP {}", resp.status()),
        Err(err) => warn!("Lỗi kết nối Hacker News: {}", err),
    }

    info!(
        "Đã quét {} ứng viên từ Hacker News (mục tiêu lấy {} bài mới).",
        items.len(),
        cfg.limit
    );
    items
}

use log::{info, warn};
use reqwest::Client;

use crate::config::FeedEntry;
use crate::models::NewsItem;
use crate::utils::{clean_tracking_url, collapse_whitespace, strip_html_tags};

const FOOTBALL_KEYWORDS: &[&str] = &[
    "bóng đá",
    "hlv",
    "ngoại hạng anh",
    "premier league",
    "champions league",
    "la liga",
    "serie a",
    "bundesliga",
    "world cup",
    "euro",
    "cầu thủ",
    "bàn thắng",
    "chuyển nhượng",
    "man utd",
    "man city",
    "arsenal",
    "liverpool",
    "chelsea",
    "real madrid",
    "barca",
    "barcelona",
    "psg",
    "bayern",
    "messi",
    "ronaldo",
    "mbappe",
    "haaland",
    "tuyển việt nam",
    "v-league",
    "quả bóng vàng",
    "chấm điểm",
    "vòng bảng",
];

pub async fn fetch_rss_category(
    client: &Client,
    enabled: bool,
    limit_per_feed: usize,
    feeds: &[FeedEntry],
    category: &str,
    filter_football: bool,
) -> Vec<NewsItem> {
    if !enabled {
        return Vec::new();
    }

    let candidate_per_feed = (limit_per_feed * 3).max(6);
    let mut items = Vec::new();

    for feed_info in feeds {
        let name = if feed_info.name.trim().is_empty() {
            "RSS Feed"
        } else {
            feed_info.name.trim()
        };
        let url = feed_info.url.trim();
        if url.is_empty() {
            continue;
        }

        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(bytes) => match feed_rs::parser::parse(&bytes[..]) {
                    Ok(parsed) => {
                        let mut count = 0usize;
                        for entry in parsed.entries {
                            let title = entry
                                .title
                                .map(|t| collapse_whitespace(&t.content))
                                .unwrap_or_default();
                            let raw_link = entry
                                .links
                                .first()
                                .map(|l| l.href.trim().to_string())
                                .unwrap_or_default();
                            if title.is_empty() || raw_link.is_empty() {
                                continue;
                            }
                            let link = clean_tracking_url(&raw_link);

                            let raw_desc = entry
                                .summary
                                .map(|s| s.content)
                                .or_else(|| entry.content.and_then(|c| c.body))
                                .unwrap_or_default();
                            let summary = strip_html_tags(&raw_desc, 240);

                            if filter_football && url.to_lowercase().contains("vnexpress") {
                                let combined = format!("{} {}", title, summary).to_lowercase();
                                if !FOOTBALL_KEYWORDS.iter().any(|kw| combined.contains(kw)) {
                                    continue;
                                }
                            }

                            let mut item = NewsItem::new(title, link, name, category);
                            item.summary = if summary.is_empty() {
                                format!("Bản tin mới từ {}.", name)
                            } else {
                                summary
                            };
                            item.extra_meta = Some(name.to_string());
                            item.source_group = format!("{}:{}", category, name);
                            item.group_limit = limit_per_feed;

                            // Lấy ảnh thumbnail đính kèm trong RSS nếu có
                            if let Some(media) = entry.media.first() {
                                if let Some(thumb) = media.thumbnails.first() {
                                    if thumb.image.uri.starts_with("https://") {
                                        item.image_url = Some(thumb.image.uri.clone());
                                    }
                                } else if let Some(content) = media.content.first() {
                                    if let Some(u) = &content.url {
                                        if u.as_str().starts_with("https://") {
                                            item.image_url = Some(u.to_string());
                                        }
                                    }
                                }
                            }

                            items.push(item);
                            count += 1;
                            if count >= candidate_per_feed {
                                break;
                            }
                        }
                    }
                    Err(err) => warn!("Lỗi phân tích XML RSS {} ({}): {}", name, url, err),
                },
                Err(err) => warn!("Lỗi đọc dữ liệu RSS {}: {}", name, err),
            },
            Ok(resp) => warn!("RSS {} trả về HTTP {}", name, resp.status()),
            Err(err) => warn!("Lỗi kết nối RSS {} ({}): {}", name, url, err),
        }
    }

    info!(
        "Đã quét {} ứng viên cho chuyên mục '{}'.",
        items.len(),
        category
    );
    items
}

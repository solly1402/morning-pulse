mod config;
mod models;
mod notifiers;
mod scrapers;
mod summarizer;
mod utils;

use std::env;
use std::io::Write;
use std::time::Duration;

use anyhow::Result;
use chrono::{FixedOffset, Utc};
use log::{error, info, LevelFilter, Log, Metadata, Record};
use reqwest::Client;

use crate::config::{load_config, AppConfig};
use crate::models::NewsItem;
use crate::notifiers::discord::send_discord_digest;
use crate::notifiers::markdown_archive::save_markdown_digest;
use crate::notifiers::telegram::send_telegram_digest;
use crate::scrapers::article_reader::enrich_items_with_article_content;
use crate::scrapers::dedup::filter_limit_and_record_seen;
use crate::scrapers::github_trending::fetch_github_trending;
use crate::scrapers::hackernews::fetch_hacker_news;
use crate::scrapers::lunar_vn::format_vietnamese_date_and_lunar;
use crate::scrapers::morning_assistant::{
    fetch_football_assistant, fetch_market_ticker, fetch_weather_summary,
};
use crate::scrapers::reddit::fetch_reddit_posts;
use crate::scrapers::rss_feeds::fetch_rss_category;
use crate::summarizer::build_morning_digest;

struct SimpleLogger;

impl Log for SimpleLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= LevelFilter::Info
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            let vn_tz = FixedOffset::east_opt(7 * 3600).unwrap();
            let now_str = Utc::now().with_timezone(&vn_tz).format("%H:%M:%S");
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(
                stdout,
                "{} | {:<7} | {}",
                now_str,
                record.level(),
                record.args()
            );
        }
    }

    fn flush(&self) {}
}

static LOGGER: SimpleLogger = SimpleLogger;

fn init_logger() {
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(LevelFilter::Info));
}

async fn collect_all_news(client: &Client, cfg: &AppConfig) -> Vec<NewsItem> {
    info!("🔍 Bắt đầu thu thập dữ liệu song song từ tất cả các nguồn tin...");

    // Chạy song song toàn bộ 5 nhóm nguồn tin bằng tokio::join!
    let (gh_items, hn_items, reddit_items, tech_items, fb_items) = tokio::join!(
        fetch_github_trending(client, &cfg.sources.github_trending),
        fetch_hacker_news(client, &cfg.sources.hacker_news),
        fetch_reddit_posts(client, &cfg.sources.reddit),
        fetch_rss_category(
            client,
            cfg.sources.tech_news.enabled,
            cfg.sources.tech_news.limit_per_feed,
            &cfg.sources.tech_news.feeds,
            "tech_news",
            false,
        ),
        fetch_rss_category(
            client,
            cfg.sources.football.enabled,
            cfg.sources.football.limit_per_feed,
            &cfg.sources.football.feeds,
            "football",
            true,
        )
    );

    let mut all = Vec::with_capacity(
        gh_items.len() + hn_items.len() + reddit_items.len() + tech_items.len() + fb_items.len(),
    );
    all.extend(gh_items);
    all.extend(hn_items);
    all.extend(reddit_items);
    all.extend(tech_items);
    all.extend(fb_items);

    info!("✅ Đã quét xong tổng cộng {} tin ứng viên.", all.len());
    all
}

#[tokio::main]
async fn main() -> Result<()> {
    init_logger();

    let args: Vec<String> = env::args().collect();
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let no_ai = args.iter().any(|a| a == "--no-ai");

    let mut cfg = load_config(None)?;
    if no_ai {
        cfg.ai.enabled = false;
    }

    let client = Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(20))
        .build()?;

    let vn_tz = FixedOffset::east_opt(7 * 3600).unwrap();
    let now_vn = Utc::now().with_timezone(&vn_tz);
    let today_str = now_vn.format("%Y-%m-%d").to_string();

    let candidates = collect_all_news(&client, &cfg).await;
    if candidates.is_empty() {
        error!("Không thu thập được tin tức nào. Kết thúc chương trình.");
        std::process::exit(1);
    }

    // Lọc bỏ tin trùng trong 7 ngày qua TRƯỚC KHI cắt theo limit mỗi nguồn -> Không bao giờ bị rỗng chuyên mục!
    let history_path = cfg.base_dir.join("digests").join("seen_history.json");
    let mut items = filter_limit_and_record_seen(candidates, &history_path, &today_str, 7);

    // Đọc sâu bài viết + lấy ảnh bìa og:image + bình luận cộng đồng song song, đồng thời lấy Thời tiết, Thị trường & Bóng đá!
    info!("🌤️ Đang đồng thời đọc sâu bài viết & cập nhật Thời tiết, Thị trường, Radar CLB...");
    let fav_teams = cfg.sources.football.favorite_teams.clone();
    let (_, weather_summary, market_ticker, (club_radar, football_matches)) = tokio::join!(
        enrich_items_with_article_content(&client, &mut items),
        fetch_weather_summary(&client),
        fetch_market_ticker(&client),
        fetch_football_assistant(&client, &now_vn, &fav_teams),
    );

    // Biên tập, dịch tiếng Việt, gắn nhãn độ nóng & tạo Góc Nâng Tầm Mỗi Sáng bằng Gemini 3
    let mut digest = build_morning_digest(&client, items, &cfg, &now_vn).await;
    digest.date_lunar_line = format_vietnamese_date_and_lunar(&now_vn);
    digest.weather_summary = weather_summary;
    digest.market_ticker = market_ticker;
    digest.club_radar = club_radar;
    digest.football_matches = football_matches;

    // 1. Lưu trang Daily Digest Markdown
    if cfg.outputs.markdown_archive.enabled {
        save_markdown_digest(
            &digest,
            &cfg.base_dir,
            &cfg.outputs.markdown_archive.directory,
        )?;
    }

    if dry_run {
        info!("🧪 Chế độ --dry-run đang bật: Đã kiểm tra xong toàn bộ luồng thu thập, AI & xuất Markdown (bỏ qua gửi Telegram/Discord).");
        return Ok(());
    }

    // 2. Gửi đồng thời qua Telegram Bot & Discord Webhook
    let tg_enabled = cfg.outputs.telegram.enabled;
    let dc_enabled = cfg.outputs.discord.enabled;

    let tg_fut = async {
        if tg_enabled {
            send_telegram_digest(
                &client,
                &digest,
                &cfg.secrets.telegram_bot_token,
                &cfg.secrets.telegram_chat_id,
            )
            .await;
        }
    };
    let dc_fut = async {
        if dc_enabled {
            send_discord_digest(&client, &digest, &cfg.secrets.discord_webhook_url).await;
        }
    };
    tokio::join!(tg_fut, dc_fut);

    info!("🎉 Morning Pulse (Rust Edition 🦀) đã hoàn thành xuất sắc nhiệm vụ sáng nay!");
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::scrapers::lunar_vn::solar_to_lunar_vn;
    use crate::utils::{
        canonical_url_key, clean_tracking_url, format_thousands, split_badge_and_sanitize_title,
        truncate_chars,
    };

    #[test]
    fn test_badge_split_and_title_sanitization() {
        let (badge, title) = split_badge_and_sanitize_title(
            "[🛠️ ĐÁNG THỬ] meta / astryx — Design System [v2.0] cho AI",
            None,
        );
        assert_eq!(badge.as_deref(), Some("🛠️ ĐÁNG THỬ"));
        assert_eq!(title, "meta / astryx — Design System (v2.0) cho AI");
        assert!(!title.contains('[') && !title.contains(']'));
    }

    #[test]
    fn test_clean_tracking_url_and_canonical_key() {
        let raw = "https://www.bbc.co.uk/sport/football/articles/c674480gm220o?at_medium=RSS&at_campaign=rss&page=1#top";
        assert_eq!(
            clean_tracking_url(raw),
            "https://www.bbc.co.uk/sport/football/articles/c674480gm220o?page=1#top"
        );
        assert_eq!(
            canonical_url_key(raw),
            "https://www.bbc.co.uk/sport/football/articles/c674480gm220o?page=1"
        );
    }

    #[test]
    fn test_utf8_safe_truncation() {
        let vi = "Xin chào buổi sáng Biên Hoà, Đồng Nai ☀️!";
        let trunc = truncate_chars(vi, 18);
        assert!(trunc.ends_with("..."));
        assert!(trunc.chars().count() <= 18);
    }

    #[test]
    fn test_lunar_calendar_christmas_2026() {
        let (d, m, y, leap) = solar_to_lunar_vn(25, 12, 2026);
        assert_eq!((d, m, y, leap), (17, 11, 2026, false));
    }

    #[test]
    fn test_thousands_formatter() {
        assert_eq!(format_thousands(26045), "26,045");
        assert_eq!(format_thousands(1234567), "1,234,567");
    }
}

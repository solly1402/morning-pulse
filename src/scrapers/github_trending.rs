use std::collections::HashSet;

use log::{info, warn};
use reqwest::Client;
use scraper::{Html, Selector};

use crate::config::GithubTrendingConfig;
use crate::models::NewsItem;
use crate::utils::collapse_whitespace;

pub async fn fetch_github_trending(client: &Client, cfg: &GithubTrendingConfig) -> Vec<NewsItem> {
    if !cfg.enabled {
        return Vec::new();
    }

    // Over-fetch gấp 3 lần để sau khi lọc trùng 7 ngày vẫn luôn đủ số lượng repo mới
    let candidate_limit = (cfg.limit * 3).max(15);
    let prog_langs = if cfg.programming_languages.is_empty() {
        vec![String::new()]
    } else {
        cfg.programming_languages.clone()
    };

    let mut items = Vec::new();
    let mut seen_urls = HashSet::new();

    let row_sel = Selector::parse("article.Box-row").unwrap();
    let h2_a_sel = Selector::parse("h2 a").unwrap();
    let p_sel = Selector::parse("p").unwrap();
    let lang_sel = Selector::parse(r#"[itemprop="programmingLanguage"]"#).unwrap();
    let star_sel = Selector::parse(r#"a[href$="/stargazers"]"#).unwrap();
    let today_sel = Selector::parse("span.d-inline-block.float-sm-right").unwrap();

    for lang in &prog_langs {
        let trimmed_lang = lang.trim();
        let lang_path = if trimmed_lang.is_empty() {
            String::new()
        } else {
            format!("/{}", trimmed_lang)
        };
        let mut url = format!("https://github.com/trending{}?since={}", lang_path, cfg.since);
        if !cfg.spoken_language.trim().is_empty() {
            url.push_str(&format!("&spoken_language_code={}", cfg.spoken_language.trim()));
        }

        match client
            .get(&url)
            .header("Accept-Language", "en-US,en;q=0.9")
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                let html_text = resp.text().await.unwrap_or_default();
                let doc = Html::parse_document(&html_text);

                for row in doc.select(&row_sel) {
                    let Some(h2_a) = row.select(&h2_a_sel).next() else {
                        continue;
                    };
                    let Some(href) = h2_a.value().attr("href") else {
                        continue;
                    };
                    let repo_rel = href.trim_matches('/').trim();
                    if repo_rel.is_empty() {
                        continue;
                    }

                    let repo_url = format!("https://github.com/{}", repo_rel);
                    if !seen_urls.insert(repo_url.clone()) {
                        continue;
                    }

                    let description = row
                        .select(&p_sel)
                        .next()
                        .map(|el| collapse_whitespace(&el.text().collect::<Vec<_>>().join(" ")))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Dự án mã nguồn mở đang thịnh hành trên GitHub.".to_string());

                    let repo_lang = row
                        .select(&lang_sel)
                        .next()
                        .map(|el| collapse_whitespace(&el.text().collect::<Vec<_>>().join(" ")))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "Open Source".to_string());

                    let total_stars = row
                        .select(&star_sel)
                        .next()
                        .map(|el| collapse_whitespace(&el.text().collect::<Vec<_>>().join(" ")))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "0".to_string());

                    let stars_today = row
                        .select(&today_sel)
                        .next()
                        .map(|el| collapse_whitespace(&el.text().collect::<Vec<_>>().join(" ")))
                        .unwrap_or_default();

                    let score_str = if stars_today.is_empty() {
                        format!("⭐ {}", total_stars)
                    } else {
                        format!("⭐ {} • 📈 {}", total_stars, stars_today)
                    };

                    let mut item = NewsItem::new(
                        repo_rel.replace('/', " / "),
                        repo_url,
                        "GitHub Trending",
                        "github",
                    );
                    item.summary = description;
                    item.score = Some(score_str);
                    item.extra_meta = Some(repo_lang);
                    // Ảnh thẻ OpenGraph chính chủ của GitHub cho từng repo
                    item.image_url = Some(format!("https://opengraph.githubassets.com/1/{}", repo_rel));
                    item.source_group = "github_trending".to_string();
                    item.group_limit = cfg.limit;

                    items.push(item);
                    if items.len() >= candidate_limit {
                        break;
                    }
                }
            }
            Ok(resp) => {
                warn!("GitHub Trending trả về mã lỗi HTTP {} cho {}", resp.status(), url);
            }
            Err(err) => {
                warn!("Lỗi kết nối GitHub Trending ({}): {}", url, err);
            }
        }

        if items.len() >= candidate_limit {
            break;
        }
    }

    info!("Đã quét {} ứng viên từ GitHub Trending (mục tiêu lấy {} repo mới).", items.len(), cfg.limit);
    items
}

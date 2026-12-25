use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsItem {
    pub title: String,
    pub url: String,
    pub source: String,
    /// "github", "hackernews", "reddit", "tech_news", "football"
    pub category: String,
    pub summary: String,
    pub badge: Option<String>,
    pub score: Option<String>,
    pub comments_url: Option<String>,
    pub extra_meta: Option<String>,
    pub image_url: Option<String>,
    /// Số lượng tối đa cho nguồn con này (phục vụ cắt sau khi lọc trùng)
    #[serde(skip)]
    pub source_group: String,
    #[serde(skip)]
    pub group_limit: usize,
}

impl NewsItem {
    pub fn new(
        title: impl Into<String>,
        url: impl Into<String>,
        source: impl Into<String>,
        category: impl Into<String>,
    ) -> Self {
        let src = source.into();
        Self {
            title: title.into(),
            url: url.into(),
            source_group: src.clone(),
            source: src,
            category: category.into(),
            summary: String::new(),
            badge: None,
            score: None,
            comments_url: None,
            extra_meta: None,
            image_url: None,
            group_limit: 5,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DigestSection {
    pub key: String,
    pub title: String,
    pub emoji: String,
    pub color: u32,
    pub items: Vec<NewsItem>,
    pub ai_commentary: String,
}

#[derive(Debug, Clone)]
pub struct TopHighlight {
    pub category_label: String,
    pub badge: Option<String>,
    pub title: String,
    pub url: String,
    pub takeaway: String,
}

#[derive(Debug, Clone)]
pub struct MorningDigest {
    pub date_str: String,
    pub display_date: String,
    pub greeting: String,
    pub reading_time_min: usize,
    pub ai_overview: String,
    pub sections: Vec<DigestSection>,
    pub top_highlights: Vec<TopHighlight>,
    pub date_lunar_line: String,
    pub weather_summary: String,
    pub market_ticker: String,
    pub club_radar: String,
    pub football_matches: String,
    pub concept_of_the_day: String,
    pub daily_vocab: Vec<String>,
}

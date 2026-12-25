use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub ai: AiConfig,
    #[serde(default)]
    pub sources: SourcesConfig,
    #[serde(default)]
    pub outputs: OutputsConfig,
    #[serde(skip)]
    pub secrets: Secrets,
    #[serde(skip)]
    pub base_dir: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AiConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    #[serde(default = "default_fallback_models")]
    pub gemini_fallback_models: Vec<String>,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: default_provider(),
            gemini_model: default_gemini_model(),
            gemini_fallback_models: default_fallback_models(),
            temperature: default_temperature(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SourcesConfig {
    #[serde(default)]
    pub github_trending: GithubTrendingConfig,
    #[serde(default)]
    pub hacker_news: HackerNewsConfig,
    #[serde(default)]
    pub reddit: RedditConfig,
    #[serde(default)]
    pub tech_news: RssCategoryConfig,
    #[serde(default)]
    pub football: FootballConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GithubTrendingConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_daily")]
    pub since: String,
    #[serde(default)]
    pub spoken_language: String,
    #[serde(default = "default_empty_vec_str")]
    pub programming_languages: Vec<String>,
    #[serde(default = "default_limit_5")]
    pub limit: usize,
}

impl Default for GithubTrendingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            since: default_daily(),
            spoken_language: String::new(),
            programming_languages: default_empty_vec_str(),
            limit: 5,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct HackerNewsConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_limit_5")]
    pub limit: usize,
}

impl Default for HackerNewsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            limit: 5,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RedditConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_limit_2")]
    pub limit_per_sub: usize,
    #[serde(default = "default_subreddits")]
    pub subreddits: Vec<String>,
}

impl Default for RedditConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            limit_per_sub: 2,
            subreddits: default_subreddits(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FeedEntry {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RssCategoryConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_limit_2")]
    pub limit_per_feed: usize,
    #[serde(default)]
    pub feeds: Vec<FeedEntry>,
}

impl Default for RssCategoryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            limit_per_feed: 2,
            feeds: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct FavoriteTeam {
    pub name: String,
    pub league: String,
    pub team_id: String,
    #[serde(default = "default_ball_emoji")]
    pub emoji: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FootballConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_limit_2")]
    pub limit_per_feed: usize,
    #[serde(default = "default_favorite_teams")]
    pub favorite_teams: Vec<FavoriteTeam>,
    #[serde(default)]
    pub feeds: Vec<FeedEntry>,
}

impl Default for FootballConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            limit_per_feed: 2,
            favorite_teams: default_favorite_teams(),
            feeds: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OutputsConfig {
    #[serde(default)]
    pub markdown_archive: MarkdownArchiveConfig,
    #[serde(default)]
    pub telegram: ToggleConfig,
    #[serde(default)]
    pub discord: ToggleConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MarkdownArchiveConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_digests_dir")]
    pub directory: String,
}

impl Default for MarkdownArchiveConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            directory: default_digests_dir(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ToggleConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Default for ToggleConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Secrets {
    pub gemini_api_key: String,
    pub openai_api_key: String,
    pub openai_base_url: String,
    pub openai_model: String,
    pub telegram_bot_token: String,
    pub telegram_chat_id: String,
    pub discord_webhook_url: String,
}

fn default_true() -> bool {
    true
}
fn default_provider() -> String {
    "gemini".to_string()
}
fn default_gemini_model() -> String {
    "gemini-3-flash-preview".to_string()
}
fn default_fallback_models() -> Vec<String> {
    vec![
        "gemini-3.5-flash-lite".to_string(),
        "gemini-3.6-flash".to_string(),
        "gemini-3.1-flash-lite-preview".to_string(),
    ]
}
fn default_temperature() -> f32 {
    0.35
}
fn default_daily() -> String {
    "daily".to_string()
}
fn default_empty_vec_str() -> Vec<String> {
    vec![String::new()]
}
fn default_limit_5() -> usize {
    5
}
fn default_limit_2() -> usize {
    2
}
fn default_subreddits() -> Vec<String> {
    vec![
        "programming".to_string(),
        "technology".to_string(),
        "LocalLLaMA".to_string(),
        "soccer".to_string(),
    ]
}
fn default_ball_emoji() -> String {
    "⚽".to_string()
}
fn default_digests_dir() -> String {
    "digests".to_string()
}
pub fn default_favorite_teams() -> Vec<FavoriteTeam> {
    vec![
        FavoriteTeam {
            name: "Manchester United".to_string(),
            league: "eng.1".to_string(),
            team_id: "360".to_string(),
            emoji: "👹".to_string(),
        },
        FavoriteTeam {
            name: "Real Madrid".to_string(),
            league: "esp.1".to_string(),
            team_id: "86".to_string(),
            emoji: "👑".to_string(),
        },
    ]
}

pub fn load_config(custom_path: Option<&Path>) -> Result<AppConfig> {
    let base_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let _ = dotenvy::from_path(base_dir.join(".env"));

    let cfg_path = custom_path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| base_dir.join("config.yaml"));

    let content = fs::read_to_string(&cfg_path)
        .with_context(|| format!("Không tìm thấy file cấu hình tại: {}", cfg_path.display()))?;

    let mut cfg: AppConfig =
        serde_yaml::from_str(&content).context("Lỗi định dạng YAML trong config.yaml")?;

    cfg.base_dir = base_dir;
    cfg.secrets = Secrets {
        gemini_api_key: env::var("GEMINI_API_KEY").unwrap_or_default().trim().to_string(),
        openai_api_key: env::var("OPENAI_API_KEY").unwrap_or_default().trim().to_string(),
        openai_base_url: env::var("OPENAI_BASE_URL")
            .unwrap_or_else(|_| "https://api.openai.com/v1".to_string())
            .trim()
            .to_string(),
        openai_model: env::var("OPENAI_MODEL")
            .unwrap_or_else(|_| "gpt-4o-mini".to_string())
            .trim()
            .to_string(),
        telegram_bot_token: env::var("TELEGRAM_BOT_TOKEN").unwrap_or_default().trim().to_string(),
        telegram_chat_id: env::var("TELEGRAM_CHAT_ID").unwrap_or_default().trim().to_string(),
        discord_webhook_url: env::var("DISCORD_WEBHOOK_URL").unwrap_or_default().trim().to_string(),
    };

    Ok(cfg)
}

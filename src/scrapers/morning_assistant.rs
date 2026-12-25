use std::time::Duration;

use chrono::{DateTime, FixedOffset};
use log::debug;
use reqwest::Client;
use serde::Deserialize;
use serde_json::Value;

use crate::config::{default_favorite_teams, FavoriteTeam};
use crate::utils::format_thousands;

struct CityCoord {
    name: &'static str,
    lat: f64,
    lon: f64,
    highlight: bool,
}

const DEFAULT_CITIES: &[CityCoord] = &[
    CityCoord {
        name: "Biên Hoà, Đồng Nai",
        lat: 10.9447,
        lon: 106.8243,
        highlight: true,
    },
    CityCoord {
        name: "TP.HCM",
        lat: 10.8231,
        lon: 106.6297,
        highlight: false,
    },
    CityCoord {
        name: "Hà Nội",
        lat: 21.0285,
        lon: 105.8542,
        highlight: false,
    },
];

const FOOTBALL_LEAGUES: &[(&str, &str)] = &[
    ("Ngoại Hạng Anh", "eng.1"),
    ("Champions League", "uefa.champions"),
    ("La Liga", "esp.1"),
    ("Serie A", "ita.1"),
    ("Bundesliga", "ger.1"),
    ("Europa League", "uefa.europa"),
];

fn wmo_weather_desc(code: i64) -> &'static str {
    match code {
        0 => "☀️ Trời quang, nắng đẹp",
        1 => "🌤️ Ít mây, nắng nhẹ",
        2 => "⛅ Có mây rải rác",
        3 => "☁️ Nhiều mây",
        45 | 48 => "🌫️ Có sương mù",
        51 | 53 => "🌦️ Mưa phùn nhẹ",
        55 => "🌧️ Mưa phùn nặng hạt",
        61 => "🌦️ Có mưa nhỏ",
        63 => "🌧️ Mưa vừa",
        65 => "🌧️ Mưa to",
        80 => "🌦️ Mưa rào rải rác",
        81 | 82 => "⛈️ Mưa rào lớn",
        95 | 96 | 99 => "⛈️ Có dông lốc",
        _ => "🌤️ Thời tiết ổn định",
    }
}

async fn fetch_city_aqi(client: &Client, lat: f64, lon: f64) -> (i64, String) {
    let url = format!(
        "https://air-quality-api.open-meteo.com/v1/air-quality?latitude={}&longitude={}&current=us_aqi,pm2_5",
        lat, lon
    );
    if let Ok(resp) = client.get(&url).timeout(Duration::from_secs(8)).send().await {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                let aqi = val["current"]["us_aqi"].as_f64().unwrap_or(0.0).round() as i64;
                if aqi > 0 {
                    let badge = if aqi <= 50 {
                        format!("🟢 AQI `{}` (Tốt)", aqi)
                    } else if aqi <= 100 {
                        format!("🟡 AQI `{}` (TB)", aqi)
                    } else if aqi <= 150 {
                        format!("🟠 AQI `{}` (Kém)", aqi)
                    } else {
                        format!("🔴 AQI `{}` (Ô nhiễm)", aqi)
                    };
                    return (aqi, badge);
                }
            }
        }
    }
    (0, String::new())
}

pub async fn fetch_weather_summary(client: &Client) -> String {
    let mut lines = Vec::new();
    let mut max_rain_prob = 0i64;
    let mut max_aqi = 0i64;

    for city in DEFAULT_CITIES {
        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&daily=weathercode,temperature_2m_max,temperature_2m_min,precipitation_probability_max,uv_index_max&timezone=Asia%2FHo_Chi_Minh&forecast_days=1",
            city.lat, city.lon
        );

        let (weather_res, (aqi_val, aqi_badge)) =
            tokio::join!(client.get(&url).timeout(Duration::from_secs(10)).send(), fetch_city_aqi(client, city.lat, city.lon));

        if let Ok(resp) = weather_res {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    let daily = &val["daily"];
                    let w_code = daily["weathercode"][0].as_i64().unwrap_or(0);
                    let t_min = daily["temperature_2m_min"][0].as_f64().unwrap_or(25.0).round() as i64;
                    let t_max = daily["temperature_2m_max"][0].as_f64().unwrap_or(32.0).round() as i64;
                    let rain = daily["precipitation_probability_max"][0]
                        .as_f64()
                        .unwrap_or(0.0)
                        .round() as i64;
                    let uv = daily["uv_index_max"][0].as_f64().unwrap_or(6.0);

                    max_rain_prob = max_rain_prob.max(rain);
                    max_aqi = max_aqi.max(aqi_val);

                    let desc = wmo_weather_desc(w_code);
                    let aqi_part = if aqi_badge.is_empty() {
                        String::new()
                    } else {
                        format!(" · 😷 {}", aqi_badge)
                    };
                    let pin = if city.highlight { "📍" } else { "•" };
                    lines.push(format!(
                        "{} **{}:** {} · 🌡️ `{}–{}°C` · ☔ `{}`% · ☀️ UV `{:.1}`{}",
                        pin, city.name, desc, t_min, t_max, rain, uv, aqi_part
                    ));
                }
            }
        }
    }

    let mut tips = Vec::new();
    if max_rain_prob >= 60 {
        tips.push("khả năng mưa cao, nhớ mang theo áo mưa/ô");
    } else if max_rain_prob >= 35 {
        tips.push("chiều tối có thể mưa rào nhẹ, nên thủ sẵn áo mưa");
    }
    if max_aqi > 100 {
        tips.push("bụi mịn khá cao, nhớ đeo khẩu trang kín khi ra đường");
    }
    if !tips.is_empty() {
        let mut tip_str = tips.join("; ");
        if let Some(first_char) = tip_str.chars().next() {
            let upper = first_char.to_uppercase().to_string();
            tip_str.replace_range(0..first_char.len_utf8(), &upper);
        }
        lines.push(format!("💡 *Nhắc nhẹ: {} nhé!*", tip_str));
    }

    lines.join("\n")
}

#[derive(Debug, Deserialize)]
struct BinanceTicker {
    symbol: String,
    #[serde(rename = "lastPrice")]
    last_price: String,
    #[serde(rename = "priceChangePercent")]
    price_change_percent: String,
}

/// Lấy tỷ giá USD/VND + Giá Vàng (XAU/PAXG), Bitcoin (BTC), Ethereum (ETH).
/// Sử dụng `data-api.binance.vision` (không chặn IP Mỹ của GitHub Actions!) kèm fallback sang CoinGecko.
pub async fn fetch_market_ticker(client: &Client) -> String {
    let mut parts = Vec::new();

    // 1. Tỷ giá USD/VND
    if let Ok(resp) = client
        .get("https://open.er-api.com/v6/latest/USD")
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(vnd) = val["rates"]["VND"].as_f64() {
                    parts.push(format!("💵 **USD:** `{} ₫`", format_thousands(vnd.round() as i64)));
                }
            }
        }
    }

    // 2. Giá Vàng (PAXG ~ 1 oz XAU), BTC, ETH qua Binance Vision (hoạt động toàn cầu kể cả US Azure IP)
    let mut got_crypto = false;
    if let Ok(resp) = client
        .get("https://data-api.binance.vision/api/v3/ticker/24hr")
        .query(&[("symbols", r#"["PAXGUSDT","BTCUSDT","ETHUSDT"]"#)])
        .timeout(Duration::from_secs(8))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(tickers) = resp.json::<Vec<BinanceTicker>>().await {
                let order = [
                    ("PAXGUSDT", "🪙 **Vàng:**", "/oz"),
                    ("BTCUSDT", "₿ **BTC:**", ""),
                    ("ETHUSDT", "Ξ **ETH:**", ""),
                ];
                for (sym, label, unit) in order {
                    if let Some(t) = tickers.iter().find(|x| x.symbol == sym) {
                        if let (Ok(price), Ok(chg)) = (
                            t.last_price.parse::<f64>(),
                            t.price_change_percent.parse::<f64>(),
                        ) {
                            let arrow = if chg >= 0.0 { "📈" } else { "📉" };
                            let sign = if chg >= 0.0 { "+" } else { "" };
                            parts.push(format!(
                                "{} `${}{}` ({} `{}{:.1}%`)",
                                label,
                                format_thousands(price.round() as i64),
                                unit,
                                arrow,
                                sign,
                                chg
                            ));
                            got_crypto = true;
                        }
                    }
                }
            }
        }
    }

    // 3. Fallback sang CoinGecko nếu Binance Vision gặp sự cố
    if !got_crypto {
        if let Ok(resp) = client
            .get("https://api.coingecko.com/api/v3/simple/price?ids=pax-gold,bitcoin,ethereum&vs_currencies=usd&include_24hr_change=true")
            .timeout(Duration::from_secs(8))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    let cg_order = [
                        ("pax-gold", "🪙 **Vàng:**", "/oz"),
                        ("bitcoin", "₿ **BTC:**", ""),
                        ("ethereum", "Ξ **ETH:**", ""),
                    ];
                    for (id, label, unit) in cg_order {
                        if let Some(price) = val[id]["usd"].as_f64() {
                            let chg = val[id]["usd_24h_change"].as_f64().unwrap_or(0.0);
                            let arrow = if chg >= 0.0 { "📈" } else { "📉" };
                            let sign = if chg >= 0.0 { "+" } else { "" };
                            parts.push(format!(
                                "{} `${}{}` ({} `{}{:.1}%`)",
                                label,
                                format_thousands(price.round() as i64),
                                unit,
                                arrow,
                                sign,
                                chg
                            ));
                        }
                    }
                }
            }
        }
    }

    parts.join("  ·  ")
}

/// Chuyển chuỗi thứ hạng tiếng Anh của ESPN (ví dụ: `"18th in English Premier League"`, `"2nd in Spanish LALIGA"`) sang tiếng Việt tự nhiên.
fn translate_standing_vi(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Some((rank_part, league_part)) = trimmed.split_once(" in ") else {
        return trimmed.to_string();
    };
    let rank_num: String = rank_part.chars().filter(|c| c.is_ascii_digit()).collect();
    let league_vi = match league_part.trim() {
        "English Premier League" => "Ngoại Hạng Anh",
        "Spanish LALIGA" | "Spanish LaLiga" => "La Liga",
        "Italian Serie A" => "Serie A",
        "German Bundesliga" => "Bundesliga",
        "French Ligue 1" => "Ligue 1",
        other => other,
    };
    if rank_num.is_empty() {
        trimmed.to_string()
    } else {
        format!("Hạng {} {}", rank_num, league_vi)
    }
}

/// Chuyển ký hiệu trận đấu kiểu Mỹ `AWAY @ HOME` (ví dụ `NFO @ MAN` hoặc `MAN @ LIV`) sang tiếng Việt dễ hiểu.
fn format_next_fixture_vi(short_name: &str, team_abbrev: &str) -> String {
    if let Some((away, home)) = short_name.split_once('@') {
        let away_t = away.trim();
        let home_t = home.trim();
        if !team_abbrev.is_empty() && home_t.eq_ignore_ascii_case(team_abbrev) {
            return format!("vs {} (Sân nhà)", away_t);
        } else if !team_abbrev.is_empty() && away_t.eq_ignore_ascii_case(team_abbrev) {
            return format!("gặp {} (Sân khách)", home_t);
        }
        return format!("{} vs {}", home_t, away_t);
    }
    short_name.trim().to_string()
}

fn parse_espn_score(score_val: &Value) -> i64 {
    if let Some(n) = score_val.as_f64() {
        return n.round() as i64;
    }
    if let Some(s) = score_val.as_str() {
        return s.parse::<f64>().unwrap_or(0.0).round() as i64;
    }
    if let Some(v) = score_val.get("value").and_then(|v| v.as_f64()) {
        return v.round() as i64;
    }
    if let Some(s) = score_val.get("displayValue").and_then(|v| v.as_str()) {
        return s.parse::<f64>().unwrap_or(0.0).round() as i64;
    }
    0
}

async fn fetch_team_recent_form(client: &Client, league: &str, team_id: &str, count: usize) -> String {
    let url = format!(
        "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/teams/{}/schedule",
        league, team_id
    );
    let Ok(resp) = client.get(&url).timeout(Duration::from_secs(8)).send().await else {
        return String::new();
    };
    if !resp.status().is_success() {
        return String::new();
    }
    let Ok(val) = resp.json::<Value>().await else {
        return String::new();
    };
    let Some(events) = val["events"].as_array() else {
        return String::new();
    };

    let mut icons = Vec::new();
    for ev in events {
        let comp = &ev["competitions"][0];
        let state = comp["status"]["type"]["state"].as_str().unwrap_or("");
        let completed = comp["status"]["type"]["completed"].as_bool().unwrap_or(false);
        if state != "post" && !completed {
            continue;
        }
        let Some(competitors) = comp["competitors"].as_array() else {
            continue;
        };
        if competitors.len() < 2 {
            continue;
        }

        let mut my_team = None;
        let mut opp_team = None;
        for c in competitors {
            let cid = c["id"]
                .as_str()
                .or_else(|| c["team"]["id"].as_str())
                .unwrap_or("");
            if cid == team_id {
                my_team = Some(c);
            } else {
                opp_team = Some(c);
            }
        }
        let (Some(me), Some(opp)) = (my_team, opp_team) else {
            continue;
        };

        let my_score = parse_espn_score(&me["score"]);
        let opp_score = parse_espn_score(&opp["score"]);
        let winner = me["winner"].as_bool().unwrap_or(false);

        if winner || my_score > opp_score {
            icons.push("🟢");
        } else if my_score == opp_score {
            icons.push("🟡");
        } else {
            icons.push("🔴");
        }
    }

    if icons.is_empty() {
        return String::new();
    }
    let start = icons.len().saturating_sub(count);
    icons[start..].join(" ")
}

fn format_kickoff_vn(date_iso: &str, vn_offset: &FixedOffset) -> String {
    if date_iso.is_empty() {
        return String::new();
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(date_iso) {
        return dt.with_timezone(vn_offset).format("%H:%M %d/%m").to_string();
    }
    // ESPN đôi khi trả về `2026-12-27T16:30Z` (không có giây `:00Z`)
    if date_iso.len() == 17 && date_iso.ends_with('Z') {
        let patched = format!("{}:00Z", &date_iso[..16]);
        if let Ok(dt) = DateTime::parse_from_rfc3339(&patched) {
            return dt.with_timezone(vn_offset).format("%H:%M %d/%m").to_string();
        }
    }
    String::new()
}

/// Trả về `(club_radar, matches_today)` tách biệt rõ ràng để hiển thị không trùng lặp tiêu đề.
pub async fn fetch_football_assistant(
    client: &Client,
    now_vn: &DateTime<FixedOffset>,
    favorite_teams: &[FavoriteTeam],
) -> (String, String) {
    let vn_offset = *now_vn.offset();
    let targets = if favorite_teams.is_empty() {
        default_favorite_teams()
    } else {
        favorite_teams.to_vec()
    };

    // 1. Radar Đội bóng yêu thích
    let mut radar_lines = Vec::new();
    for t in &targets {
        let url = format!(
            "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/teams/{}",
            t.league, t.team_id
        );
        let (team_res, form_icons) = tokio::join!(
            client.get(&url).timeout(Duration::from_secs(8)).send(),
            fetch_team_recent_form(client, &t.league, &t.team_id, 5)
        );

        match team_res {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(val) = resp.json::<Value>().await {
                    let team = &val["team"];
                    let abbrev = team["abbreviation"].as_str().unwrap_or("");
                    let standing_raw = team["standingSummary"].as_str().unwrap_or("");
                    let standing_vi = translate_standing_vi(standing_raw);

                    let next_str = if let Some(ev) = team["nextEvent"].as_array().and_then(|a| a.first()) {
                        let short_name = ev["shortName"].as_str().unwrap_or("");
                        let fixture_vi = format_next_fixture_vi(short_name, abbrev);
                        let date_iso = ev["date"].as_str().unwrap_or("");
                        let ko = format_kickoff_vn(date_iso, &vn_offset);
                        if !ko.is_empty() {
                            format!("`{}` ({})", fixture_vi, ko)
                        } else if !fixture_vi.is_empty() {
                            format!("`{}`", fixture_vi)
                        } else {
                            "Đang chờ lịch".to_string()
                        }
                    } else {
                        "Đang chờ lịch".to_string()
                    };

                    let rank_part = if standing_vi.is_empty() {
                        String::new()
                    } else {
                        format!("📊 `{}`", standing_vi)
                    };
                    let form_part = if form_icons.is_empty() {
                        String::new()
                    } else {
                        format!(" · 🔥 {}", form_icons)
                    };
                    radar_lines.push(format!(
                        "• {} **{}:** {}{} · ⏭️ {}",
                        t.emoji, t.name, rank_part, form_part, next_str
                    ));
                }
            }
            Err(err) => debug!("Không thể lấy Radar đội bóng {}: {}", t.name, err),
            _ => {}
        }
    }

    // 2. Lịch & kết quả các trận cầu tâm điểm trong 24h tới
    let date_param = now_vn.format("%Y%m%d").to_string();
    let tmr_param = (*now_vn + chrono::Duration::days(1)).format("%Y%m%d").to_string();
    let mut matches = Vec::new();

    for (league_name, league_code) in FOOTBALL_LEAGUES {
        let url = format!(
            "https://site.api.espn.com/apis/site/v2/sports/soccer/{}/scoreboard?dates={}-{}",
            league_code, date_param, tmr_param
        );
        if let Ok(resp) = client.get(&url).timeout(Duration::from_secs(8)).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(events) = val["events"].as_array() {
                        for ev in events.iter().take(3) {
                            let comp = &ev["competitions"][0];
                            let Some(competitors) = comp["competitors"].as_array() else {
                                continue;
                            };
                            if competitors.len() < 2 {
                                continue;
                            }
                            let home = competitors[0]["team"]["shortDisplayName"]
                                .as_str()
                                .or_else(|| competitors[0]["team"]["displayName"].as_str())
                                .unwrap_or("");
                            let away = competitors[1]["team"]["shortDisplayName"]
                                .as_str()
                                .or_else(|| competitors[1]["team"]["displayName"].as_str())
                                .unwrap_or("");
                            let state = ev["status"]["type"]["state"].as_str().unwrap_or("pre");
                            let ko = format_kickoff_vn(ev["date"].as_str().unwrap_or(""), &vn_offset);

                            if state == "post" {
                                let hs = competitors[0]["score"].as_str().unwrap_or("0");
                                let as_ = competitors[1]["score"].as_str().unwrap_or("0");
                                matches.push(format!(
                                    "• 🏆 `{}`: **{} {} - {} {}** *(KT)*",
                                    league_name, home, hs, as_, away
                                ));
                            } else if state == "in" {
                                let hs = competitors[0]["score"].as_str().unwrap_or("0");
                                let as_ = competitors[1]["score"].as_str().unwrap_or("0");
                                matches.push(format!(
                                    "• 🔴 `{}`: **{} {} - {} {}** *(Đang đá)*",
                                    league_name, home, hs, as_, away
                                ));
                            } else {
                                let time_str = if ko.is_empty() {
                                    "Sắp diễn ra".to_string()
                                } else {
                                    format!("⏰ `{}`", ko)
                                };
                                matches.push(format!(
                                    "• ⚽ `{}`: **{} vs {}** — {}",
                                    league_name, home, away, time_str
                                ));
                            }
                            if matches.len() >= 5 {
                                break;
                            }
                        }
                    }
                }
            }
        }
        if matches.len() >= 5 {
            break;
        }
    }

    (radar_lines.join("\n"), matches.join("\n"))
}

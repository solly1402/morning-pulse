use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

use chrono::{Duration, NaiveDate};
use log::{info, warn};

use crate::models::NewsItem;
use crate::utils::{canonical_url_key, clean_tracking_url};

/// Lọc bỏ các tin đã gửi trong `retention_days` ngày trước đó VÀ cắt đúng `group_limit` cho từng nguồn.
/// Chỉ ghi nhận những bài thực sự được chọn gửi hôm nay vào `seen_history.json` để các ứng viên dự phòng vẫn có cơ hội xuất hiện vào ngày mai.
pub fn filter_limit_and_record_seen(
    candidates: Vec<NewsItem>,
    history_path: &Path,
    today_str: &str,
    retention_days: i64,
) -> Vec<NewsItem> {
    if let Some(parent) = history_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let mut seen_map: BTreeMap<String, String> = if history_path.exists() {
        match fs::read_to_string(history_path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(err) => {
                warn!("Không thể đọc file lịch sử chống trùng lặp: {}", err);
                BTreeMap::new()
            }
        }
    } else {
        BTreeMap::new()
    };

    // Xóa các bản ghi cũ quá retention_days ngày & chuẩn hóa key URL
    if let Ok(today_dt) = NaiveDate::parse_from_str(today_str, "%Y-%m-%d") {
        let cutoff_str = (today_dt - Duration::days(retention_days))
            .format("%Y-%m-%d")
            .to_string();
        let mut normalized_map = BTreeMap::new();
        for (u, dt) in seen_map {
            if dt.as_str() >= cutoff_str.as_str() {
                normalized_map.insert(canonical_url_key(&u), dt);
            }
        }
        seen_map = normalized_map;
    }

    let mut selected = Vec::new();
    let mut group_counts: HashMap<String, usize> = HashMap::new();
    let mut batch_seen: HashSet<String> = HashSet::new();
    let mut skipped_old = 0usize;

    for mut item in candidates {
        item.url = clean_tracking_url(&item.url);
        let key = canonical_url_key(&item.url);
        if key.is_empty() || !batch_seen.insert(key.clone()) {
            continue;
        }

        // Kiểm tra xem đã từng gửi ở các ngày trước chưa (cho phép chạy lại trong cùng ngày today_str)
        if let Some(prev_date) = seen_map.get(&key) {
            if prev_date != today_str {
                skipped_old += 1;
                continue;
            }
        }

        let count = group_counts.entry(item.source_group.clone()).or_insert(0);
        if *count >= item.group_limit {
            continue;
        }

        *count += 1;
        seen_map.insert(key, today_str.to_string());
        selected.push(item);
    }

    match serde_json::to_string_pretty(&seen_map) {
        Ok(json_str) => {
            if let Err(err) = fs::write(history_path, json_str) {
                warn!("Không thể lưu file lịch sử chống trùng lặp: {}", err);
            }
        }
        Err(err) => warn!("Lỗi serialize lịch sử chống trùng lặp: {}", err),
    }

    if skipped_old > 0 {
        info!(
            "🧹 Đã lọc bỏ {} tin cũ từng xuất hiện trong {} ngày qua -> Chọn ra {} tin mới tinh!",
            skipped_old,
            retention_days,
            selected.len()
        );
    } else {
        info!(
            "✨ Toàn bộ {} tin được chọn đều là tin mới trong ngày!",
            selected.len()
        );
    }

    selected
}

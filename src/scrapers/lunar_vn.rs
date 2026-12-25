use std::f64::consts::PI;

use chrono::{Datelike, Duration, FixedOffset, DateTime};

const CAN: [&str; 10] = ["Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý"];
const CHI: [&str; 12] = ["Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi"];
const WEEKDAYS_VI: [&str; 7] = [
    "Thứ Hai",
    "Thứ Ba",
    "Thứ Tư",
    "Thứ Năm",
    "Thứ Sáu",
    "Thứ Bảy",
    "Chủ Nhật",
];

fn jd_from_date(dd: i32, mm: i32, yy: i32) -> i32 {
    let a = (14 - mm) / 12;
    let y = yy + 4800 - a;
    let m = mm + 12 * a - 3;
    let mut jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - y / 100 + y / 400 - 32045;
    if jd < 2299161 {
        jd = dd + (153 * m + 2) / 5 + 365 * y + y / 4 - 32083;
    }
    jd
}

fn new_moon(k: i32) -> i32 {
    let t = (k as f64) / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let dr = PI / 180.0;
    let mut jd1 = 2415020.75933 + 29.53058868 * (k as f64) + 0.0001178 * t2 - 0.000000155 * t3;
    jd1 += 0.00033 * ((166.56 + 132.87 * t - 0.009173 * t2) * dr).sin();
    let m = 359.2242 + 29.10535608 * (k as f64) - 0.0000333 * t2 - 0.00000347 * t3;
    let mpr = 306.0253 + 385.81691806 * (k as f64) + 0.0107306 * t2 + 0.00001236 * t3;
    let f = 21.2964 + 390.67050646 * (k as f64) - 0.0016528 * t2 - 0.00000239 * t3;
    let mut c1 = (0.1734 - 0.000393 * t) * (m * dr).sin() + 0.0021 * (2.0 * dr * m).sin();
    c1 = c1 - 0.4068 * (mpr * dr).sin() + 0.0161 * (dr * 2.0 * mpr).sin();
    c1 -= 0.0004 * (dr * 3.0 * mpr).sin();
    c1 = c1 + 0.0104 * (dr * 2.0 * f).sin() - 0.0051 * (dr * (m + mpr)).sin();
    c1 = c1 - 0.0074 * (dr * (m - mpr)).sin() + 0.0004 * (dr * (2.0 * f + m)).sin();
    c1 = c1 - 0.0004 * (dr * (2.0 * f - m)).sin() - 0.0006 * (dr * (2.0 * f + mpr)).sin();
    c1 += 0.0010 * (dr * (2.0 * f - mpr)).sin() + 0.0005 * (dr * (2.0 * mpr + m)).sin();
    let deltat = if t < -11.0 {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00000845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };
    let jd_new = jd1 + c1 - deltat;
    (jd_new + 0.5 + 7.0 / 24.0).floor() as i32
}

fn sun_longitude(jdn: i32) -> i32 {
    let t = ((jdn as f64) - 2451545.5 - 7.0 / 24.0) / 36525.0;
    let t2 = t * t;
    let dr = PI / 180.0;
    let m = 357.52910 + 35999.05030 * t - 0.0001559 * t2 - 0.00000048 * t * t2;
    let l0 = 280.46645 + 36000.76983 * t + 0.0003032 * t2;
    let mut dl = (1.914600 - 0.004817 * t - 0.000014 * t2) * (dr * m).sin();
    dl += (0.019993 - 0.000101 * t) * (dr * 2.0 * m).sin() + 0.000290 * (dr * 3.0 * m).sin();
    let mut l_true = (l0 + dl) * dr;
    l_true -= PI * 2.0 * ((l_true / (PI * 2.0)).trunc());
    if l_true < 0.0 {
        l_true += PI * 2.0;
    }
    ((l_true / PI * 6.0).floor()) as i32
}

fn get_lunar_month11(yy: i32) -> i32 {
    let off = jd_from_date(31, 12, yy) - 2415021;
    let k = ((off as f64) / 29.530588853).trunc() as i32;
    let mut nm = new_moon(k);
    let sun_long = sun_longitude(nm);
    if sun_long >= 9 {
        nm = new_moon(k - 1);
    }
    nm
}

fn get_leap_month_offset(a11: i32) -> i32 {
    let k = (((a11 as f64) - 2415021.076998695) / 29.530588853 + 0.5).trunc() as i32;
    let mut i = 1;
    let mut arc = sun_longitude(new_moon(k + i));
    loop {
        let last = arc;
        i += 1;
        arc = sun_longitude(new_moon(k + i));
        if !(arc != last && i < 14) {
            break;
        }
    }
    i - 1
}

/// Đổi ngày Dương lịch sang Âm lịch Việt Nam (GMT+7). Trả về `(ngày, tháng, năm, nhuận)`.
pub fn solar_to_lunar_vn(dd: i32, mm: i32, yy: i32) -> (i32, i32, i32, bool) {
    let day_number = jd_from_date(dd, mm, yy);
    let k = (((day_number as f64) - 2415021.076998695) / 29.530588853).trunc() as i32;
    let mut month_start = new_moon(k + 1);
    if month_start > day_number {
        month_start = new_moon(k);
    }
    let mut a11 = get_lunar_month11(yy);
    let mut b11 = a11;
    let mut lunar_year = if a11 >= month_start {
        a11 = get_lunar_month11(yy - 1);
        yy
    } else {
        b11 = get_lunar_month11(yy + 1);
        yy + 1
    };

    let lunar_day = day_number - month_start + 1;
    let diff = (month_start - a11) / 29;
    let mut lunar_leap = false;
    let mut lunar_month = diff + 11;

    if b11 - a11 > 365 {
        let leap_month_diff = get_leap_month_offset(a11);
        if diff >= leap_month_diff {
            lunar_month = diff + 10;
            if diff == leap_month_diff {
                lunar_leap = true;
            }
        }
    }
    if lunar_month > 12 {
        lunar_month -= 12;
    }
    if lunar_month >= 11 && diff < 4 {
        lunar_year -= 1;
    }

    (lunar_day, lunar_month, lunar_year, lunar_leap)
}

pub fn format_vietnamese_date_and_lunar(now_vn: &DateTime<FixedOffset>) -> String {
    let wd_idx = now_vn.weekday().num_days_from_monday() as usize;
    let wd_name = WEEKDAYS_VI[wd_idx];
    let (l_day, l_month, l_year, is_leap) =
        solar_to_lunar_vn(now_vn.day() as i32, now_vn.month() as i32, now_vn.year());

    let can_idx = ((l_year + 6).rem_euclid(10)) as usize;
    let chi_idx = ((l_year + 8).rem_euclid(12)) as usize;
    let can_chi_year = format!("{} {}", CAN[can_idx], CHI[chi_idx]);
    let leap_str = if is_leap { " (Nhuận)" } else { "" };

    let mut notes = Vec::new();

    // Lời chúc ngày lễ đặc biệt Dương lịch & Âm lịch
    match (now_vn.day(), now_vn.month()) {
        (24, 12) | (25, 12) => notes.push("🎄 **Giáng Sinh an lành & ấm áp!**".to_string()),
        (1, 1) => notes.push("🎆 **Chúc Mừng Năm Mới Dương Lịch!**".to_string()),
        (30, 4) => notes.push("🇻🇳 **Chào mừng ngày lễ 30/4!**".to_string()),
        (1, 5) => notes.push("🎉 **Nghỉ lễ Quốc tế Lao động 1/5 vui vẻ!**".to_string()),
        (2, 9) => notes.push("🇻🇳 **Chào mừng Quốc khánh 2/9!**".to_string()),
        _ => {}
    }

    if l_month == 1 && (1..=3).contains(&l_day) {
        notes.push(format!("🧧 **Chúc Mừng Năm Mới Xuân {} (Mùng {} Tết)!**", can_chi_year, l_day));
    } else if l_month == 12 && l_day == 23 {
        notes.push("🐟 **Hôm nay 23 tháng Chạp (Ông Công Ông Táo)!**".to_string());
    } else if l_day == 1 {
        notes.push("🌑 **Hôm nay là Mùng 1 đầu tháng Âm lịch!**".to_string());
    } else if l_day == 15 {
        notes.push("🌕 **Hôm nay là ngày Rằm (15 Âm lịch)!**".to_string());
    } else {
        let tmr = *now_vn + Duration::days(1);
        let (t_day, _, _, _) = solar_to_lunar_vn(tmr.day() as i32, tmr.month() as i32, tmr.year());
        if t_day == 1 {
            notes.push("🔔 *Ngày mai là Mùng 1 Âm lịch*".to_string());
        } else if t_day == 15 {
            notes.push("🔔 *Ngày mai là ngày Rằm (15 Âm lịch)*".to_string());
        }
    }

    if wd_idx == 4 {
        notes.push("🎉 *Thứ Sáu rồi, cố lên bạn ơi!*".to_string());
    } else if wd_idx >= 5 {
        notes.push("☕ *Cuối tuần thư giãn!*".to_string());
    }

    let note_suffix = if notes.is_empty() {
        String::new()
    } else {
        format!("  •  {}", notes.join("  •  "))
    };

    format!(
        "📅 **{} ({})** — Âm lịch: `{:02}/{:02}` năm **{}**{}{}",
        wd_name,
        now_vn.format("%d/%m/%Y"),
        l_day,
        l_month,
        can_chi_year,
        leap_str,
        note_suffix
    )
}

//! The clock and calendar arithmetic (proleptic Gregorian, UTC), without a date
//! library: Syphra only needs days and milliseconds.

use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since the Unix epoch, as stored in the history.
pub fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64)
}

/// Days since 1970-01-01 for a `YYYYMMDD` date (proleptic Gregorian calendar).
pub(crate) fn days_from_yyyymmdd(date: u32) -> Option<i64> {
    let (y, m, d) = (
        (date / 10_000) as i64,
        ((date / 100) % 100) as i64,
        (date % 100) as i64,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The UTC day of a Unix time, as YYYY-MM-DD (Howard Hinnant's `civil_from_days`).
pub(crate) fn day_from_unix(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_calendar_days() {
        assert_eq!(days_from_yyyymmdd(19_700_101), Some(0));
        assert_eq!(days_from_yyyymmdd(20_000_301), Some(11_017));
        assert_eq!(days_from_yyyymmdd(20_261_399), None);
        assert_eq!(day_from_unix(0), "1970-01-01");
        assert_eq!(day_from_unix(-86_400), "1969-12-31");
        assert_eq!(day_from_unix(4_102_444_800), "2100-01-01");
    }
}

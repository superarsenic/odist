const MS_PER_SECOND: i64 = 1000;
const SECONDS_PER_DAY: i64 = 86_400;
const DAYS_PER_ERA: i64 = 146_097;
const YEARS_PER_ERA: i64 = 400;
const DAYS_BEFORE_1970: i64 = 719_468;
const LATEST: i64 = 253_402_300_799;

pub fn text_of(milliseconds: i64) -> String {
    let seconds = milliseconds.div_euclid(MS_PER_SECOND).clamp(0, LATEST);
    let (days, second) = (seconds / SECONDS_PER_DAY, seconds % SECONDS_PER_DAY);
    let shifted = days + DAYS_BEFORE_1970;
    let era = shifted / DAYS_PER_ERA;
    let day_of_era = shifted % DAYS_PER_ERA;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = era * YEARS_PER_ERA + year_of_era + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        second / 3600,
        second / 60 % 60,
        second % 60
    )
}

pub fn milliseconds_of(text: &str) -> Option<i64> {
    let (date, time) = text.trim().split_once('T').unwrap_or((text.trim(), ""));
    let numbers = |text: &str, sign| -> Vec<Option<i64>> {
        text.split(sign).map(|part| part.parse().ok()).collect()
    };
    let [year, month, day] = numbers(date, '-').try_into().ok()?;
    let (year, month, day) = (year?, month?, day?);
    let is_date =
        (1..=9999).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    if !is_date {
        return None;
    }
    let (clock, zone) = match time.find(['Z', '+', '-']) {
        Some(at) => time.split_at(at),
        None => (time, ""),
    };
    let clock = clock.split('.').next().unwrap_or_default();
    let clock = numbers(clock, ':');
    let part = |index: usize, most: i64| {
        let part = clock.get(index).copied().flatten();
        part.unwrap_or(0).clamp(0, most)
    };
    let seconds = part(0, 23) * 3600 + part(1, 59) * 60 + part(2, 59);
    let zone = zone.split_at_checked(1).and_then(|(sign, zone)| {
        let [hours, minutes] = numbers(zone, ':').try_into().ok()?;
        let seconds = (hours?.clamp(0, 14) * 60 + minutes?.clamp(0, 59)) * 60;
        Some(if sign == "-" { -seconds } else { seconds })
    });
    let shifted = if month > 2 { year } else { year - 1 };
    let era = shifted.div_euclid(YEARS_PER_ERA);
    let year_of_era = shifted.rem_euclid(YEARS_PER_ERA);
    let month_from_march = (month + 9) % 12;
    let day_of_year = (153 * month_from_march + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * DAYS_PER_ERA + day_of_era - DAYS_BEFORE_1970;
    Some((days * SECONDS_PER_DAY + seconds - zone.unwrap_or(0)) * MS_PER_SECOND)
}

#[cfg(test)]
mod tests {
    use super::{milliseconds_of, text_of};

    #[test]
    fn moments_are_written_as_dates() {
        for (milliseconds, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (-5, "1970-01-01T00:00:00Z"),
            (951_782_400_000, "2000-02-29T00:00:00Z"),
            (1_766_448_000_000, "2025-12-23T00:00:00Z"),
            (1_735_689_599_999, "2024-12-31T23:59:59Z"),
            (i64::MAX, "9999-12-31T23:59:59Z"),
        ] {
            assert_eq!(text_of(milliseconds), text);
        }
    }

    #[test]
    fn moments_are_read_as_they_are_written() {
        for seconds in [0, 951_827_696, 1_709_251_199, 4_102_444_800] {
            let milliseconds = seconds * 1000;
            assert_eq!(milliseconds_of(&text_of(milliseconds)), Some(milliseconds));
        }
        let noon = milliseconds_of("2024-05-01T12:00:00Z");
        assert_eq!(milliseconds_of("2024-05-01T14:00:00.123+02:00"), noon);
        assert_eq!(milliseconds_of("2024-05-01T12:00:00"), noon);
        for damaged in ["", "yesterday", "2024-13-01T00:00:00Z", "2024-05"] {
            assert_eq!(milliseconds_of(damaged), None, "{damaged}");
        }
    }
}

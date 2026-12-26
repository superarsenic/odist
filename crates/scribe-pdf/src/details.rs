use krilla::metadata::{DateTime, Metadata};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 24 * 60 * 60;
const PRODUCER: &str = "scribe";
const MINUTES_IN_AN_HOUR: i16 = 60;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub title: String,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub created: Option<Date>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub minutes_from_utc: i16,
}

impl From<SystemTime> for Date {
    fn from(time: SystemTime) -> Self {
        let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
        let (mut days, second) = (since.as_secs() / DAY, since.as_secs() % DAY);
        let mut year = 1970;
        while days >= days_in_year(year) {
            days -= days_in_year(year);
            year += 1;
        }
        let mut month = 1;
        for length in month_lengths(year) {
            if days < length {
                break;
            }
            days -= length;
            month += 1;
        }
        let small = |number: u64| u8::try_from(number).unwrap_or_default();
        Self {
            year,
            month,
            day: small(days + 1),
            hour: small(second / 3600),
            minute: small(second / 60 % 60),
            second: small(second % 60),
            minutes_from_utc: 0,
        }
    }
}

const fn days_in_year(year: u16) -> u64 {
    if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) {
        366
    } else {
        365
    }
}

const fn month_lengths(year: u16) -> [u64; 12] {
    let february = days_in_year(year) - 337;
    [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
}

impl Date {
    fn written(self) -> DateTime {
        let hours = self.minutes_from_utc / MINUTES_IN_AN_HOUR;
        let minutes = (self.minutes_from_utc % MINUTES_IN_AN_HOUR).unsigned_abs();
        DateTime::new(self.year)
            .month(self.month)
            .day(self.day)
            .hour(self.hour)
            .minute(self.minute)
            .second(self.second)
            .utc_offset_hour(i8::try_from(hours).unwrap_or(0))
            .utc_offset_minute(u8::try_from(minutes).unwrap_or(0))
    }
}

impl Details {
    pub(crate) fn has_title(&self) -> bool {
        !self.title.trim().is_empty()
    }

    pub(crate) fn metadata(&self) -> Metadata {
        let authors = self.authors.iter().filter(|name| !name.is_empty());
        let mut metadata = Metadata::new()
            .producer(PRODUCER.to_owned())
            .title(self.title.clone())
            .authors(authors.cloned().collect());
        if let Some(language) = self.language.as_ref().filter(|tag| !tag.is_empty()) {
            metadata = metadata.language(language.clone());
        }
        if let Some(date) = self.created {
            metadata = metadata.creation_date(date.written());
        }
        metadata
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_time_of_the_system_becomes_a_date() {
        for (seconds, day, time) in [
            (0, (1970, 1, 1), (0, 0, 0)),
            (951_782_400, (2000, 2, 29), (0, 0, 0)),
            (1_798_286_399, (2026, 12, 26), (11, 59, 59)),
            (4_107_542_400, (2100, 3, 1), (0, 0, 0)),
        ] {
            let date = Date::from(UNIX_EPOCH + Duration::from_secs(seconds));
            assert_eq!((date.year, date.month, date.day), day);
            assert_eq!((date.hour, date.minute, date.second), time);
        }
    }
}

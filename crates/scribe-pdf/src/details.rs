use krilla::metadata::{DateTime, Metadata};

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

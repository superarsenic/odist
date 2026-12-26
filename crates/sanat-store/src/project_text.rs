use crate::StoreError;
use crate::schema::APPLICATION_ID;
use serde_json::Value;
use serde_json::value::RawValue;
use std::collections::BTreeMap;

pub const PROJECT_VERSION: u32 = 1;

const FORMAT: &str = "format";
const VERSION: &str = "version";
const SETTINGS: &str = "settings";
const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";
const SQLITE_START: &[u8] = b"SQLite format 3\0";
const SQLITE_VERSION_AT: usize = 60;
const SQLITE_APPLICATION_AT: usize = 68;

pub type Settings = BTreeMap<String, Value>;
pub type SettingChanges = BTreeMap<String, Option<Value>>;
type RawMembers = BTreeMap<String, Box<RawValue>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsKind {
    Project,
    Preferences,
}

impl SettingsKind {
    const ALL: [Self; 2] = [Self::Project, Self::Preferences];

    const fn format_names(self) -> [&'static str; 2] {
        match self {
            Self::Project => ["\"sanat-project\"", "\"scribe-project\""],
            Self::Preferences => ["\"sanat-preferences\"", "\"scribe-preferences\""],
        }
    }

    fn known_name(self, format: &str) -> Option<&'static str> {
        let mut names = self.format_names().into_iter();
        names.find(|name| *name == format)
    }

    pub(crate) fn named_in(bytes: &[u8]) -> Option<Self> {
        let members = members_of(bytes).ok()?;
        let format = members.get(FORMAT)?.get();
        Self::ALL
            .into_iter()
            .find(|kind| kind.known_name(format).is_some())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectText {
    format: &'static str,
    settings: BTreeMap<String, String>,
    unknown: BTreeMap<String, String>,
}

fn unreadable(problem: &str) -> StoreError {
    StoreError::Unreadable(problem.to_owned())
}

fn members_of(bytes: &[u8]) -> Result<RawMembers, StoreError> {
    let text = bytes.strip_prefix(BYTE_ORDER_MARK).unwrap_or(bytes);
    Ok(serde_json::from_slice(text)?)
}

fn number_at(bytes: &[u8], at: usize) -> Option<u32> {
    let number = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(number))
}

fn texts(members: RawMembers) -> BTreeMap<String, String> {
    let members = members.into_iter();
    members
        .map(|(key, value)| (key, value.get().to_owned()))
        .collect()
}

fn check_version(version: Option<Box<RawValue>>) -> Result<(), StoreError> {
    let version = version.and_then(|version| version.get().parse::<u64>().ok());
    match version.map(|version| u32::try_from(version).unwrap_or(u32::MAX)) {
        Some(PROJECT_VERSION) => Ok(()),
        Some(version) if version > PROJECT_VERSION => Err(StoreError::NewerFormat(version)),
        _ => Err(unreadable("the version of the project")),
    }
}

fn indented(value: &Value) -> Result<String, StoreError> {
    Ok(serde_json::to_string_pretty(value)?.replace('\n', "\n    "))
}

impl ProjectText {
    pub(crate) const fn empty(kind: SettingsKind) -> Self {
        let [format, _] = kind.format_names();
        Self {
            format,
            settings: BTreeMap::new(),
            unknown: BTreeMap::new(),
        }
    }

    pub(crate) fn with(settings: &Settings, kind: SettingsKind) -> Result<Self, StoreError> {
        let mut text = Self::empty(kind);
        let settings = settings.iter();
        text.change(
            &settings
                .map(|(key, value)| (key.clone(), Some(value.clone())))
                .collect(),
        )?;
        Ok(text)
    }

    pub(crate) fn parse(bytes: &[u8], kind: SettingsKind) -> Result<Self, StoreError> {
        if bytes.starts_with(SQLITE_START) {
            let is_ours = number_at(bytes, SQLITE_APPLICATION_AT) == Some(APPLICATION_ID);
            let version = number_at(bytes, SQLITE_VERSION_AT).filter(|_| is_ours);
            return Err(version.map_or(StoreError::NotASanatFile, StoreError::OlderFormat));
        }
        let mut members = members_of(bytes)?;
        let format = members.remove(FORMAT);
        let format = format.and_then(|format| kind.known_name(format.get()));
        let format = format.ok_or(StoreError::NotASanatFile)?;
        check_version(members.remove(VERSION))?;
        let settings = members.remove(SETTINGS);
        let settings = settings.ok_or_else(|| unreadable("the settings of the project"))?;
        Ok(Self {
            format,
            settings: texts(serde_json::from_str(settings.get())?),
            unknown: texts(members),
        })
    }

    fn value(&self, key: &str) -> Option<Value> {
        serde_json::from_str(self.settings.get(key)?).ok()
    }

    pub(crate) fn settings(&self) -> Settings {
        let keys = self.settings.keys();
        keys.filter_map(|key| Some((key.clone(), self.value(key)?)))
            .collect()
    }

    pub(crate) fn unreadable_settings(&self) -> Vec<String> {
        let keys = self.settings.keys();
        keys.filter(|key| self.value(key).is_none())
            .cloned()
            .collect()
    }

    pub(crate) fn change(&mut self, changes: &SettingChanges) -> Result<(), StoreError> {
        for (key, change) in changes {
            match change {
                None => {
                    self.settings.remove(key);
                }
                Some(value) if self.value(key).as_ref() != Some(value) => {
                    self.settings.insert(key.clone(), indented(value)?);
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, StoreError> {
        let entry = |key: &str, value: &str| -> Result<String, StoreError> {
            Ok(format!("{}: {value}", serde_json::to_string(key)?))
        };
        let settings = self.settings.iter();
        let settings: Vec<String> = settings
            .map(|(key, value)| entry(key, value))
            .collect::<Result<_, _>>()?;
        let settings = match settings.is_empty() {
            true => "{}".to_owned(),
            false => format!("{{\n    {}\n  }}", settings.join(",\n    ")),
        };
        let mut members = vec![
            entry(FORMAT, self.format)?,
            entry(VERSION, &PROJECT_VERSION.to_string())?,
            entry(SETTINGS, &settings)?,
        ];
        for (key, value) in &self.unknown {
            members.push(entry(key, value)?);
        }
        Ok(format!("{{\n  {}\n}}\n", members.join(",\n  ")).into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::{ProjectText, SettingChanges, Settings, SettingsKind};
    use serde_json::json;

    const TEXT: &str = r#"{
  "format": "sanat-project",
  "version": 1,
  "settings": {
    "page": {
      "paper": "A4",
      "margins": [
        10,
        12.5
      ]
    },
    "ürsprung": null
  }
}
"#;

    #[test]
    fn the_text_has_a_fixed_order_and_a_line_for_each_entry() {
        let settings = Settings::from([
            ("ürsprung".to_owned(), json!(null)),
            (
                "page".to_owned(),
                json!({"paper": "A4", "margins": [10, 12.5]}),
            ),
        ]);
        let text = ProjectText::with(&settings, SettingsKind::Project).unwrap();
        assert_eq!(String::from_utf8(text.to_bytes().unwrap()).unwrap(), TEXT);
        let again = ProjectText::parse(TEXT.as_bytes(), SettingsKind::Project).unwrap();
        assert_eq!(again, text);
        assert_eq!(again.settings(), settings);
        let empty = ProjectText::empty(SettingsKind::Project)
            .to_bytes()
            .unwrap();
        assert_eq!(
            ProjectText::parse(&empty, SettingsKind::Project).unwrap(),
            ProjectText::empty(SettingsKind::Project)
        );
    }

    #[test]
    fn a_file_with_the_former_name_of_the_format_is_read_and_keeps_it() {
        let former = TEXT.replace("sanat-project", "scribe-project");
        let text = ProjectText::parse(former.as_bytes(), SettingsKind::Project).unwrap();
        assert_eq!(text.settings()["page"]["paper"], json!("A4"));
        assert_eq!(text.to_bytes().unwrap(), former.as_bytes());
        assert_eq!(
            SettingsKind::named_in(former.as_bytes()),
            Some(SettingsKind::Project)
        );
        assert!(ProjectText::parse(former.as_bytes(), SettingsKind::Preferences).is_err());
    }

    #[test]
    fn a_byte_order_mark_is_accepted_and_not_written() {
        let marked = format!("\u{feff}{TEXT}");
        let text = ProjectText::parse(marked.as_bytes(), SettingsKind::Project).unwrap();
        assert_eq!(text.to_bytes().unwrap(), TEXT.as_bytes());
        let twice = format!("\u{feff}{marked}");
        assert!(ProjectText::parse(twice.as_bytes(), SettingsKind::Project).is_err());
    }

    #[test]
    fn what_cannot_be_read_or_is_unknown_stays_exactly_as_it_is() {
        let odd = [
            r#""huge": 1e999"#,
            r#""half": "\ud800""#,
            r#""long": 123456789012345678901234567890"#,
        ];
        let written = format!(
            r#"{{"acme/x": {{"b":1,  "a":2.0}}, "version":1, "format":"sanat-project",
            "settings":{{{}, "page": "A4"}}}}"#,
            odd.join(",")
        );
        let mut text = ProjectText::parse(written.as_bytes(), SettingsKind::Project).unwrap();
        assert_eq!(text.unreadable_settings(), ["half", "huge"]);
        assert_eq!(text.settings()["page"], json!("A4"));
        let changes = SettingChanges::from([("page".to_owned(), Some(json!("A5")))]);
        text.change(&changes).unwrap();
        let after = String::from_utf8(text.to_bytes().unwrap()).unwrap();
        for kept in odd.iter().chain(&[r#""acme/x": {"b":1,  "a":2.0}"#]) {
            assert!(after.contains(kept), "{after}");
        }
        assert!(after.contains(r#""page": "A5""#));
        assert_eq!(
            ProjectText::parse(after.as_bytes(), SettingsKind::Project).unwrap(),
            text
        );
    }
}

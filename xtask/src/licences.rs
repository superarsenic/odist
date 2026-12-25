use crate::problem::Problem;
use serde_json::{Value, json};
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Crate,
    Data,
    Font,
    Library,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Crate => "crate",
            Self::Data => "data",
            Self::Font => "font",
            Self::Library => "library",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub version: String,
    pub kind: Kind,
    pub licence: String,
    pub texts: Vec<String>,
}

impl Part {
    pub fn title(&self) -> String {
        format!("{} {}", self.name, self.version).trim().to_owned()
    }
}

#[derive(Debug)]
pub struct Licences {
    parts: Vec<(Part, Vec<usize>)>,
    texts: Vec<String>,
}

impl Licences {
    pub fn of(mut parts: Vec<Part>) -> Result<Self, Problem> {
        parts.sort_by_cached_key(|part| (part.name.to_lowercase(), part.version.clone()));
        let mut texts: Vec<String> = Vec::new();
        let mut numbered = Vec::new();
        let mut without_text = Vec::new();
        for part in parts {
            let mut numbers = Vec::new();
            for text in part.texts.iter().map(|text| tidy(text)) {
                if text.is_empty() {
                    continue;
                }
                let known = texts.iter().position(|known| *known == text);
                let number = known.unwrap_or(texts.len());
                if known.is_none() {
                    texts.push(text);
                }
                if !numbers.contains(&number) {
                    numbers.push(number);
                }
            }
            if numbers.is_empty() {
                without_text.push(part.title());
            }
            numbered.push((part, numbers));
        }
        if !without_text.is_empty() {
            return Err(Problem::WithoutText(without_text));
        }
        Ok(Self {
            parts: numbered,
            texts,
        })
    }

    pub fn count(&self) -> (usize, usize) {
        (self.parts.len(), self.texts.len())
    }

    pub fn to_json(&self) -> String {
        let parts = self.parts.iter().map(|(part, texts)| {
            json!({
                "name": part.name,
                "version": part.version,
                "kind": part.kind.name(),
                "licence": part.licence,
                "texts": texts,
            })
        });
        let parts: Vec<Value> = parts.collect();
        json!({ "parts": parts, "texts": self.texts }).to_string()
    }

    pub fn to_text(&self) -> String {
        let mut out = "scribe contains the work of others. This file names it and holds \
                       the licence texts.\n\n"
            .to_owned();
        for (part, texts) in &self.parts {
            let numbers: Vec<String> = texts.iter().map(|text| (text + 1).to_string()).collect();
            let numbers = numbers.join(", ");
            let _ = writeln!(out, "{}: {} (text {numbers})", part.title(), part.licence);
        }
        for (text, number) in self.texts.iter().zip(1..) {
            let line = "=".repeat(72);
            let _ = write!(out, "\n{line}\nText {number}\n{line}\n\n{text}\n");
        }
        out
    }
}

fn tidy(text: &str) -> String {
    let text = text.trim_start_matches('\u{FEFF}').replace("\r\n", "\n");
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    lines.join("\n").trim_matches('\n').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, texts: &[&str]) -> Part {
        Part {
            name: name.to_owned(),
            version: "1.0.0".to_owned(),
            kind: Kind::Crate,
            licence: "MIT".to_owned(),
            texts: texts.iter().map(|text| (*text).to_owned()).collect(),
        }
    }

    #[test]
    fn equal_texts_are_kept_once() {
        let parts = vec![
            part("b", &["one\r\ntwo  \r\n", "other"]),
            part("a", &["\none\ntwo\n", "one\ntwo"]),
        ];
        let licences = Licences::of(parts).unwrap();
        assert_eq!(licences.count(), (2, 2));
        let data: Value = serde_json::from_str(&licences.to_json()).unwrap();
        assert_eq!(data["texts"], json!(["one\ntwo", "other"]));
        assert_eq!(data["parts"][0]["name"], "a");
        assert_eq!(data["parts"][0]["texts"], json!([0]));
        assert_eq!(data["parts"][1]["texts"], json!([0, 1]));
        assert_eq!(data["parts"][1]["kind"], "crate");
        let text = licences.to_text();
        assert!(text.contains("b 1.0.0: MIT (text 1, 2)\n"));
        assert!(text.contains("Text 2\n"));
    }

    #[test]
    fn a_part_without_a_text_is_refused_by_name() {
        let parts = vec![part("a", &["text"]), part("b", &[]), part("c", &[" \n"])];
        let Err(Problem::WithoutText(names)) = Licences::of(parts) else {
            panic!("parts without a text were accepted");
        };
        assert_eq!(names, ["b 1.0.0", "c 1.0.0"]);
    }
}

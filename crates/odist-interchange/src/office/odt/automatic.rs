use crate::office::xml::{Attribute, Xml};
use std::collections::HashMap;

#[derive(Default)]
pub struct Automatic {
    pub styles: Xml,
    known: HashMap<String, String>,
    counts: HashMap<&'static str, usize>,
}

impl Automatic {
    pub fn name(
        &mut self,
        family: &'static str,
        attributes: &[Attribute],
        properties: &Xml,
    ) -> String {
        let mut key = format!("{family}|{}|", properties.as_str());
        for (name, value) in attributes {
            key += &format!("{name}={value}|");
        }
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let count = self.counts.entry(family).or_default();
        *count += 1;
        let prefix = match family {
            "paragraph" => "P",
            "text" => "T",
            "graphic" => "fr",
            "section" => "Sect",
            "table" => "Table",
            "table-column" => "Column",
            "table-row" => "Row",
            _ => "Cell",
        };
        let name = format!("{prefix}{count}");
        let mut all: Vec<Attribute> = vec![("style:name", &name), ("style:family", &family)];
        all.extend(attributes.iter().copied());
        self.styles
            .within("style:style", &all, |xml| xml.add(properties));
        self.known.insert(key, name.clone());
        name
    }
}

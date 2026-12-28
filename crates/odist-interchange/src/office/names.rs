use odist_core::style::{BoxStyleRef, Styles};
use odist_core::{CharacterStyleRef, StyleRef};
use std::collections::{HashMap, HashSet};

pub struct KnownNames {
    pub paragraph: fn(StyleRef) -> Option<(String, String)>,
    pub character: fn(CharacterStyleRef) -> Option<(String, String)>,
    pub reserved: &'static [&'static str],
}

pub struct StyleNames {
    paragraphs: HashMap<StyleRef, String>,
    characters: HashMap<CharacterStyleRef, String>,
    boxes: HashMap<BoxStyleRef, String>,
    shown: HashMap<String, String>,
}

struct Taken {
    shown: HashSet<String>,
    ids: usize,
}

impl Taken {
    fn free(&mut self, wanted: &str) -> String {
        let wanted = wanted.replace([',', ';'], " ");
        let mut name = wanted.clone();
        let mut number = 2;
        while !self.shown.insert(name.to_lowercase()) {
            name = format!("{wanted} {number}");
            number += 1;
        }
        name
    }

    fn id(&mut self) -> String {
        self.ids += 1;
        format!("Odist{}", self.ids)
    }
}

impl StyleNames {
    pub fn of(styles: &Styles, known: &KnownNames) -> Self {
        let mut taken = Taken {
            shown: HashSet::new(),
            ids: 0,
        };
        for name in known.reserved {
            taken.shown.insert((*name).to_owned());
        }
        let mut names = Self {
            paragraphs: HashMap::new(),
            characters: HashMap::new(),
            boxes: HashMap::new(),
            shown: HashMap::new(),
        };
        let paragraphs: Vec<_> = styles.paragraphs.keys().collect();
        let characters: Vec<_> = styles.characters.keys().collect();
        for style in &paragraphs {
            if let Some((id, name)) = (known.paragraph)(*style) {
                taken.shown.insert(name.to_lowercase());
                names.shown.insert(id.clone(), name);
                names.paragraphs.insert(*style, id);
            }
        }
        for style in &characters {
            if let Some((id, name)) = (known.character)(*style) {
                taken.shown.insert(name.to_lowercase());
                names.shown.insert(id.clone(), name);
                names.characters.insert(*style, id);
            }
        }
        for style in paragraphs {
            if let Some(name) = styles.paragraphs.name(style)
                && !names.paragraphs.contains_key(&style)
            {
                let id = taken.id();
                names.shown.insert(id.clone(), taken.free(&name));
                names.paragraphs.insert(style, id);
            }
        }
        for style in characters {
            if let Some(name) = styles.characters.name(style)
                && !names.characters.contains_key(&style)
            {
                let id = taken.id();
                names.shown.insert(id.clone(), taken.free(&name));
                names.characters.insert(style, id);
            }
        }
        for style in styles.boxes.keys() {
            if let Some(name) = styles.boxes.name(style) {
                let id = taken.id();
                let name = taken.free(&format!("Box {name}"));
                names.shown.insert(id.clone(), name);
                names.boxes.insert(style, id);
            }
        }
        names
    }

    pub fn paragraph(&self, style: StyleRef) -> Option<&str> {
        self.paragraphs.get(&style).map(String::as_str)
    }

    pub fn character(&self, style: CharacterStyleRef) -> Option<&str> {
        self.characters.get(&style).map(String::as_str)
    }

    pub fn boxed(&self, style: BoxStyleRef) -> Option<&str> {
        self.boxes.get(&style).map(String::as_str)
    }

    pub fn all_boxes(&self) -> Vec<&str> {
        let mut boxes: Vec<&str> = self.boxes.values().map(String::as_str).collect();
        boxes.sort_by_key(|id| (id.len(), *id));
        boxes
    }

    pub fn shown_name(&self, id: &str) -> &str {
        self.shown.get(id).map_or("", String::as_str)
    }
}

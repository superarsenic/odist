use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryLines {
    sections: HashMap<String, usize>,
    entries: HashMap<(String, String), usize>,
}

#[derive(Default)]
struct Scanner {
    awaits_name: Vec<bool>,
    section: String,
    found: EntryLines,
}

impl EntryLines {
    pub fn of_valid_json(text: &str) -> Self {
        let mut scanner = Scanner::default();
        let mut line = 1;
        let mut rest = text;
        while let Some(character) = rest.chars().next() {
            let length = match character {
                '"' => {
                    let length = string_length(rest);
                    scanner.string(&rest[..length], line);
                    length
                }
                _ => {
                    scanner.symbol(character);
                    character.len_utf8()
                }
            };
            line += usize::from(character == '\n');
            rest = &rest[length..];
        }
        scanner.found
    }

    pub fn section(&self, section: &str) -> usize {
        self.sections.get(section).copied().unwrap_or(1)
    }

    pub fn entry(&self, section: &str, entry: &str) -> usize {
        self.entries
            .get(&(section.to_owned(), entry.to_owned()))
            .copied()
            .unwrap_or_else(|| self.section(section))
    }
}

impl Scanner {
    fn symbol(&mut self, symbol: char) {
        match symbol {
            '{' | '[' => self.awaits_name.push(symbol == '{'),
            '}' | ']' => {
                self.awaits_name.pop();
            }
            ':' => self.set_awaits_name(false),
            ',' => self.set_awaits_name(true),
            _ => {}
        }
    }

    fn set_awaits_name(&mut self, awaits_name: bool) {
        if let Some(innermost) = self.awaits_name.last_mut() {
            *innermost = awaits_name;
        }
    }

    fn string(&mut self, quoted: &str, line: usize) {
        if self.awaits_name.last() != Some(&true) {
            return;
        }
        let Ok(name) = serde_json::from_str::<String>(quoted) else {
            return;
        };
        match self.awaits_name.len() {
            1 => {
                self.section.clone_from(&name);
                self.found.sections.insert(name, line);
            }
            2 => {
                let entry = (self.section.clone(), name);
                self.found.entries.insert(entry, line);
            }
            _ => {}
        }
    }
}

fn string_length(text: &str) -> usize {
    let mut is_escaped = false;
    for (index, character) in text.char_indices().skip(1) {
        match character {
            '"' if !is_escaped => return index + 1,
            _ => is_escaped = character == '\\' && !is_escaped,
        }
    }
    text.len()
}

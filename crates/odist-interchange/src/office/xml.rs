use std::fmt::{Display, Write as _};

const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

pub type Attribute<'a> = (&'a str, &'a dyn Display);

#[derive(Default)]
pub struct Xml(String);

impl Xml {
    pub fn document(tag: &str, attributes: &[Attribute], content: impl FnOnce(&mut Self)) -> Self {
        let mut xml = Self(DECLARATION.to_owned());
        xml.within(tag, attributes, content);
        xml
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0.into_bytes()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn open(&mut self, tag: &str, attributes: &[Attribute]) {
        self.start(tag, attributes);
        self.0 += ">";
    }

    pub fn close(&mut self, tag: &str) {
        let _ = write!(self.0, "</{tag}>");
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn add(&mut self, other: &Self) {
        self.0 += &other.0;
    }

    pub fn leaf(&mut self, tag: &str, attributes: &[Attribute]) {
        self.start(tag, attributes);
        self.0 += "/>";
    }

    pub fn within(&mut self, tag: &str, attributes: &[Attribute], content: impl FnOnce(&mut Self)) {
        self.open(tag, attributes);
        content(self);
        self.close(tag);
    }

    pub fn within_if_any(&mut self, tag: &str, content: impl FnOnce(&mut Self)) {
        let mut inside = Self::default();
        content(&mut inside);
        if !inside.is_empty() {
            self.within(tag, &[], |xml| xml.add(&inside));
        }
    }

    pub fn text(&mut self, text: &str) {
        for letter in text.chars() {
            self.letter(letter);
        }
    }

    fn start(&mut self, tag: &str, attributes: &[Attribute]) {
        let _ = write!(self.0, "<{tag}");
        for (name, value) in attributes {
            let _ = write!(self.0, " {name}=\"");
            for letter in value.to_string().chars() {
                match letter {
                    '\t' | '\n' | '\r' => self.0.push(' '),
                    letter => self.letter(letter),
                }
            }
            self.0.push('"');
        }
    }

    fn letter(&mut self, letter: char) {
        match letter {
            '&' => self.0 += "&amp;",
            '<' => self.0 += "&lt;",
            '>' => self.0 += "&gt;",
            '"' => self.0 += "&quot;",
            letter if is_allowed(letter) => self.0.push(letter),
            _ => {}
        }
    }
}

pub fn is_allowed(letter: char) -> bool {
    matches!(letter, '\t' | '\n' | ' '..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

#[cfg(test)]
mod tests {
    use super::Xml;

    #[test]
    fn text_and_attributes_are_escaped_and_forbidden_letters_left_out() {
        let mut xml = Xml::default();
        xml.within("a", &[("b", &"<\"\n&"), ("c", &5)], |xml| {
            xml.text("1 < 2 & \u{1}\u{FFFF}\r3");
            xml.within_if_any("empty", |_| {});
            xml.within_if_any("full", |xml| xml.leaf("d", &[]));
        });
        let written = String::from_utf8(xml.into_bytes()).unwrap();
        assert_eq!(
            written,
            "<a b=\"&lt;&quot; &amp;\" c=\"5\">1 &lt; 2 &amp; 3<full><d/></full></a>"
        );
    }
}

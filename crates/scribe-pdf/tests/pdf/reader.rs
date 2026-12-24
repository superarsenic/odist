use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    Word(String),
    Bytes(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub text: String,
    pub font: String,
    pub size: f32,
    pub matrix: [f32; 6],
    pub is_named: bool,
}

pub struct Reader {
    objects: BTreeMap<usize, Vec<u8>>,
    trailer: String,
}

impl Reader {
    pub fn new(file: &[u8]) -> Self {
        assert!(file.starts_with(b"%PDF-1.7"));
        assert!(file.ends_with(b"%%EOF"));
        let end = lossy(&file[file.len() - 60..]);
        let table: usize = after(&end, "startxref")
            .trim()
            .split('\n')
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let mut tables = vec![table];
        let (mut places, trailer) = section(file, table);
        let mut earlier = trailer.clone();
        while earlier.contains("/Prev ") {
            let table = number_after(&earlier, "/Prev ") as usize;
            let (older, older_trailer) = section(file, table);
            for (id, place) in older {
                places.entry(id).or_insert(place);
            }
            tables.push(table);
            earlier = older_trailer;
        }
        let objects = places
            .iter()
            .map(|(&id, &place)| {
                let start = format!("{id} 0 obj");
                assert!(file[place..].starts_with(start.as_bytes()), "object {id}");
                let nexts = places.values().chain(&tables);
                let end = nexts.copied().filter(|&next| next > place).min().unwrap();
                (id, file[place + start.len()..end].to_vec())
            })
            .collect();
        Self { objects, trailer }
    }

    pub fn dictionaries(&self) -> impl Iterator<Item = String> + '_ {
        self.objects.values().map(|object| dictionary(object))
    }

    pub fn with(&self, wanted: &str) -> Vec<String> {
        self.dictionaries()
            .filter(|object| object.contains(wanted))
            .collect()
    }

    pub fn trailer(&self) -> &str {
        &self.trailer
    }

    pub fn object(&self, id: usize) -> String {
        dictionary(&self.objects[&id])
    }

    pub fn stream(&self, id: usize) -> Vec<u8> {
        let object = &self.objects[&id];
        let length: usize = number_after(&dictionary(object), "/Length ") as usize;
        let start = find(object, b"stream\n").unwrap() + b"stream\n".len();
        object[start..start + length].to_vec()
    }

    pub fn pages(&self) -> Vec<usize> {
        let tree = self.with("/Type/Pages").pop().unwrap();
        references(between(&tree, "/Kids[", "]"))
    }

    pub fn content(&self, page: usize) -> Vec<Token> {
        let page = self.object(self.pages()[page]);
        tokens(&self.stream(reference_after(&page, "/Contents ").unwrap()))
    }

    pub fn operators(&self, page: usize) -> String {
        let words: Vec<String> = self
            .content(page)
            .into_iter()
            .map(|token| match token {
                Token::Word(word) => word,
                Token::Bytes(_) => "()".to_owned(),
            })
            .collect();
        words.join(" ")
    }

    pub fn resources(&self, page: usize) -> String {
        let page = self.object(self.pages()[page]);
        reference_after(&page, "/Resources ").map_or(page, |id| self.object(id))
    }

    fn fonts(&self, page: usize) -> HashMap<String, ReadFont> {
        let resources = self.resources(page);
        let listed = if let Some(id) = reference_after(&resources, "/Font ") {
            self.object(id)
        } else if resources.contains("/Font<<") {
            between(&resources, "/Font<<", ">>").to_owned()
        } else {
            return HashMap::new();
        };
        listed
            .split('/')
            .filter_map(|entry| {
                let (name, rest) = entry.split_once(' ')?;
                let id: usize = rest.split(' ').next()?.parse().ok()?;
                let font = self.object(id);
                let map = self.stream(reference_after(&font, "/ToUnicode ")?);
                let is_simple = font.contains("/Subtype/Type3");
                let key = if is_simple { "/Name/" } else { "/BaseFont/" };
                Some((
                    format!("/{name}"),
                    ReadFont {
                        name: after(&font, key).split(['/', '\n']).next()?.to_owned(),
                        code_length: if is_simple { 1 } else { 2 },
                        texts: meanings(&map),
                    },
                ))
            })
            .collect()
    }

    pub fn shown(&self, page: usize) -> Vec<Shown> {
        let fonts = self.fonts(page);
        let mut shown: Vec<Shown> = Vec::new();
        let mut recent: Vec<Token> = Vec::new();
        let mut font = None;
        let mut size = 0.0;
        let mut matrix = [0.0; 6];
        let mut named: Option<(usize, String)> = None;
        let mut open: Vec<bool> = Vec::new();
        for token in self.content(page) {
            let Token::Word(word) = &token else {
                recent.push(token);
                continue;
            };
            match word.as_str() {
                "Tf" => {
                    size = number(&recent[recent.len() - 1]);
                    font = fonts.get(word_of(&recent[recent.len() - 2]));
                }
                "Tm" => {
                    let numbers = &recent[recent.len() - 6..];
                    matrix = std::array::from_fn(|index| number(&numbers[index]));
                }
                "BDC" | "BMC" => {
                    let place = recent
                        .iter()
                        .position(|token| *token == Token::Word("/ActualText".to_owned()));
                    let text = place.and_then(|place| match &recent[place + 1] {
                        Token::Bytes(bytes) => Some(text_string(bytes)),
                        Token::Word(_) => None,
                    });
                    open.push(text.is_some());
                    if let Some(text) = text {
                        named = Some((shown.len(), text));
                    }
                }
                "EMC" => {
                    if open.pop().unwrap() {
                        let (from, text) = named.take().unwrap();
                        let mut first = shown[from].clone();
                        first.text = text;
                        first.is_named = true;
                        shown.truncate(from);
                        shown.push(first);
                    }
                }
                "TJ" | "Tj" => {
                    let font = font.unwrap();
                    for token in &recent {
                        let Token::Bytes(codes) = token else {
                            continue;
                        };
                        for code in codes.chunks(font.code_length) {
                            shown.push(Shown {
                                text: font.texts.get(code).cloned().unwrap_or_default(),
                                font: font.name.clone(),
                                size,
                                matrix,
                                is_named: false,
                            });
                        }
                    }
                }
                _ => {
                    recent.push(token);
                    continue;
                }
            }
            recent.clear();
        }
        shown
    }

    pub fn text(&self, page: usize) -> String {
        self.shown(page).into_iter().map(|part| part.text).collect()
    }
}

fn section(file: &[u8], table: usize) -> (BTreeMap<usize, usize>, String) {
    let listing = lossy(&file[table..]);
    let mut lines = listing.lines();
    assert_eq!(lines.next(), Some("xref"));
    let (first, count) = lines.next().unwrap().split_once(' ').unwrap();
    let first: usize = first.parse().unwrap();
    let places = lines
        .take(count.trim().parse().unwrap())
        .enumerate()
        .filter(|(_, line)| line.contains(" n"))
        .map(|(index, line)| (first + index, line[..10].parse().unwrap()))
        .collect();
    let trailer = between(&listing, "trailer", "startxref").to_owned();
    (places, trailer)
}

struct ReadFont {
    name: String,
    code_length: usize,
    texts: HashMap<Vec<u8>, String>,
}

pub fn lossy(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| char::from(byte)).collect()
}

pub fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    after(text, start).split(end).next().unwrap()
}

pub fn after<'a>(text: &'a str, start: &str) -> &'a str {
    text.split_once(start)
        .unwrap_or_else(|| panic!("{start} is not in {text}"))
        .1
}

pub fn reference_after(text: &str, key: &str) -> Option<usize> {
    text.split_once(key)?.1.split(' ').next()?.parse().ok()
}

pub fn number_after(text: &str, key: &str) -> f32 {
    let rest = after(text, key);
    let end = rest.find(|c: char| !"-.0123456789".contains(c));
    rest[..end.unwrap_or(rest.len())].parse().unwrap()
}

fn references(text: &str) -> Vec<usize> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words
        .chunks(3)
        .map(|parts| parts[0].parse().unwrap())
        .collect()
}

fn dictionary(object: &[u8]) -> String {
    let end = find(object, b"stream\n").or_else(|| find(object, b"endobj"));
    lossy(&object[..end.unwrap()])
}

fn find(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .position(|window| window == wanted)
}

fn word_of(token: &Token) -> &str {
    match token {
        Token::Word(word) => word,
        Token::Bytes(_) => panic!("a word was expected"),
    }
}

fn number(token: &Token) -> f32 {
    word_of(token).parse().unwrap()
}

fn text_string(bytes: &[u8]) -> String {
    match bytes.strip_prefix(&[0xFE, 0xFF]) {
        Some(units) => utf16(units),
        None => lossy(bytes),
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16(&units).unwrap()
}

fn meanings(map: &[u8]) -> HashMap<Vec<u8>, String> {
    let mut texts = HashMap::new();
    let mut listed = Vec::new();
    for token in tokens(map) {
        match token {
            Token::Bytes(bytes) => listed.push(bytes),
            Token::Word(word) if word == "endbfchar" => {
                for pair in listed.chunks(2) {
                    texts.insert(pair[0].clone(), utf16(&pair[1]));
                }
                listed.clear();
            }
            Token::Word(word) => {
                assert_ne!(word, "beginbfrange");
                listed.clear();
            }
        }
    }
    texts
}

pub fn tokens(content: &[u8]) -> Vec<Token> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < content.len() {
        match content[at] {
            b'(' => {
                let (bytes, end) = literal(content, at + 1);
                found.push(Token::Bytes(bytes));
                at = end;
            }
            b'<' if content.get(at + 1) == Some(&b'<') => at += 2,
            b'<' => {
                let end = at + find(&content[at..], b">").unwrap();
                found.push(Token::Bytes(hexadecimal(&content[at + 1..end])));
                at = end + 1;
            }
            b'>' | b'[' | b']' | b' ' | b'\n' | b'\r' => at += 1,
            _ => {
                let rest = &content[at + 1..];
                let length = rest
                    .iter()
                    .position(|byte| b" \n\r()<>[]/".contains(byte))
                    .unwrap_or(rest.len());
                found.push(Token::Word(lossy(&content[at..=at + length])));
                at += length + 1;
            }
        }
    }
    found
}

fn hexadecimal(digits: &[u8]) -> Vec<u8> {
    let digits = lossy(digits);
    (0..digits.len() / 2)
        .map(|index| u8::from_str_radix(&digits[2 * index..2 * index + 2], 16).unwrap())
        .collect()
}

fn literal(content: &[u8], mut at: usize) -> (Vec<u8>, usize) {
    let mut bytes = Vec::new();
    let mut depth = 0;
    loop {
        match content[at] {
            b')' if depth == 0 => return (bytes, at + 1),
            b'\\' => {
                at += 1;
                match content[at] {
                    b'n' => bytes.push(b'\n'),
                    b'r' => bytes.push(b'\r'),
                    b't' => bytes.push(b'\t'),
                    b'b' => bytes.push(8),
                    b'f' => bytes.push(12),
                    b'0'..=b'7' => {
                        let code = lossy(&content[at..at + 3]);
                        bytes.push(u8::from_str_radix(&code, 8).unwrap());
                        at += 2;
                    }
                    other => bytes.push(other),
                }
            }
            other => {
                depth += i32::from(other == b'(') - i32::from(other == b')');
                bytes.push(other);
            }
        }
        at += 1;
    }
}

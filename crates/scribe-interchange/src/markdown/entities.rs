const LONGEST_ENTITY: usize = 12;
const REPLACEMENT: char = '\u{FFFD}';

const ENTITIES: [(&str, char); 44] = [
    ("amp", '&'),
    ("lt", '<'),
    ("gt", '>'),
    ("quot", '"'),
    ("apos", '\''),
    ("nbsp", '\u{A0}'),
    ("ensp", '\u{2002}'),
    ("emsp", '\u{2003}'),
    ("thinsp", '\u{2009}'),
    ("shy", '\u{AD}'),
    ("ndash", '–'),
    ("mdash", '—'),
    ("lsquo", '‘'),
    ("rsquo", '’'),
    ("sbquo", '‚'),
    ("ldquo", '“'),
    ("rdquo", '”'),
    ("bdquo", '„'),
    ("laquo", '«'),
    ("raquo", '»'),
    ("hellip", '…'),
    ("bull", '•'),
    ("middot", '·'),
    ("copy", '©'),
    ("reg", '®'),
    ("trade", '™'),
    ("deg", '°'),
    ("times", '×'),
    ("divide", '÷'),
    ("plusmn", '±'),
    ("frac12", '½'),
    ("frac14", '¼'),
    ("frac34", '¾'),
    ("euro", '€'),
    ("pound", '£'),
    ("yen", '¥'),
    ("cent", '¢'),
    ("sect", '§'),
    ("para", '¶'),
    ("dagger", '†'),
    ("larr", '←'),
    ("rarr", '→'),
    ("uarr", '↑'),
    ("darr", '↓'),
];

pub fn with_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let end = after
            .bytes()
            .take(LONGEST_ENTITY)
            .position(|byte| byte == b';');
        let name = end.and_then(|end| after.get(..end));
        match name.and_then(|name| Some((character_of(name)?, after.get(name.len() + 1..)?))) {
            Some((character, following)) => {
                out.push(character);
                rest = following;
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn character_of(name: &str) -> Option<char> {
    let Some(digits) = name.strip_prefix('#') else {
        let mut known = ENTITIES.iter();
        return known
            .find(|(known, _)| *known == name)
            .map(|(_, text)| *text);
    };
    let number = match digits.strip_prefix(['x', 'X']) {
        Some(digits) => u32::from_str_radix(digits, 16),
        None => digits.parse(),
    };
    let character = number.ok().and_then(char::from_u32);
    Some(
        character
            .filter(|letter| *letter != '\0')
            .unwrap_or(REPLACEMENT),
    )
}

#[cfg(test)]
mod tests {
    use super::with_entities;

    #[test]
    fn entities_become_their_character_and_others_stay() {
        assert_eq!(with_entities("a &amp; b&mdash;&#65;&#x42;"), "a & b—AB");
        assert_eq!(
            with_entities("&#0;&#xD800;&#x;"),
            "\u{FFFD}\u{FFFD}\u{FFFD}"
        );
        assert_eq!(
            with_entities("&unknown; & é&; &amp"),
            "&unknown; & é&; &amp"
        );
    }
}

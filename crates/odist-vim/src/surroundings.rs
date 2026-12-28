use odist_core::Look;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Surrounding {
    Text { before: String, after: String },
    Look(Look),
}

pub fn surrounding_of(sign: char) -> Option<Surrounding> {
    let text = |before: &str, after: &str| Surrounding::Text {
        before: before.to_owned(),
        after: after.to_owned(),
    };
    Some(match sign {
        '(' => text("( ", " )"),
        ')' | 'b' => text("(", ")"),
        '[' => text("[ ", " ]"),
        ']' => text("[", "]"),
        '{' => text("{ ", " }"),
        '}' | 'B' => text("{", "}"),
        '<' | '>' => text("<", ">"),
        'q' => text("\u{201C}", "\u{201D}"),
        'Q' => text("\u{2018}", "\u{2019}"),
        '*' => Surrounding::Look(Look::BOLD),
        '/' => Surrounding::Look(Look::ITALIC),
        '_' => Surrounding::Look(Look::UNDERLINE),
        '~' => Surrounding::Look(Look::STRIKETHROUGH),
        _ if sign.is_ascii_punctuation() => {
            let sign = sign.to_string();
            text(&sign, &sign)
        }
        _ => return None,
    })
}

pub const fn removes_spaces(sign: char) -> bool {
    matches!(sign, '(' | '[' | '{')
}

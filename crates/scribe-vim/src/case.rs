use crate::command::Operator;

pub fn changed(character: char, operator: Operator) -> char {
    match operator {
        Operator::LowerCase => lower(character),
        Operator::UpperCase => upper(character),
        Operator::SwitchCase => switched(character),
        _ => character,
    }
}

fn lower(character: char) -> char {
    only(character.to_lowercase()).unwrap_or(character)
}

fn upper(character: char) -> char {
    only(character.to_uppercase()).unwrap_or(character)
}

fn switched(character: char) -> char {
    let upper = upper(character);
    if upper == character {
        lower(character)
    } else {
        upper
    }
}

fn only(mut characters: impl Iterator<Item = char>) -> Option<char> {
    let first = characters.next()?;
    characters.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::changed;
    use crate::command::Operator::{LowerCase, SwitchCase, UpperCase};

    #[test]
    fn a_letter_changes_only_to_a_single_letter() {
        let changed = |text: &str, operator| {
            let letters = text.chars().map(|letter| changed(letter, operator));
            letters.collect::<String>()
        };
        assert_eq!(changed("aЖß1", UpperCase), "AЖß1");
        assert_eq!(changed("AЖİ", LowerCase), "aжİ");
        assert_eq!(changed("aЖß", SwitchCase), "Aжß");
    }
}

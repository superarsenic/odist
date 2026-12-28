use crate::command::{Operator, is_register_name};
use odist_core::LINE_BREAK;

const LARGEST_PARAGRAPH_NUMBER: usize = 999_999_999;
const OPTIONS: [(&str, &str); 4] = [
    ("number", "nu"),
    ("relativenumber", "rnu"),
    ("ignorecase", "ic"),
    (crate::motions::DISPLAY_LINES_OPTION, "dl"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    Paragraph(usize),
    CurrentLine,
    LastLine,
    SelectionStart,
    SelectionEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddressRange {
    pub first: Address,
    pub last: Address,
}

const HERE: AddressRange = AddressRange {
    first: Address::CurrentLine,
    last: Address::CurrentLine,
};
const EVERYWHERE: AddressRange = AddressRange {
    first: Address::Paragraph(1),
    last: Address::LastLine,
};

impl AddressRange {
    fn in_paragraph(self, number: usize) -> Self {
        let whole = Address::Paragraph(number);
        let put = |address| match address {
            Address::CurrentLine => whole,
            _ => address,
        };
        Self {
            first: put(self.first),
            last: put(self.last),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Global {
    pub range: AddressRange,
    pub pattern: String,
    pub is_inverted: bool,
    pub command: Box<ExCommand>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Substitution {
    pub pattern: String,
    pub replacement: String,
    pub every_match: bool,
    pub match_case: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionChange {
    Show,
    Toggle,
    Set(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionRequest {
    pub written: String,
    pub name: Option<&'static str>,
    pub change: OptionChange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExCommand {
    Nothing,
    GoTo(Address),
    Substitute(AddressRange, Substitution),
    Operate(AddressRange, Operator, Option<char>),
    Normal(Option<AddressRange>, String, bool),
    ForEach(Global),
    ClearHighlight,
    Save,
    Close,
    SaveAndClose,
    Quit,
    Run(&'static str),
    RunNamed(String),
    OpenChapter(String),
    ShowOptions,
    ChangeOptions(Vec<OptionRequest>),
}

impl ExCommand {
    #[must_use]
    pub fn in_paragraph(&self, number: usize) -> Self {
        match self.clone() {
            Self::Substitute(range, substitution) => {
                Self::Substitute(range.in_paragraph(number), substitution)
            }
            Self::Operate(range, operator, register) => {
                Self::Operate(range.in_paragraph(number), operator, register)
            }
            other => other,
        }
    }
}

pub fn option_names() -> impl Iterator<Item = &'static str> {
    OPTIONS.iter().map(|(name, _)| *name)
}

pub fn parse_ex(line: &str) -> Result<ExCommand, String> {
    let command = trimmed(line);
    if command.is_empty() {
        return Ok(ExCommand::Nothing);
    }
    let (range, rest) = split_range(line.trim_start_matches(is_blank));
    if let Some(delimiter) = substitution_delimiter(rest) {
        let substitution = parse_substitution(&rest[2..], delimiter)?;
        return Ok(ExCommand::Substitute(range.unwrap_or(HERE), substitution));
    }
    if let Some((is_inverted, arguments)) = after_global(rest) {
        return parse_global(range.unwrap_or(EVERYWHERE), is_inverted, arguments);
    }
    if let Some(command) = parse_line_command(range, rest) {
        return Ok(command);
    }
    if let Some(range) = range.filter(|_| trimmed(rest).is_empty()) {
        return Ok(ExCommand::GoTo(range.last));
    }
    Ok(match command {
        "noh" | "nohl" | "nohlsearch" => ExCommand::ClearHighlight,
        "w" => ExCommand::Save,
        "q" | "q!" => ExCommand::Close,
        "wq" | "x" => ExCommand::SaveAndClose,
        "qa" | "qa!" | "qall" => ExCommand::Quit,
        "vs" | "vsp" | "vsplit" => ExCommand::Run("view.split.right"),
        "sp" | "split" => ExCommand::Run("view.split.down"),
        "on" | "only" => ExCommand::Run("view.split.only"),
        "clo" | "close" => ExCommand::Run("view.split.close"),
        _ => {
            let (name, argument) = command.split_once(is_blank).unwrap_or((command, ""));
            let argument = trimmed(argument);
            match name {
                "e" | "e!" | "edit" => ExCommand::OpenChapter(argument.to_owned()),
                "se" | "set" if argument.is_empty() => ExCommand::ShowOptions,
                "se" | "set" => ExCommand::ChangeOptions(option_requests(argument)),
                "cmd" if !argument.is_empty() => ExCommand::RunNamed(argument.to_owned()),
                _ => return Err(format!("Not an editor command: {command}")),
            }
        }
    })
}

fn is_blank(character: char) -> bool {
    matches!(character, ' ' | '\t')
}

fn trimmed(text: &str) -> &str {
    text.trim_matches(is_blank)
}

fn split_range(command: &str) -> (Option<AddressRange>, &str) {
    if let Some(rest) = command.strip_prefix('%') {
        let whole = AddressRange {
            first: Address::Paragraph(1),
            last: Address::LastLine,
        };
        return (Some(whole), rest);
    }
    let Some((first, rest)) = split_address(command) else {
        return (None, command);
    };
    let further = rest.strip_prefix(',').and_then(split_address);
    let (last, rest) = further.unwrap_or((first, rest));
    (Some(AddressRange { first, last }), rest)
}

fn split_address(command: &str) -> Option<(Address, &str)> {
    let signs = [
        ("'<", Address::SelectionStart),
        ("'>", Address::SelectionEnd),
        (".", Address::CurrentLine),
        ("$", Address::LastLine),
    ];
    for (sign, address) in signs {
        if let Some(rest) = command.strip_prefix(sign) {
            return Some((address, rest));
        }
    }
    let rest = command.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = command
        .strip_suffix(rest)
        .filter(|digits| !digits.is_empty())?;
    let number = digits
        .parse()
        .map_or(LARGEST_PARAGRAPH_NUMBER, |number: usize| {
            number.min(LARGEST_PARAGRAPH_NUMBER)
        });
    Some((Address::Paragraph(number), rest))
}

fn substitution_delimiter(command: &str) -> Option<char> {
    command
        .strip_prefix('s')?
        .chars()
        .next()
        .filter(|sign| is_delimiter(*sign))
}

fn is_delimiter(sign: char) -> bool {
    sign.is_ascii_punctuation() && !['\\', '"'].contains(&sign)
}

fn after_global(command: &str) -> Option<(bool, &str)> {
    let names = [
        ("global!", true),
        ("global", false),
        ("vglobal", true),
        ("g!", true),
        ("g", false),
        ("v", true),
    ];
    names.into_iter().find_map(|(name, is_inverted)| {
        let rest = command.strip_prefix(name)?;
        is_delimiter(rest.chars().next()?).then_some((is_inverted, rest))
    })
}

fn parse_global(
    range: AddressRange,
    is_inverted: bool,
    arguments: &str,
) -> Result<ExCommand, String> {
    let mut rest = arguments.chars();
    let delimiter = rest.next().unwrap_or('/');
    let (pattern, command) = split_part(rest.as_str(), delimiter);
    let command = match parse_ex(command)? {
        ExCommand::Nothing => return Err("What to do is missing after the pattern".to_owned()),
        ExCommand::ForEach(_) => return Err("One :g can't run another".to_owned()),
        command => Box::new(command),
    };
    Ok(ExCommand::ForEach(Global {
        range,
        pattern: pattern.to_owned(),
        is_inverted,
        command,
    }))
}

fn parse_line_command(range: Option<AddressRange>, command: &str) -> Option<ExCommand> {
    let command = command.trim_start_matches(is_blank);
    let (name, argument) = command.split_once(is_blank).unwrap_or((command, ""));
    if matches!(name, "norm" | "normal" | "norm!" | "normal!") {
        return Some(ExCommand::Normal(
            range,
            argument.to_owned(),
            !name.ends_with('!'),
        ));
    }
    let operator = match name {
        "d" | "delete" => Operator::Delete,
        "y" | "yank" => Operator::Yank,
        ">" => Operator::Indent,
        "<" => Operator::Outdent,
        _ => return None,
    };
    let mut register = trimmed(argument).chars();
    let named = register.next();
    let is_right = register.next().is_none() && named.is_none_or(is_register_name);
    is_right.then(|| ExCommand::Operate(range.unwrap_or(HERE), operator, named))
}

fn parse_substitution(arguments: &str, delimiter: char) -> Result<Substitution, String> {
    let (pattern, rest) = split_part(arguments, delimiter);
    let (replacement, flags) = split_part(rest, delimiter);
    let mut substitution = Substitution {
        pattern: pattern.to_owned(),
        replacement: replacement_template(replacement)?,
        every_match: false,
        match_case: None,
    };
    for flag in flags.chars() {
        match flag {
            'g' => substitution.every_match = true,
            'i' => substitution.match_case = Some(false),
            'I' => substitution.match_case = Some(true),
            ' ' => {}
            _ => return Err(format!("Flag not supported: {flag}")),
        }
    }
    Ok(substitution)
}

fn split_part(text: &str, delimiter: char) -> (&str, &str) {
    let mut is_escaped = false;
    for (at, character) in text.char_indices() {
        if is_escaped {
            is_escaped = false;
        } else if character == delimiter {
            return (&text[..at], &text[at + delimiter.len_utf8()..]);
        } else {
            is_escaped = character == '\\';
        }
    }
    (text, "")
}

fn replacement_template(replacement: &str) -> Result<String, String> {
    let mut template = String::new();
    let mut characters = replacement.chars();
    while let Some(character) = characters.next() {
        if character == '&' {
            template.push_str("$0");
            continue;
        }
        let escaped = (character == '\\').then(|| characters.next()).flatten();
        match escaped {
            None => push_literal(&mut template, character),
            Some(digit) if digit.is_ascii_digit() => {
                template.push('$');
                template.push(digit);
            }
            Some('n' | 'r') => template.push(LINE_BREAK),
            Some('t') => template.push('\t'),
            Some(letter) if letter.is_ascii_alphabetic() => {
                return Err(format!("Not supported in a replacement: \\{letter}"));
            }
            Some(sign) => push_literal(&mut template, sign),
        }
    }
    Ok(template)
}

fn push_literal(expression: &mut String, character: char) {
    if character.is_ascii_punctuation() || character.is_ascii_digit() {
        expression.push('\\');
    }
    expression.push(character);
}

fn option_requests(options: &str) -> Vec<OptionRequest> {
    options
        .split(is_blank)
        .filter(|written| !written.is_empty())
        .map(option_request)
        .collect()
}

fn option_request(written: &str) -> OptionRequest {
    let find = |wanted: &str| {
        OPTIONS
            .iter()
            .find(|(name, brief)| *name == wanted || *brief == wanted)
            .map(|(name, _)| *name)
    };
    let (word, asked) = if let Some(word) = written.strip_suffix('?') {
        (word, Some(OptionChange::Show))
    } else if let Some(word) = written.strip_suffix('!') {
        (word, Some(OptionChange::Toggle))
    } else {
        (written, None)
    };
    let (name, change) = if let Some(name) = find(word) {
        (Some(name), OptionChange::Set(true))
    } else if let Some(word) = word.strip_prefix("inv") {
        (find(word), OptionChange::Toggle)
    } else if let Some(word) = word.strip_prefix("no") {
        (find(word), OptionChange::Set(false))
    } else {
        (None, OptionChange::Set(true))
    };
    OptionRequest {
        written: written.to_owned(),
        name,
        change: asked.unwrap_or(change),
    }
}

#[cfg(test)]
mod tests {
    use super::{Address, AddressRange, ExCommand, Substitution, parse_ex};

    fn substitution(line: &str) -> (AddressRange, Substitution) {
        match parse_ex(line) {
            Ok(ExCommand::Substitute(range, substitution)) => (range, substitution),
            other => panic!("{line}: {other:?}"),
        }
    }

    #[test]
    fn ranges_name_paragraphs_lines_and_the_selection() {
        let cases = [
            ("s/a/b/", Address::CurrentLine, Address::CurrentLine),
            ("%s/a/b/", Address::Paragraph(1), Address::LastLine),
            ("2,3s/a/b/", Address::Paragraph(2), Address::Paragraph(3)),
            (".,$s/a/b/", Address::CurrentLine, Address::LastLine),
            (
                "'<,'>s/a/b/",
                Address::SelectionStart,
                Address::SelectionEnd,
            ),
            ("7s/a/b/", Address::Paragraph(7), Address::Paragraph(7)),
        ];
        for (line, first, last) in cases {
            assert_eq!(substitution(line).0, AddressRange { first, last }, "{line}");
        }
    }

    #[test]
    fn a_range_alone_goes_to_its_last_line() {
        assert_eq!(parse_ex("3"), Ok(ExCommand::GoTo(Address::Paragraph(3))));
        assert_eq!(parse_ex(" 1,$ "), Ok(ExCommand::GoTo(Address::LastLine)));
        let far = parse_ex("99999999999999999999999");
        assert_eq!(far, Ok(ExCommand::GoTo(Address::Paragraph(999_999_999))));
    }

    #[test]
    fn the_parts_of_a_substitution_may_hold_escaped_delimiters() {
        let (_, parts) = substitution(r"s/a\/b/c\/d/gI");
        assert_eq!(parts.pattern, r"a\/b");
        assert_eq!(parts.replacement, r"c\/d");
        assert!(parts.every_match);
        assert_eq!(parts.match_case, Some(true));
        let (_, parts) = substitution("s#a/b#c");
        assert_eq!(
            (parts.pattern.as_str(), parts.replacement.as_str()),
            ("a/b", "c")
        );
        assert_eq!(substitution("s/b/ ").1.replacement, " ");
    }

    #[test]
    fn vim_replacements_become_templates() {
        let template =
            |replacement: &str| substitution(&format!("s/x/{replacement}/")).1.replacement;
        assert_eq!(template(r"[&] \& $1"), r"\[$0\] \& \$\1");
        assert_eq!(template(r"\2\n\t"), "$2\u{2028}\t");
        assert_eq!(template(r"\10"), r"$1\0");
    }

    #[test]
    fn mistakes_are_explained() {
        let error = |line| parse_ex(line).unwrap_err();
        assert_eq!(error(r"s/x/\u&/"), r"Not supported in a replacement: \u");
        assert_eq!(error("s/x/y/c"), "Flag not supported: c");
        assert_eq!(error("2,3w"), "Not an editor command: 2,3w");
        assert_eq!(error("echo"), "Not an editor command: echo");
    }
}

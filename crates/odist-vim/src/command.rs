use crate::host::ScreenPlace;
use crate::keys::{BACKSPACE, ENTER, OPERATOR, control};
use crate::registers::is_macro_name;
use crate::surroundings::surrounding_of;
use crate::words::WordKind;
use std::iter::Peekable;
use std::slice::Iter;

pub const LARGEST_COUNT: u32 = 99_999;
pub const REGISTER_PREFIX: char = '"';
pub const HALF_PAGE_DOWN: char = control('d');
pub const HALF_PAGE_UP: char = control('u');
pub const OLDER_JUMP: char = control('o');
pub const NEWER_JUMP: char = control('i');
pub const REDO: char = control('r');
pub const SELECT_CELLS: char = control('v');

pub const SURROUND: char = 's';
pub const WHOLE_LINES: char = '_';
const OBJECTS: &str = "wWspchrCt\"'`()b[]{}B<>";
const PLAYED_SIGNS: &str = "@\"+*";
const REGISTER_SIGNS: &str = "\"-_+*";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Forward,
    Backward,
}

impl Direction {
    pub const fn reversed(self) -> Self {
        match self {
            Self::Forward => Self::Backward,
            Self::Backward => Self::Forward,
        }
    }

    pub const fn is_forward(self) -> bool {
        matches!(self, Self::Forward)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Operator {
    Delete,
    Change,
    Yank,
    Indent,
    Outdent,
    ClearFormatting,
    LowerCase,
    UpperCase,
    SwitchCase,
    Surround(char),
    Run,
}

impl Operator {
    pub const fn from_key(key: char) -> Option<Self> {
        Some(match key {
            'd' => Self::Delete,
            'c' => Self::Change,
            'y' => Self::Yank,
            '>' => Self::Indent,
            '<' => Self::Outdent,
            '=' => Self::ClearFormatting,
            OPERATOR => Self::Run,
            _ => return None,
        })
    }

    pub const fn from_key_after_g(key: char) -> Option<Self> {
        Some(match key {
            'u' => Self::LowerCase,
            'U' => Self::UpperCase,
            '~' => Self::SwitchCase,
            _ => return None,
        })
    }

    pub const fn key(self) -> char {
        match self {
            Self::Delete => 'd',
            Self::Change => 'c',
            Self::Yank => 'y',
            Self::Indent => '>',
            Self::Outdent => '<',
            Self::ClearFormatting => '=',
            Self::LowerCase => 'u',
            Self::UpperCase => 'U',
            Self::SwitchCase => '~',
            Self::Surround(_) => SURROUND,
            Self::Run => WHOLE_LINES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Find {
    pub direction: Direction,
    pub till: bool,
    pub character: char,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerticalStep {
    Usual,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Character(Direction),
    Vertical(Direction, VerticalStep),
    HalfPage(Direction),
    NextLine,
    LineStart,
    LineText,
    LineEnd,
    ParagraphStart,
    ParagraphEnd,
    WordStart(Direction, WordKind),
    WordEnd(Direction, WordKind),
    Sentence(Direction),
    Paragraph(Direction),
    Column(Direction),
    FirstLine,
    LastLine,
    Find(Find),
    RepeatFind { reversed: bool },
    MatchingBracket,
    Heading(Direction),
    HeadingOfSameLevel(Direction),
    Footnote(Direction),
    UnknownWord(Direction),
    Table(Direction),
    Row(Direction),
    Cell(Direction),
    Mark { name: char, whole_line: bool },
    Screen(ScreenPlace),
    WordUnderCursor(Direction),
    SearchMatch { reversed: bool },
}

impl Motion {
    pub const fn is_jump(self) -> bool {
        matches!(
            self,
            Self::FirstLine
                | Self::LastLine
                | Self::MatchingBracket
                | Self::Paragraph(_)
                | Self::Sentence(_)
                | Self::SearchMatch { .. }
                | Self::WordUnderCursor(_)
                | Self::Screen(_)
                | Self::Mark { .. }
                | Self::Heading(_)
                | Self::HeadingOfSameLevel(_)
                | Self::Footnote(_)
                | Self::Table(_)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Insert,
    InsertAtLineText,
    Append,
    AppendAtLineEnd,
    OpenBelow,
    OpenAbove,
    DeleteCharacters(Direction),
    DeleteToLineEnd,
    ChangeToLineEnd,
    ChangeCharacters,
    ChangeLines,
    YankLines,
    Join,
    Put(Direction),
    Undo,
    Redo,
    SwitchCase,
    Repeat,
    ReplaceCharacters(char),
    Replace,
    Visual,
    VisualLine,
    VisualCells,
    CommandLine,
    Search(Direction),
    SetMark(char),
    Jump(Direction),
    RecordMacro(char),
    PlayMacro(char),
    CorrectWord,
    LearnWord,
    ScrollLineTo(ScreenPlace),
    OpenLink,
    SelectAgain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object {
    pub kind: char,
    pub around: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extent {
    Motion(Motion),
    Object(Object),
    Lines,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Move(Motion),
    Act(Action),
    Operate(Operator, Extent),
    Select(Object),
    OperateOnSelection(Operator),
    RemoveSurrounding(char),
    ChangeSurrounding(char, char),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub register: Option<char>,
    pub count: Option<u32>,
    pub verb: Verb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    NeedsMoreKeys,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Awaited {
    Command,
    Motion,
    Other,
}

type Parsed<T> = Result<T, Unfinished>;

pub fn parse_normal(keys: &[char]) -> Parsed<Command> {
    Parser::new(keys).command()
}

pub fn awaited(keys: &[char]) -> Awaited {
    Parser::new(keys).awaited()
}

pub fn parse_visual(keys: &[char]) -> Parsed<Command> {
    Parser::new(keys).visual_command()
}

pub fn is_register_name(name: char) -> bool {
    name.is_ascii_alphanumeric() || REGISTER_SIGNS.contains(name)
}

pub fn is_mark_name(name: char) -> bool {
    name.is_ascii_lowercase()
}

pub fn is_control_motion(key: char) -> bool {
    matches!(key, ENTER | BACKSPACE | HALF_PAGE_DOWN | HALF_PAGE_UP)
}

pub fn is_control_action(key: char) -> bool {
    matches!(key, REDO | SELECT_CELLS | OLDER_JUMP | NEWER_JUMP)
}

struct Parser<'k> {
    keys: Peekable<Iter<'k, char>>,
}

impl<'k> Parser<'k> {
    fn new(keys: &'k [char]) -> Self {
        Self {
            keys: keys.iter().peekable(),
        }
    }

    fn command(mut self) -> Parsed<Command> {
        let mut count = self.count();
        let mut register = None;
        let mut key = self.key()?;
        if key == REGISTER_PREFIX {
            let name = self.key()?;
            if !is_register_name(name) {
                return Err(Unfinished::Unknown);
            }
            register = Some(name);
            count = multiplied(count, self.count());
            key = self.key()?;
        }
        if self.surrounds(key) {
            let verb = match key {
                'd' => Verb::RemoveSurrounding(self.sign()?),
                'c' => Verb::ChangeSurrounding(self.sign()?, self.sign()?),
                _ => {
                    count = multiplied(count, self.count());
                    let extent = self.extent(Operator::Surround(SURROUND))?;
                    Verb::Operate(Operator::Surround(self.sign()?), extent)
                }
            };
            return Ok(Command {
                register,
                count,
                verb,
            });
        }
        let verb = match self.operator(key) {
            Some(operator) => {
                count = multiplied(count, self.count());
                Verb::Operate(operator, self.extent(operator)?)
            }
            None => match self.action(key)? {
                Some(action) => Verb::Act(action),
                None => Verb::Move(self.motion(key)?),
            },
        };
        Ok(Command {
            register,
            count,
            verb,
        })
    }

    fn awaited(mut self) -> Awaited {
        self.count();
        if self.keys.next_if_eq(&&REGISTER_PREFIX).is_some() {
            if self.keys.next().is_none() {
                return Awaited::Other;
            }
            self.count();
        }
        let Some(key) = self.keys.next() else {
            return Awaited::Command;
        };
        if self.surrounds(*key) {
            if *key != 'y' {
                return Awaited::Other;
            }
        } else if self.operator(*key).is_none() {
            return Awaited::Other;
        }
        self.count();
        if self.keys.peek().is_none() {
            Awaited::Motion
        } else {
            Awaited::Other
        }
    }

    fn visual_command(mut self) -> Parsed<Command> {
        let count = self.count();
        let key = self.key()?;
        let verb = match self.operator_after_g(key) {
            Some(operator) => Verb::OperateOnSelection(operator),
            None => match key {
                'i' | 'a' => Verb::Select(self.object(key)?),
                'm' => Verb::Act(Action::SetMark(self.key()?)),
                'S' => Verb::OperateOnSelection(Operator::Surround(self.sign()?)),
                'q' => Verb::Act(Action::RecordMacro(self.macro_name(false)?)),
                '@' => Verb::Act(Action::PlayMacro(self.macro_name(true)?)),
                _ => Verb::Move(self.motion(key)?),
            },
        };
        Ok(Command {
            register: None,
            count,
            verb,
        })
    }

    fn surrounds(&mut self, key: char) -> bool {
        matches!(key, 'd' | 'c' | 'y') && self.keys.next_if_eq(&&SURROUND).is_some()
    }

    fn sign(&mut self) -> Parsed<char> {
        let sign = self.key()?;
        if surrounding_of(sign).is_some() {
            Ok(sign)
        } else {
            Err(Unfinished::Unknown)
        }
    }

    fn operator(&mut self, key: char) -> Option<Operator> {
        self.operator_after_g(key)
            .or_else(|| Operator::from_key(key))
    }

    fn operator_after_g(&mut self, key: char) -> Option<Operator> {
        let operator = Operator::from_key_after_g(**self.keys.peek()?)?;
        (key == 'g').then(|| {
            self.keys.next();
            operator
        })
    }

    fn extent(&mut self, operator: Operator) -> Parsed<Extent> {
        let key = self.key()?;
        if key == operator.key() || key == WHOLE_LINES {
            return Ok(Extent::Lines);
        }
        if key == 'g' && self.keys.next_if(|key| **key == operator.key()).is_some() {
            return Ok(Extent::Lines);
        }
        match key {
            'i' | 'a' => self.object(key).map(Extent::Object),
            _ => self.motion(key).map(Extent::Motion),
        }
    }

    fn object(&mut self, key: char) -> Parsed<Object> {
        let kind = self.key()?;
        if OBJECTS.contains(kind) {
            Ok(Object {
                kind,
                around: key == 'a',
            })
        } else {
            Err(Unfinished::Unknown)
        }
    }

    fn macro_name(&mut self, is_played: bool) -> Parsed<char> {
        let name = self.key()?;
        let may_be_played = is_played && PLAYED_SIGNS.contains(name);
        if is_macro_name(name) || may_be_played {
            Ok(name)
        } else {
            Err(Unfinished::Unknown)
        }
    }

    fn action(&mut self, key: char) -> Parsed<Option<Action>> {
        use Direction::{Backward, Forward};
        Ok(Some(match key {
            'i' => Action::Insert,
            'I' => Action::InsertAtLineText,
            'a' => Action::Append,
            'A' => Action::AppendAtLineEnd,
            'o' => Action::OpenBelow,
            'O' => Action::OpenAbove,
            'x' => Action::DeleteCharacters(Forward),
            'X' => Action::DeleteCharacters(Backward),
            'D' => Action::DeleteToLineEnd,
            'C' => Action::ChangeToLineEnd,
            's' => Action::ChangeCharacters,
            'S' => Action::ChangeLines,
            'Y' => Action::YankLines,
            'J' => Action::Join,
            'p' => Action::Put(Forward),
            'P' => Action::Put(Backward),
            'u' => Action::Undo,
            REDO => Action::Redo,
            '~' => Action::SwitchCase,
            '.' => Action::Repeat,
            'r' => Action::ReplaceCharacters(self.key()?),
            'R' => Action::Replace,
            'v' => Action::Visual,
            'V' => Action::VisualLine,
            SELECT_CELLS => Action::VisualCells,
            ':' => Action::CommandLine,
            '/' => Action::Search(Forward),
            '?' => Action::Search(Backward),
            'm' => Action::SetMark(self.key()?),
            'q' => Action::RecordMacro(self.macro_name(false)?),
            '@' => Action::PlayMacro(self.macro_name(true)?),
            OLDER_JUMP => Action::Jump(Backward),
            NEWER_JUMP => Action::Jump(Forward),
            'z' => match self.key()? {
                '=' => Action::CorrectWord,
                'g' => Action::LearnWord,
                't' => Action::ScrollLineTo(ScreenPlace::Top),
                'z' => Action::ScrollLineTo(ScreenPlace::Middle),
                'b' => Action::ScrollLineTo(ScreenPlace::Bottom),
                _ => return Err(Unfinished::Unknown),
            },
            'g' if self.keys.next_if(|key| **key == 'x').is_some() => Action::OpenLink,
            'g' if self.keys.next_if(|key| **key == 'v').is_some() => Action::SelectAgain,
            _ => return Ok(None),
        }))
    }

    fn motion(&mut self, key: char) -> Parsed<Motion> {
        use Direction::{Backward, Forward};
        use WordKind::{BigWord, Word};
        Ok(match key {
            'h' | BACKSPACE => Motion::Character(Backward),
            'l' | ' ' => Motion::Character(Forward),
            'j' => Motion::Vertical(Forward, VerticalStep::Usual),
            'k' => Motion::Vertical(Backward, VerticalStep::Usual),
            HALF_PAGE_DOWN => Motion::HalfPage(Forward),
            HALF_PAGE_UP => Motion::HalfPage(Backward),
            ENTER => Motion::NextLine,
            '0' => Motion::LineStart,
            '^' => Motion::LineText,
            '$' => Motion::LineEnd,
            'w' => Motion::WordStart(Forward, Word),
            'W' => Motion::WordStart(Forward, BigWord),
            'b' => Motion::WordStart(Backward, Word),
            'B' => Motion::WordStart(Backward, BigWord),
            'e' => Motion::WordEnd(Forward, Word),
            'E' => Motion::WordEnd(Forward, BigWord),
            '(' => Motion::Sentence(Backward),
            ')' => Motion::Sentence(Forward),
            '{' => Motion::Paragraph(Backward),
            '}' => Motion::Paragraph(Forward),
            'G' => Motion::LastLine,
            'g' => self.motion_after_g()?,
            ']' => self.motion_after_bracket(key, Forward)?,
            '[' => self.motion_after_bracket(key, Backward)?,
            'f' | 't' | 'F' | 'T' => Motion::Find(Find {
                direction: if key.is_lowercase() {
                    Forward
                } else {
                    Backward
                },
                till: key.eq_ignore_ascii_case(&'t'),
                character: self.key()?,
            }),
            ';' => Motion::RepeatFind { reversed: false },
            ',' => Motion::RepeatFind { reversed: true },
            '%' => Motion::MatchingBracket,
            '\'' | '`' => Motion::Mark {
                name: self.key()?,
                whole_line: key == '\'',
            },
            'H' => Motion::Screen(ScreenPlace::Top),
            'M' => Motion::Screen(ScreenPlace::Middle),
            'L' => Motion::Screen(ScreenPlace::Bottom),
            '*' => Motion::WordUnderCursor(Forward),
            '#' => Motion::WordUnderCursor(Backward),
            'n' => Motion::SearchMatch { reversed: false },
            'N' => Motion::SearchMatch { reversed: true },
            _ => return Err(Unfinished::Unknown),
        })
    }

    fn motion_after_g(&mut self) -> Parsed<Motion> {
        use Direction::{Backward, Forward};
        Ok(match self.key()? {
            'g' => Motion::FirstLine,
            'h' => Motion::Column(Backward),
            'l' => Motion::Column(Forward),
            'j' => Motion::Vertical(Forward, VerticalStep::Other),
            'k' => Motion::Vertical(Backward, VerticalStep::Other),
            'e' => Motion::WordEnd(Backward, WordKind::Word),
            'E' => Motion::WordEnd(Backward, WordKind::BigWord),
            '0' => Motion::ParagraphStart,
            '$' => Motion::ParagraphEnd,
            _ => return Err(Unfinished::Unknown),
        })
    }

    fn motion_after_bracket(&mut self, bracket: char, direction: Direction) -> Parsed<Motion> {
        Ok(match self.key()? {
            key if key == bracket => Motion::Heading(direction),
            'h' => Motion::HeadingOfSameLevel(direction),
            'f' => Motion::Footnote(direction),
            's' => Motion::UnknownWord(direction),
            't' => Motion::Table(direction),
            'r' => Motion::Row(direction),
            '|' => Motion::Cell(direction),
            _ => return Err(Unfinished::Unknown),
        })
    }

    fn key(&mut self) -> Parsed<char> {
        self.keys.next().copied().ok_or(Unfinished::NeedsMoreKeys)
    }

    fn count(&mut self) -> Option<u32> {
        let mut count = None;
        while let Some(digit) = self
            .keys
            .peek()
            .and_then(|key| key.to_digit(10))
            .filter(|digit| *digit > 0 || count.is_some())
        {
            count = Some((count.unwrap_or(0) * 10 + digit).min(LARGEST_COUNT));
            self.keys.next();
        }
        count
    }
}

fn multiplied(first: Option<u32>, second: Option<u32>) -> Option<u32> {
    match (first, second) {
        (Some(first), Some(second)) => Some(first.saturating_mul(second).min(LARGEST_COUNT)),
        _ => first.or(second),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Action, Command, Direction, Extent, Find, Motion, Object, Operator, Unfinished, Verb,
        parse_normal, parse_visual,
    };
    use crate::keys::parse_keys;
    use crate::words::WordKind;

    const NEXT_WORD: Motion = Motion::WordStart(Direction::Forward, WordKind::Word);

    fn normal(keys: &str) -> Result<Command, Unfinished> {
        parse_normal(&parse_keys(keys))
    }

    fn command(
        register: Option<char>,
        count: Option<u32>,
        verb: Verb,
    ) -> Result<Command, Unfinished> {
        Ok(Command {
            register,
            count,
            verb,
        })
    }

    #[test]
    fn counts_before_and_after_an_operator_multiply() {
        let two_words = Verb::Operate(Operator::Delete, Extent::Motion(NEXT_WORD));
        assert_eq!(normal("dw"), command(None, None, two_words));
        assert_eq!(normal("2d3w"), command(None, Some(6), two_words));
        assert_eq!(normal("2\"a3d4w"), command(Some('a'), Some(24), two_words));
    }

    #[test]
    fn counts_never_overflow() {
        let far = command(None, Some(99_999), Verb::Move(NEXT_WORD));
        assert_eq!(normal("99999999999999999999w"), far);
    }

    #[test]
    fn a_zero_starts_no_count() {
        assert_eq!(
            normal("0"),
            command(None, None, Verb::Move(Motion::LineStart))
        );
        assert_eq!(normal("10l").unwrap().count, Some(10));
    }

    #[test]
    fn unfinished_commands_wait_for_more_keys() {
        for keys in [
            "", "2", "d", "2d3", "\"", "\"a", "q", "@", "g", "gU", "di", "f", "df", "]", "r", "m",
            "'", "dg", "z",
        ] {
            assert_eq!(normal(keys), Err(Unfinished::NeedsMoreKeys), "{keys}");
        }
    }

    #[test]
    fn unknown_commands_are_refused() {
        for keys in [
            "zq", "dz", "Q", "gz", "diz", "\"!", "]x", "dx", "dv", "dm", "d<C-r>", "q!", "@!", "q@",
        ] {
            assert_eq!(normal(keys), Err(Unfinished::Unknown), "{keys}");
        }
    }

    #[test]
    fn an_operator_given_twice_takes_lines() {
        for (keys, operator) in [
            ("dd", Operator::Delete),
            (">>", Operator::Indent),
            ("guu", Operator::LowerCase),
            ("gUgU", Operator::UpperCase),
            ("g~~", Operator::SwitchCase),
        ] {
            let lines = Verb::Operate(operator, Extent::Lines);
            assert_eq!(normal(keys), command(None, None, lines), "{keys}");
        }
    }

    #[test]
    fn i_and_a_start_objects_only_where_something_is_selected_by_them() {
        let word = |around| Object { kind: 'w', around };
        let changed = Verb::Operate(Operator::Change, Extent::Object(word(false)));
        assert_eq!(normal("ciw"), command(None, None, changed));
        assert_eq!(normal("i"), command(None, None, Verb::Act(Action::Insert)));
        assert_eq!(
            parse_visual(&['a', 'w']),
            command(None, None, Verb::Select(word(true)))
        );
    }

    #[test]
    fn visual_mode_has_only_motions_objects_marks_and_case() {
        assert_eq!(
            parse_visual(&['g', 'U']),
            command(None, None, Verb::OperateOnSelection(Operator::UpperCase))
        );
        assert_eq!(
            parse_visual(&['3', 'w']),
            command(None, Some(3), Verb::Move(NEXT_WORD))
        );
        assert_eq!(parse_visual(&['J']), Err(Unfinished::Unknown));
    }

    #[test]
    fn find_motions_know_their_direction() {
        let find = |direction, till| {
            let character = 'x';
            Verb::Move(Motion::Find(Find {
                direction,
                till,
                character,
            }))
        };
        assert_eq!(
            normal("fx"),
            command(None, None, find(Direction::Forward, false))
        );
        assert_eq!(
            normal("Tx"),
            command(None, None, find(Direction::Backward, true))
        );
    }
}

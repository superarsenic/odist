use scribe_core::{ListItem, ListKind};

#[derive(Default)]
pub struct Lists {
    widths: Vec<usize>,
}

impl Lists {
    pub fn prefix(&mut self, item: ListItem, number: Option<u32>) -> String {
        let is_continuation = item.kind == ListKind::Continuation;
        self.widths
            .truncate(usize::from(item.level) + usize::from(is_continuation));
        let indent = self.indent();
        if is_continuation {
            return indent;
        }
        let marker = match number.filter(|_| item.kind == ListKind::Number) {
            Some(number) => format!("{number}. "),
            None => "- ".to_owned(),
        };
        self.widths.push(marker.len());
        let tick = match (item.kind, item.checked) {
            (ListKind::Task, true) => "[x] ",
            (ListKind::Task, false) => "[ ] ",
            _ => "",
        };
        indent + &marker + tick
    }

    pub fn indented(&self, content: &str) -> String {
        content.replace('\n', &format!("\n{}", self.indent()))
    }

    pub fn end(&mut self) {
        self.widths.clear();
    }

    fn indent(&self) -> String {
        " ".repeat(self.widths.iter().sum())
    }
}

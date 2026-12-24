use scribe_core::{ListItem, ListKind};

const NUMBER_TYPES: [&str; 3] = ["1", "a", "i"];

#[derive(Default)]
pub struct Lists {
    open: Vec<ListItem>,
}

impl Lists {
    pub fn start(&mut self, item: ListItem, number: Option<u32>) -> String {
        let mut out = String::new();
        while self.open.last().is_some_and(|open| open.level > item.level) {
            out += self.close_last();
        }
        if item.kind == ListKind::Continuation {
            return out;
        }
        match self.open.last().filter(|open| open.level == item.level) {
            Some(open) if open.kind == item.kind => out += "</li>\n",
            same_level => {
                if same_level.is_some() {
                    out += self.close_last();
                }
                out += &opening(item, number);
                self.open.push(item);
            }
        }
        out + "<li>"
    }

    pub fn close_all(&mut self) -> String {
        let mut out = String::new();
        while !self.open.is_empty() {
            out += self.close_last();
        }
        out
    }

    fn close_last(&mut self) -> &'static str {
        match self.open.pop() {
            Some(open) if open.kind == ListKind::Number => "</li>\n</ol>\n",
            Some(_) => "</li>\n</ul>\n",
            None => "",
        }
    }
}

fn opening(item: ListItem, number: Option<u32>) -> String {
    match item.kind {
        ListKind::Number => {
            let shape = NUMBER_TYPES[usize::from(item.level) % NUMBER_TYPES.len()];
            let start = number.filter(|number| *number != 1);
            let start = start.map(|number| format!(" start=\"{number}\""));
            format!("<ol type=\"{shape}\"{}>\n", start.unwrap_or_default())
        }
        ListKind::Task => "<ul style=\"list-style-type:none\">\n".to_owned(),
        ListKind::Bullet | ListKind::Continuation => "<ul>\n".to_owned(),
    }
}

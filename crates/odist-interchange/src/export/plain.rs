use super::contents::{Listed, NestedEntry};
use super::{joined_blocks, list_label};
use odist_core::Picture;
use odist_core::{Document, Id, LINE_BREAK, MarkRun, Node, NodeKind, Numbers, Table};

const SPACES_PER_LEVEL: usize = 2;
const HORIZONTAL_LINE: &str = "---";

pub fn to_plain_text(document: &Document) -> String {
    plain_text_with(document, &Listed::default())
}

pub fn plain_text_with(document: &Document, listed: &Listed) -> String {
    let mut writer = Writer {
        document,
        listed,
        numbers: Numbers::of(document),
        out: String::new(),
    };
    writer.write_all(document.roots());
    writer.out
}

struct Writer<'a> {
    document: &'a Document,
    listed: &'a Listed,
    numbers: Numbers,
    out: String,
}

impl Writer<'_> {
    fn write_all(&mut self, nodes: &[Id]) {
        let document = self.document;
        for node in nodes.iter().filter_map(|id| document.node(*id)) {
            if let Some(table) = document.table(node.id) {
                self.write_table(&table);
            } else if node.is_container() {
                self.write_note_number(node);
                self.write_all(node.children());
            } else {
                self.write_block(node);
            }
        }
    }

    fn write_note_number(&mut self, node: &Node) {
        let number = self.numbers.footnote(node.id);
        if let Some(number) = number.filter(|_| node.kind == NodeKind::Footnote) {
            self.out += &format!("[{number}] ");
        }
    }

    fn write_block(&mut self, node: &Node) {
        if node.kind == NodeKind::Contents {
            for NestedEntry { depth, entry } in self.listed.entries_of(node) {
                self.out += &" ".repeat(depth * SPACES_PER_LEVEL);
                self.out += &entry.title;
                self.out.push('\n');
            }
            return;
        }
        let level = node.list().map_or(0, |item| usize::from(item.level));
        self.out += &" ".repeat(level * SPACES_PER_LEVEL);
        self.out += &list_label(&self.numbers, node);
        self.out += &self.readable(node).replace(LINE_BREAK, "\n");
        self.out.push('\n');
    }

    fn write_table(&mut self, table: &Table) {
        for row in 0..table.row_count() {
            let mut column = 0;
            for cell in table.cells_of_row(row) {
                let render = |node: &Node| self.readable(node);
                let text = joined_blocks(self.document, &self.numbers, cell.id, " ", render);
                self.out += &"\t".repeat(cell.place.column - column);
                self.out += &text.replace([LINE_BREAK, '\t', '\n'], " ");
                column = cell.place.column;
            }
            self.out.push('\n');
        }
    }

    fn readable(&self, node: &Node) -> String {
        if node.kind == NodeKind::HorizontalLine {
            return HORIZONTAL_LINE.to_owned();
        }
        if node.kind == NodeKind::Contents {
            let entries = self.listed.entries_of(node).into_iter();
            let titles: Vec<String> = entries.map(|nested| nested.entry.title).collect();
            return titles.join(", ");
        }
        let Some(text) = node.text() else {
            return String::new();
        };
        let mut rest = text.as_str().chars();
        let mut out = String::with_capacity(text.as_str().len());
        for run in text.runs() {
            let covered = rest.by_ref().take(run.length as usize);
            if run.marks.object.is_none() {
                out.extend(covered);
            } else {
                let shown = self.object_text(run);
                covered.for_each(|_| out.push_str(&shown));
            }
        }
        out
    }

    fn object_text(&self, run: &MarkRun) -> String {
        let Some(object) = &run.marks.object else {
            return String::new();
        };
        match object
            .footnote()
            .and_then(|note| self.numbers.footnote(note))
        {
            Some(number) => format!("[{number}]"),
            None => Picture::of_object(object).map_or_else(String::new, |held| held.description),
        }
    }
}

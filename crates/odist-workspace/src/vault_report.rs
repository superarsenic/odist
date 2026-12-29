use crate::ProjectPlace;
use crate::vault_import::ReadNote;
use odist_core::{
    Document, DocumentParts, Id, ListItem, ListKind, Marks, Node, StyleRef, Text, attribute,
};
use odist_interchange::LeftOut;

const TITLE: &str = "Import report";
const INTRODUCTION: &str =
    "The import left out or changed these things. The vault itself was not changed.";

pub fn report_of(notes: &[ReadNote], unread: &[String], files: &[&str]) -> Option<Document> {
    let changed = notes.iter().filter(|note| !note.left_out.is_empty());
    let changed: Vec<&ReadNote> = changed.collect();
    if changed.is_empty() && unread.is_empty() && files.is_empty() {
        return None;
    }
    let mut nodes = vec![
        Node::paragraph(Text::plain(TITLE)).styled(StyleRef::Title),
        Node::paragraph(Text::plain(INTRODUCTION)),
    ];
    if !unread.is_empty() {
        nodes.push(heading(Text::plain("Notes that were not imported")));
        nodes.extend(unread.iter().map(|note| item(note)));
    }
    if !files.is_empty() {
        nodes.push(heading(Text::plain("Files that were not imported")));
        nodes.extend(files.iter().map(|file| item(file)));
    }
    for note in changed {
        let place = ProjectPlace {
            document: note.document,
            paragraph: None,
        };
        let link = Marks {
            link: Some(place.to_string().into()),
            ..Marks::default()
        };
        let path = note.path.strip_suffix(".md").unwrap_or(&note.path);
        nodes.push(heading(Text::marked(path, link)));
        nodes.extend(lines_of(&note.left_out).iter().map(|line| item(line)));
    }
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).ok()
}

fn heading(text: Text) -> Node {
    Node::paragraph(text).styled(StyleRef::Heading(1))
}

fn item(text: &str) -> Node {
    let mut node = Node::paragraph(Text::plain(text));
    let list = ListItem::new(ListKind::Bullet, 0).to_attribute();
    node.attributes = node.attributes.with(attribute::LIST, Some(list));
    node
}

fn lines_of(left_out: &LeftOut) -> Vec<String> {
    let counted = [
        ("Comments left out", left_out.comments),
        ("Formulas kept as text", left_out.formulas),
    ];
    let named = [
        ("Properties left out", &left_out.properties),
        ("Tags that Odist does not allow", &left_out.tags),
        ("Links whose goal does not exist", &left_out.links),
        ("Embedded notes that became links", &left_out.embeds),
        ("Files of which only the name is kept", &left_out.files),
        ("Queries and diagrams kept as code", &left_out.code),
    ];
    let named = named.into_iter().filter(|(_, names)| !names.is_empty());
    let named = named.map(|(name, names)| format!("{name}: {}", names.join(", ")));
    let counted = counted.into_iter().filter(|(_, count)| *count > 0);
    let counted = counted.map(|(name, count)| format!("{name}: {count}"));
    named.chain(counted).collect()
}

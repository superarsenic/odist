use scribe_core::{Alignment, Attributes, Node, Text, attribute};

pub const SCENE_BREAK: &str = "* * *";

pub fn scene_break() -> Node {
    let centered = Alignment::Center.to_attribute();
    Node {
        attributes: Attributes::default().with(attribute::ALIGNMENT, centered),
        ..Node::paragraph(Text::plain(SCENE_BREAK))
    }
}

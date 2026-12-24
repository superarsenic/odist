use crate::asset::IMAGE_OBJECT;
use scribe_core::{Attributes, Content, InlineObject, Node, NodeKind};
use serde_json::{Map, Value};

const ASSET_ID_LENGTH: usize = 64;
const MAX_PIXELS: u32 = 65_535;

const ASSET: &str = "asset";
const PIXEL_WIDTH: &str = "pixelWidth";
const PIXEL_HEIGHT: &str = "pixelHeight";
const DESCRIPTION: &str = "description";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub asset: String,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub description: String,
}

impl Picture {
    pub fn of_block(node: &Node) -> Option<Self> {
        let is_picture = node.kind == NodeKind::Image;
        is_picture.then(|| Self::read(|name| node.attributes.get(name)))?
    }

    pub fn of_object(object: &InlineObject) -> Option<Self> {
        let is_picture = &*object.kind == IMAGE_OBJECT;
        is_picture.then(|| Self::read(|name| object.data.get(name)))?
    }

    pub fn is_valid(&self) -> bool {
        let is_digit = |letter: u8| matches!(letter, b'0'..=b'9' | b'a'..=b'f');
        let has_size = |pixels: u32| (1..=MAX_PIXELS).contains(&pixels);
        self.asset.len() == ASSET_ID_LENGTH
            && self.asset.bytes().all(is_digit)
            && has_size(self.pixel_width)
            && has_size(self.pixel_height)
    }

    pub fn to_block(&self) -> Node {
        Node {
            attributes: self.fields().into_iter().collect::<Attributes>(),
            ..Node::new(NodeKind::Image, Content::Leaf)
        }
    }

    pub fn to_object(&self) -> InlineObject {
        InlineObject {
            kind: IMAGE_OBJECT.into(),
            data: self.fields().into(),
        }
    }

    fn read<'a>(field: impl Fn(&str) -> Option<&'a Value>) -> Option<Self> {
        let pixels = |name| {
            let pixels = field(name).and_then(Value::as_u64);
            pixels
                .and_then(|pixels| u32::try_from(pixels).ok())
                .unwrap_or(0)
        };
        let description = field(DESCRIPTION).and_then(Value::as_str);
        Some(Self {
            asset: field(ASSET)?.as_str()?.to_owned(),
            pixel_width: pixels(PIXEL_WIDTH),
            pixel_height: pixels(PIXEL_HEIGHT),
            description: description.unwrap_or_default().to_owned(),
        })
    }

    fn fields(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert(ASSET.to_owned(), self.asset.as_str().into());
        fields.insert(PIXEL_WIDTH.to_owned(), self.pixel_width.into());
        fields.insert(PIXEL_HEIGHT.to_owned(), self.pixel_height.into());
        if !self.description.is_empty() {
            fields.insert(DESCRIPTION.to_owned(), self.description.as_str().into());
        }
        fields
    }
}

use crate::{Attributes, CharOffset, Content, InlineObject, Node, NodeKind, OBJECT_CHARACTER};
use serde_json::{Map, Value};

pub const IMAGE_OBJECT: &str = "sanat.core/image";
const FORMER_IMAGE_OBJECT: &str = "scribe.core/image";

pub fn is_image_object(kind: &str) -> bool {
    kind == IMAGE_OBJECT || kind == FORMER_IMAGE_OBJECT
}

const ASSET_ID_LENGTH: usize = 64;
const MAX_PIXELS: u32 = 65_535;

const ASSET: &str = "asset";
const PIXEL_WIDTH: &str = "pixelWidth";
const PIXEL_HEIGHT: &str = "pixelHeight";
const DESCRIPTION: &str = "description";
const WIDTH: &str = "width";
const HEIGHT: &str = "height";
const POSITION: &str = "position";
const CENTERED: &str = "center";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub asset: String,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockPicture {
    pub picture: Picture,
    pub width_percent: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPicture {
    pub picture: Picture,
    pub height_percent: u16,
    pub is_centered: bool,
}

impl Picture {
    pub fn of_block(node: &Node) -> Option<Self> {
        let is_picture = node.kind == NodeKind::Image;
        is_picture.then(|| Self::read(|name| node.attributes.get(name)))?
    }

    pub fn of_object(object: &InlineObject) -> Option<Self> {
        let is_picture = is_image_object(&object.kind);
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
            attributes: present(self.fields()).collect::<Attributes>(),
            ..Node::new(NodeKind::Image, Content::Leaf)
        }
    }

    pub fn to_object(&self) -> InlineObject {
        InlineObject {
            kind: IMAGE_OBJECT.into(),
            data: present(self.fields()).collect::<Map<_, _>>().into(),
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

    fn fields(&self) -> Vec<(&'static str, Option<Value>)> {
        let description = Some(self.description.as_str()).filter(|text| !text.is_empty());
        vec![
            (ASSET, Some(self.asset.as_str().into())),
            (PIXEL_WIDTH, Some(self.pixel_width.into())),
            (PIXEL_HEIGHT, Some(self.pixel_height.into())),
            (DESCRIPTION, description.map(Into::into)),
        ]
    }
}

impl BlockPicture {
    pub const SMALLEST_WIDTH: u16 = 5;
    pub const FULL_WIDTH: u16 = 100;

    pub const fn new(picture: Picture) -> Self {
        Self {
            picture,
            width_percent: None,
        }
    }

    pub fn of(node: &Node) -> Option<Self> {
        let width = percent(node.attributes.get(WIDTH));
        Some(Self {
            picture: Picture::of_block(node).filter(Picture::is_valid)?,
            width_percent: width.map(|width| width.clamp(Self::SMALLEST_WIDTH, Self::FULL_WIDTH)),
        })
    }

    pub fn is_valid(&self) -> bool {
        let possible = Self::SMALLEST_WIDTH..=Self::FULL_WIDTH;
        self.picture.is_valid()
            && self
                .width_percent
                .is_none_or(|width| possible.contains(&width))
    }

    pub fn to_node(&self) -> Node {
        let node = self.picture.to_block();
        let width = self.width_percent.map(Into::into);
        Node {
            attributes: node.attributes.with(WIDTH, width),
            ..node
        }
    }

    pub(crate) fn fields(&self) -> Vec<(&'static str, Option<Value>)> {
        let mut fields = self.picture.fields();
        fields.push((WIDTH, self.width_percent.map(Into::into)));
        fields
    }
}

impl TextPicture {
    pub const SMALLEST_HEIGHT: u16 = 25;
    pub const LARGEST_HEIGHT: u16 = 4_000;
    pub const AS_HIGH_AS_TEXT: u16 = 100;

    pub const fn new(picture: Picture) -> Self {
        Self {
            picture,
            height_percent: Self::AS_HIGH_AS_TEXT,
            is_centered: false,
        }
    }

    pub fn of(object: &InlineObject) -> Option<Self> {
        let height = percent(object.data.get(HEIGHT)).unwrap_or(Self::AS_HIGH_AS_TEXT);
        Some(Self {
            picture: Picture::of_object(object).filter(Picture::is_valid)?,
            height_percent: height.clamp(Self::SMALLEST_HEIGHT, Self::LARGEST_HEIGHT),
            is_centered: object.data.get(POSITION).and_then(Value::as_str) == Some(CENTERED),
        })
    }

    pub fn is_valid(&self) -> bool {
        let possible = Self::SMALLEST_HEIGHT..=Self::LARGEST_HEIGHT;
        self.picture.is_valid() && possible.contains(&self.height_percent)
    }

    pub fn to_object(&self) -> InlineObject {
        self.changing(&self.picture.to_object())
    }

    #[must_use]
    pub fn changing(&self, object: &InlineObject) -> InlineObject {
        let mut data = object.data.as_object().cloned().unwrap_or_default();
        let position = self.is_centered.then(|| CENTERED.into());
        let fields = self.picture.fields().into_iter().chain([
            (HEIGHT, Some(self.height_percent.into())),
            (POSITION, position),
        ]);
        for (name, value) in fields {
            match value {
                Some(value) => data.insert(name.to_owned(), value),
                None => data.remove(name),
            };
        }
        InlineObject {
            kind: IMAGE_OBJECT.into(),
            data: data.into(),
        }
    }
}

impl Node {
    pub fn picture_in_text(&self, offset: CharOffset) -> Option<TextPicture> {
        let text = self.text()?;
        let end = CharOffset(offset.0.checked_add(1)?);
        let character = text.slice(offset, end)?;
        if !character.as_str().starts_with(OBJECT_CHARACTER) {
            return None;
        }
        TextPicture::of(character.runs().first()?.marks.object.as_deref()?)
    }
}

fn present(fields: Vec<(&'static str, Option<Value>)>) -> impl Iterator<Item = (String, Value)> {
    let fields = fields.into_iter();
    fields.filter_map(|(name, value)| Some((name.to_owned(), value?)))
}

fn percent(stored: Option<&Value>) -> Option<u16> {
    let percent = stored?.as_f64()?.round();
    (percent >= 1.0).then_some(percent as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_in_the_text_is_known_by_its_name_of_today_and_the_former_one() {
        let picture = Picture::read(|name| match name {
            ASSET => Some(json_text()),
            PIXEL_WIDTH | PIXEL_HEIGHT => Some(json_size()),
            _ => None,
        });
        let picture = picture.unwrap();
        let today = picture.to_object();
        assert_eq!(&*today.kind, "sanat.core/image");
        let former = InlineObject {
            kind: "scribe.core/image".into(),
            ..today.clone()
        };
        let other = InlineObject {
            kind: "acme/image".into(),
            ..today.clone()
        };
        assert_eq!(Picture::of_object(&today), Some(picture.clone()));
        assert_eq!(Picture::of_object(&former), Some(picture));
        assert_eq!(Picture::of_object(&other), None);
    }

    fn json_text() -> &'static Value {
        static ASSET_ID: std::sync::LazyLock<Value> =
            std::sync::LazyLock::new(|| "a".repeat(ASSET_ID_LENGTH).into());
        &ASSET_ID
    }

    fn json_size() -> &'static Value {
        static PIXELS: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| 10.into());
        &PIXELS
    }
}

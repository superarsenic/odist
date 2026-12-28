use super::format::twentieths;
use super::inline::Around;
use super::{Place, Reader};
use crate::office::tree::Element;
use odist_core::{Alignment, BlockPicture, Id, Marks, Node, Picture, TextPicture, attribute};

const EMU_PER_POINT: f64 = 12_700.0;
const POINTS_PER_PIXEL: f64 = 0.75;
const FULL: f64 = 100.0;
const CLOSE: f64 = 1.5;
const MOST_IN_ONE_DRAWING: usize = 500;

pub struct Placed {
    pub picture: Picture,
    pub width: f64,
}

pub struct Floating {
    pub node: Node,
}

pub struct BoxedText<'a> {
    pub content: &'a Element,
}

fn collect<'a>(
    around: &'a Element,
    wanted: &dyn Fn(&Element) -> bool,
    ends_at: &str,
    found: &mut Vec<&'a Element>,
) {
    for child in around.elements() {
        if found.len() >= MOST_IN_ONE_DRAWING {
            return;
        }
        if wanted(child) {
            found.push(child);
        }
        if *child.name == *ends_at || &*child.name == "mc:Fallback" {
            continue;
        }
        collect(child, wanted, ends_at, found);
    }
}

pub fn block_picture(placed: &Placed, room: f64) -> BlockPicture {
    let natural = (f64::from(placed.picture.pixel_width) * POINTS_PER_PIXEL).min(room);
    let percent = (placed.width / room * FULL).round();
    let percent = percent.clamp(
        f64::from(BlockPicture::SMALLEST_WIDTH),
        f64::from(BlockPicture::FULL_WIDTH),
    );
    let is_natural = placed.width <= 0.0 || (placed.width - natural).abs() < CLOSE;
    BlockPicture {
        picture: placed.picture.clone(),
        width_percent: (!is_natural).then_some(percent as u16),
    }
}

impl<'a> Reader<'a> {
    pub fn read_drawing(&mut self, drawing: &'a Element, around: &Around<'_, 'a>, marks: &Marks) {
        let mut texts = Vec::new();
        let is_text = |element: &Element| &*element.name == "w:txbxContent";
        collect(drawing, &is_text, "w:txbxContent", &mut texts);
        for content in texts {
            self.boxed_text.push(BoxedText { content });
        }
        let mut found = Vec::new();
        let is_picture = |element: &Element| matches!(&*element.name, "a:blip" | "v:imagedata");
        collect(drawing, &is_picture, "w:txbxContent", &mut found);
        let frame = drawing
            .child("wp:inline")
            .or_else(|| drawing.child("wp:anchor"));
        let properties = frame.and_then(|frame| frame.child("wp:docPr"));
        let named = |name| properties.and_then(|all| all.attribute(name));
        let description = named("descr")
            .or_else(|| named("title"))
            .unwrap_or_default();
        let description = description.trim().to_owned();
        if found.is_empty() {
            let is_data = |element: &Element| {
                let kind = element.attribute("uri").unwrap_or_default();
                &*element.name == "a:graphicData"
                    && (kind.ends_with("/chart") || kind.ends_with("/diagram"))
            };
            if drawing.first_within(&is_data).is_some() {
                let name = named("name").unwrap_or("Chart");
                self.miss(name, &description, marks);
            }
            return;
        }
        let is_single = found.len() == 1;
        for picture in found {
            let size = if is_single {
                size_of(drawing, frame)
            } else {
                None
            };
            let place = picture
                .attribute("r:embed")
                .or_else(|| picture.attribute("r:id"));
            let Some(kept) = place.and_then(|place| self.media_at(place, around.place)) else {
                let name = named("name").unwrap_or("Picture");
                self.miss(name, &description, marks);
                continue;
            };
            let kept = Picture {
                description: description.clone(),
                ..kept
            };
            let natural = [kept.pixel_width, kept.pixel_height]
                .map(|pixels| f64::from(pixels) * POINTS_PER_PIXEL);
            let [width, height] = size.unwrap_or(natural);
            let placed = Placed {
                picture: kept,
                width,
            };
            let is_floating = frame.is_some_and(|frame| &*frame.name == "wp:anchor");
            if is_floating {
                self.float(&placed, frame, around.place);
            } else {
                self.place_in_text(placed, height, around, marks);
            }
        }
    }

    fn miss(&mut self, name: &str, description: &str, marks: &Marks) {
        self.add_text(description, marks);
        let shown = if description.is_empty() {
            name
        } else {
            description
        };
        self.missing_pictures.push(shown.to_owned());
    }

    fn media_at(&mut self, id: &str, place: &Place) -> Option<Picture> {
        let relations = self.parts.relations.get(place.relations)?;
        let path = relations.path(relations.get(id)?)?;
        if let Some(known) = self.known_media.get(&path) {
            return known.clone();
        }
        let kept = (self.media)(&path);
        self.known_media.insert(path, kept.clone());
        kept
    }

    fn float(&mut self, placed: &Placed, frame: Option<&Element>, place: &Place) {
        let mut node = block_picture(placed, place.width).to_node();
        let side = frame.and_then(|frame| frame.within(&["wp:positionH", "wp:align"]));
        let alignment = match side.map(Element::text).as_deref() {
            Some("center") => Alignment::Center,
            Some("right" | "outside") => Alignment::End,
            _ => Alignment::Start,
        };
        node.attributes = node
            .attributes
            .with(attribute::ALIGNMENT, alignment.to_attribute());
        self.floating.push(Floating { node });
    }

    fn place_in_text(&mut self, placed: Placed, height: f64, around: &Around, marks: &Marks) {
        let look = self.sheet.resolved().paragraph(around.shape.style);
        let size = marks.size_tenths.or(around.place.boxed.size_tenths);
        let size = size.map_or(look.font_size, |tenths| f64::from(tenths) / 10.0);
        let percent = (height / size * FULL).round().clamp(
            f64::from(TextPicture::SMALLEST_HEIGHT),
            f64::from(TextPicture::LARGEST_HEIGHT),
        );
        let shown = TextPicture {
            picture: placed.picture.clone(),
            height_percent: percent as u16,
            is_centered: false,
        };
        self.line.pictures.push(placed);
        self.add_object(shown.to_object(), marks);
    }

    pub fn picture_alone(&mut self) -> Option<Placed> {
        let is_alone = self.line.pictures.len() == 1
            && self.line.content.trim() == "\u{FFFC}"
            && self.line.runs.iter().all(|run| run.marks.link.is_none());
        is_alone.then(|| self.line.pictures.pop())?
    }

    pub fn add_floating(&mut self, parent: Option<Id>) {
        for floating in std::mem::take(&mut self.floating) {
            self.add(floating.node.inside(parent));
        }
    }
}

fn size_of(drawing: &Element, frame: Option<&Element>) -> Option<[f64; 2]> {
    let sides = if let Some(extent) = frame.and_then(|frame| frame.child("wp:extent")) {
        let side = |name| Some(extent.number::<f64>(name)? / EMU_PER_POINT);
        [side("cx")?, side("cy")?]
    } else {
        let has_picture = |element: &Element| {
            element.child("v:imagedata").is_some() && element.attribute("style").is_some()
        };
        let shape = drawing.first_within(&has_picture)?;
        let style = shape.attribute("style")?;
        let side = |name: &str| {
            let mut parts = style.split(';').filter_map(|part| part.split_once(':'));
            let (_, value) = parts.find(|(known, _)| known.trim() == name)?;
            twentieths(value).map(super::format::points)
        };
        [side("width")?, side("height")?]
    };
    let is_usable = sides.iter().all(|side| side.is_finite() && *side > 0.0);
    is_usable.then_some(sides)
}

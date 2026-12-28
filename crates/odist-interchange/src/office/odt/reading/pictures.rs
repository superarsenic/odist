use super::Translator;
use super::inline::Around;
use super::looks::{length, points};
use crate::ImportError;
use crate::office::tree::Element;

const EMU_PER_POINT: f64 = 12_700.0;
const READABLE: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];

impl<'a> Translator<'a> {
    pub fn read_drawing(
        &mut self,
        drawing: &'a Element,
        around: Option<&Around>,
    ) -> Result<(), ImportError> {
        self.budget.step()?;
        let usual = Around::default();
        let shown = around.unwrap_or(&usual);
        match &*drawing.name {
            "draw:g" | "draw:a" => {
                for child in drawing.elements() {
                    self.read_drawing(child, Some(shown))?;
                }
            }
            "draw:frame" => self.read_frame(drawing, shown)?,
            _ => {
                let has_text = drawing.elements().any(|child| {
                    matches!(&*child.name, "text:p" | "text:list") && !child.children.is_empty()
                });
                if has_text {
                    self.read_text_box(drawing, shown)?;
                }
            }
        }
        Ok(())
    }

    fn read_text_box(&mut self, holder: &'a Element, around: &Around) -> Result<(), ImportError> {
        let mut content = Element::named("w:txbxContent");
        for block in self.contents_of(holder)? {
            content.add(block);
        }
        self.add_run(Element::named("w:drawing").holding(content), around);
        Ok(())
    }

    fn read_frame(&mut self, frame: &'a Element, around: &Around) -> Result<(), ImportError> {
        if let Some(holder) = frame.child("draw:text-box") {
            return self.read_text_box(holder, around);
        }
        let names: Vec<&str> = frame
            .all("draw:image")
            .filter_map(|image| image.attribute("xlink:href"))
            .collect();
        let is_readable = |name: &&str| {
            let name = name.to_lowercase();
            READABLE.iter().any(|ending| name.ends_with(ending))
        };
        let image = names
            .iter()
            .copied()
            .find(is_readable)
            .or(names.first().copied());
        let has_object = frame
            .elements()
            .any(|child| child.name.starts_with("draw:object"));
        if image.is_none() && !has_object {
            return Ok(());
        }
        let is_in_text = frame.attribute("text:anchor-type") == Some("as-char");
        let kind = if is_in_text { "wp:inline" } else { "wp:anchor" };
        let mut placed = Element::named(kind);
        let side = |name| {
            let side = length(frame, &[name]).and_then(points)?;
            Some(format!("{:.0}", side * EMU_PER_POINT))
        };
        if let Some((width, height)) = side("svg:width").zip(side("svg:height")) {
            let extent = Element::named("wp:extent").with("cx", width);
            placed.add(extent.with("cy", height));
        }
        let described = frame.child("svg:desc").or_else(|| frame.child("svg:title"));
        let name = frame.attribute("draw:name").unwrap_or("Picture");
        let mut properties = Element::named("wp:docPr").with("name", name);
        if let Some(described) = described {
            properties = properties.with("descr", described.text());
        }
        placed.add(properties);
        let style = frame.attribute("draw:style-name");
        let look = self
            .styles
            .property("graphic", style, "style:graphic-properties");
        let place = look.and_then(|look| look.attribute("style:horizontal-pos"));
        if let Some(place) = place {
            let align = Element::of_text("wp:align", place);
            placed.add(Element::named("wp:positionH").holding(align));
        }
        let id = format!("picture{}", self.next_id());
        let image = image.unwrap_or_default().trim_start_matches("./");
        self.relations.add(id.clone(), image, false);
        placed.add(Element::named("a:blip").with("r:embed", id));
        self.add_run(Element::named("w:drawing").holding(placed), around);
        Ok(())
    }
}

use crate::{Color, GlyphRun, Rectangle, Turn};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub area: Rectangle,
    pub color: Color,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinePattern {
    Dashed,
    Dotted,
    Double,
    Wavy,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatternedLine {
    pub area: Rectangle,
    pub color: Color,
    pub pattern: LinePattern,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub bitmap: Arc<Bitmap>,
    pub area: Rectangle,
    pub turn: Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Sheets,
    Shading,
    Highlights,
    HiddenBorders,
    Borders,
    ParagraphBars,
    Selection,
    Text,
    Underlines,
    Input,
    PageNumbers,
    LineNumbers,
    RepeatedRows,
}

impl Layer {
    pub const ALL: [Self; 13] = [
        Self::Sheets,
        Self::Shading,
        Self::Highlights,
        Self::HiddenBorders,
        Self::Borders,
        Self::ParagraphBars,
        Self::Selection,
        Self::Text,
        Self::Underlines,
        Self::Input,
        Self::PageNumbers,
        Self::LineNumbers,
        Self::RepeatedRows,
    ];

    pub const fn belongs_to_document(self) -> bool {
        matches!(
            self,
            Self::Shading
                | Self::Highlights
                | Self::Borders
                | Self::Text
                | Self::Underlines
                | Self::PageNumbers
                | Self::RepeatedRows
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerContent {
    pub fills: Vec<Fill>,
    pub lines: Vec<PatternedLine>,
    pub pictures: Vec<Picture>,
    pub glyphs: Vec<GlyphRun>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    scale: f32,
    layers: [LayerContent; Layer::ALL.len()],
}

impl Frame {
    pub fn new(scale: f32) -> Self {
        Self {
            scale,
            layers: Default::default(),
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn layer(&self, layer: Layer) -> &LayerContent {
        &self.layers[layer as usize]
    }

    pub fn layer_mut(&mut self, layer: Layer) -> &mut LayerContent {
        &mut self.layers[layer as usize]
    }

    pub fn layers(&self) -> impl Iterator<Item = (Layer, &LayerContent)> {
        Layer::ALL.into_iter().zip(&self.layers)
    }
}

#[cfg(test)]
mod tests {
    use super::{Fill, Frame, Layer};
    use crate::{Color, Rectangle};

    #[test]
    fn layers_are_listed_in_drawing_order_with_their_own_content() {
        let mut frame = Frame::new(1.0);
        frame.layer_mut(Layer::Selection).fills.push(Fill {
            area: Rectangle::new(0.0, 0.0, 1.0, 1.0),
            color: Color::BLACK,
        });
        let filled: Vec<Layer> = frame
            .layers()
            .filter(|(_, content)| !content.fills.is_empty())
            .map(|(layer, _)| layer)
            .collect();
        assert_eq!(filled, [Layer::Selection]);
        assert!(Layer::ALL.is_sorted());
    }

    #[test]
    fn a_printed_page_leaves_out_what_only_helps_editing() {
        assert!(Layer::Text.belongs_to_document());
        assert!(!Layer::Selection.belongs_to_document());
        assert!(!Layer::HiddenBorders.belongs_to_document());
        assert!(!Layer::Sheets.belongs_to_document());
    }
}

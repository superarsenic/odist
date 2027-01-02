use crate::fonts::BUNDLED_SERIF;
use crate::tabs::Tabs;
use odist_core::{CharOffset, Look};
use std::sync::Arc;

const MINIMUM_LINE_HEIGHT: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlignment {
    #[default]
    Start,
    Center,
    End,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ObjectBox {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
}

impl ObjectBox {
    pub fn height(&self) -> f32 {
        self.ascent + self.descent
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpanStyle {
    pub look: Look,
    pub paint: u32,
    pub family: Option<Arc<str>>,
    pub size: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub object: Option<ObjectBox>,
    pub language: Option<Arc<str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyledSpan {
    pub start: CharOffset,
    pub end: CharOffset,
    pub style: SpanStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineSpacingMode {
    Proportional,
    AtLeast,
    Exactly,
    Leading,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineSpacing {
    pub mode: LineSpacingMode,
    pub value: f32,
}

impl LineSpacing {
    pub fn line_height(&self, content_height: f32) -> f32 {
        let height = match self.mode {
            LineSpacingMode::Proportional => content_height * self.value,
            LineSpacingMode::AtLeast => content_height.max(self.value),
            LineSpacingMode::Exactly => self.value,
            LineSpacingMode::Leading => content_height + self.value,
        };
        height.max(MINIMUM_LINE_HEIGHT)
    }
}

impl Default for LineSpacing {
    fn default() -> Self {
        Self {
            mode: LineSpacingMode::Proportional,
            value: 1.15,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutStyle {
    pub size: f32,
    pub line_spacing: LineSpacing,
    pub look: Look,
    pub letter_spacing: f32,
    pub family: Arc<str>,
    pub alignment: TextAlignment,
    pub first_line_indent: f32,
    pub tabs: Tabs,
}

impl Default for LayoutStyle {
    fn default() -> Self {
        Self {
            size: 18.0,
            line_spacing: LineSpacing::default(),
            look: Look::default(),
            letter_spacing: 0.0,
            family: Arc::from(BUNDLED_SERIF),
            alignment: TextAlignment::Start,
            first_line_indent: 0.0,
            tabs: Tabs::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LineSpacing, LineSpacingMode};

    fn height(mode: LineSpacingMode, value: f32) -> f32 {
        LineSpacing { mode, value }.line_height(20.0)
    }

    #[test]
    fn line_spacing_modes_set_the_height_of_a_line() {
        assert_eq!(height(LineSpacingMode::Proportional, 1.0), 20.0);
        assert_eq!(height(LineSpacingMode::Proportional, 0.5), 10.0);
        assert_eq!(height(LineSpacingMode::AtLeast, 12.0), 20.0);
        assert_eq!(height(LineSpacingMode::AtLeast, 30.0), 30.0);
        assert_eq!(height(LineSpacingMode::Exactly, 12.0), 12.0);
        assert_eq!(height(LineSpacingMode::Leading, 4.0), 24.0);
        assert_eq!(height(LineSpacingMode::Exactly, 0.0), 1.0);
    }
}

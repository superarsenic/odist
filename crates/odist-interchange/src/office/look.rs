use crate::print_colors::{HIGHLIGHT_COLORS, TEXT_COLORS};
use odist_core::style::{
    CharacterLook, LineSpacing, ParagraphLook, ResolvedStyles, TabStop, TabStops,
};
use odist_core::{Alignment, Look, Marks, Node, Rgb};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Indents {
    pub start: f64,
    pub end: f64,
    pub first_line: f64,
}

#[derive(Clone, Debug, Default)]
pub struct TabFormat {
    pub stops: TabStops,
    pub beneath: TabStops,
    pub indent: f64,
}

impl TabFormat {
    pub fn cleared(&self) -> impl Iterator<Item = TabStop> + '_ {
        let beneath = self.beneath.all().iter().copied();
        beneath.filter(|stop| self.stops.at(stop.at).is_none())
    }

    pub fn added(&self) -> impl Iterator<Item = TabStop> + '_ {
        let stops = self.stops.all().iter().copied();
        stops.filter(|stop| !self.beneath.all().contains(stop))
    }
}

#[derive(Clone, Debug, Default)]
pub struct ParagraphFormat {
    pub style: Option<String>,
    pub keep_with_next: Option<bool>,
    pub starts_page: Option<bool>,
    pub list: Option<(u32, u8)>,
    pub has_line_below: bool,
    pub number_at: Option<f64>,
    pub tabs: Option<TabFormat>,
    pub spacing: Option<(f64, f64, LineSpacing, f64)>,
    pub indents: Option<Indents>,
    pub joins_same_style: bool,
    pub alignment: Option<Alignment>,
    pub outline_level: Option<u8>,
}

impl ParagraphFormat {
    pub fn between(look: &ParagraphLook, beneath: Option<&ParagraphLook>) -> Self {
        let differs =
            |is_same: &dyn Fn(&ParagraphLook) -> bool| beneath.is_none_or(|b| !is_same(b));
        let has_other_spacing = differs(&|beneath| {
            beneath.space_before == look.space_before
                && beneath.space_after == look.space_after
                && beneath.line_spacing == look.line_spacing
        });
        let has_other_indents = differs(&|beneath| indents_of(beneath) == indents_of(look));
        let has_other_tabs = differs(&|beneath| {
            let is_moved = beneath.indent_start != look.indent_start;
            beneath.tab_stops == look.tab_stops && !(is_moved && !look.tab_stops.all().is_empty())
        });
        let beneath_tabs = beneath.map(|beneath| beneath.tab_stops.clone());
        Self {
            tabs: has_other_tabs.then(|| TabFormat {
                stops: look.tab_stops.clone(),
                beneath: beneath_tabs.unwrap_or_default(),
                indent: look.indent_start,
            }),
            keep_with_next: differs(&|beneath| beneath.keep_with_next == look.keep_with_next)
                .then_some(look.keep_with_next),
            starts_page: differs(&|beneath| beneath.starts_page == look.starts_page)
                .then_some(look.starts_page),
            spacing: has_other_spacing.then_some((
                look.space_before,
                look.space_after,
                look.line_spacing,
                look.font_size,
            )),
            indents: has_other_indents.then(|| indents_of(look)),
            alignment: differs(&|beneath| beneath.alignment.shown() == look.alignment.shown())
                .then_some(look.alignment.shown()),
            ..Self::default()
        }
    }
}

fn indents_of(look: &ParagraphLook) -> Indents {
    Indents {
        start: look.indent_start,
        end: look.indent_end,
        first_line: look.first_line_indent,
    }
}

#[derive(Clone, Debug, Default)]
pub struct TextFormat {
    pub style: Option<String>,
    pub font: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub all_caps: Option<bool>,
    pub small_caps: Option<bool>,
    pub is_struck: Option<bool>,
    pub color: Option<Rgb>,
    pub letter_spacing: Option<f64>,
    pub size: Option<f64>,
    pub underline: Option<bool>,
    pub background: Option<Rgb>,
    pub is_raised: Option<bool>,
    pub language: Option<String>,
}

impl TextFormat {
    pub fn of_paragraph(look: &ParagraphLook, beneath: Option<&ParagraphLook>) -> Self {
        let own = |value: fn(&ParagraphLook) -> bool| {
            let is_same = beneath.is_some_and(|beneath| value(beneath) == value(look));
            (!is_same).then(|| value(look))
        };
        let is_other = |is_same: bool| beneath.is_none() || !is_same;
        let same = |value: fn(&ParagraphLook) -> f64| {
            beneath.is_some_and(|beneath| value(beneath) == value(look))
        };
        let has_same_font = beneath.is_some_and(|beneath| beneath.font_family == look.font_family);
        Self {
            font: is_other(has_same_font).then(|| look.font_family.to_string()),
            bold: own(|look| look.bold),
            italic: own(|look| look.italic),
            underline: own(|look| look.underline),
            all_caps: own(|look| look.all_caps),
            small_caps: own(|look| look.small_caps),
            letter_spacing: is_other(same(|look| look.letter_spacing))
                .then_some(look.letter_spacing),
            size: is_other(same(|look| look.font_size)).then_some(look.font_size),
            ..Self::default()
        }
    }

    pub fn of_characters(look: &CharacterLook, beneath: &CharacterLook) -> Self {
        let own = |wanted: Look| {
            let is_on = look.look.contains(wanted);
            (is_on != beneath.look.contains(wanted)).then_some(is_on)
        };
        let marks = look.under(&Marks::default());
        let format = Self::of_marks(&marks);
        Self {
            bold: own(Look::BOLD),
            italic: own(Look::ITALIC),
            underline: own(Look::UNDERLINE),
            all_caps: own(Look::ALL_CAPS),
            small_caps: own(Look::SMALL_CAPS),
            is_struck: own(Look::STRIKETHROUGH),
            letter_spacing: (look.letter_spacing != beneath.letter_spacing)
                .then_some(look.letter_spacing),
            ..format
        }
    }

    pub fn of_marks(marks: &Marks) -> Self {
        let has = |look| marks.look.contains(look).then_some(true);
        let is_raised = if marks.look.contains(Look::SUPERSCRIPT) {
            Some(true)
        } else {
            marks.look.contains(Look::SUBSCRIPT).then_some(false)
        };
        Self {
            style: None,
            font: marks.font.as_deref().map(str::to_owned),
            bold: has(Look::BOLD),
            italic: has(Look::ITALIC),
            all_caps: has(Look::ALL_CAPS),
            small_caps: has(Look::SMALL_CAPS),
            is_struck: has(Look::STRIKETHROUGH),
            color: marks.color.map(|color| TEXT_COLORS.printed(color)),
            letter_spacing: None,
            size: marks.size_tenths.map(|tenths| f64::from(tenths) / 10.0),
            underline: has(Look::UNDERLINE),
            background: marks.highlight.map(|color| HIGHLIGHT_COLORS.printed(color)),
            is_raised,
            language: marks.language.as_deref().map(str::to_owned),
        }
    }

    pub fn shown_as(
        styles: &ResolvedStyles,
        node: &Node,
        (marks, boxed): (&Marks, &Marks),
        own_style: Option<&str>,
        link_style: Option<&str>,
    ) -> Self {
        let is_linked = link_style.is_some();
        let styled = marks.style.and_then(|style| styles.character(style));
        let styled_font = styled.and_then(|look| look.font.as_ref());
        let styled_size = styled.and_then(|look| look.size_tenths);
        let styled_color = styled.and_then(|look| look.color);
        let boxed_font = boxed.font.clone().filter(|_| styled_font.is_none());
        let shown = Marks {
            look: boxed.look.with(marks.look),
            font: marks.font.clone().or(boxed_font),
            size_tenths: marks
                .size_tenths
                .or(boxed.size_tenths.filter(|_| styled_size.is_none())),
            color: marks
                .color
                .or(boxed.color.filter(|_| styled_color.is_none() && !is_linked)),
            ..marks.clone()
        };
        let mut format = Self::of_marks(&shown);
        format.style = own_style.or(link_style).map(str::to_owned);
        if let Some(styled) = styled {
            let look = styles.paragraph_of(node);
            for (wanted, is_in_paragraph, own) in [
                (Look::BOLD, look.bold, &mut format.bold),
                (Look::ITALIC, look.italic, &mut format.italic),
                (Look::ALL_CAPS, look.all_caps, &mut format.all_caps),
                (Look::SMALL_CAPS, look.small_caps, &mut format.small_caps),
            ] {
                if is_in_paragraph && styled.look.contains(wanted) {
                    *own = Some(true);
                }
            }
        }
        format
    }
}

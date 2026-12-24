use super::boxes::BoxStyleKind;
use super::character::CharacterStyleKind;
use super::paragraph::ParagraphStyleKind;
use super::{
    BorderLine, BoxChanges, BoxEdge, BoxStyleRef, CharacterChanges, LineSpacing, LineSpacingRule,
    LineStyle, ParagraphChanges, PartLines, PartLook, Shading, StyleFamily, StyleKind, Styles,
    TablePart, TableStyle, TableStyles,
};
use crate::{Alignment, CharacterStyleRef, ColorChoice, Id, Look, MAX_TEXT_COLUMNS, Rgb, StyleRef};
use serde_json::{Map, Value, json};
use std::sync::Arc;

pub const LOOK_NAMES: [(Look, &str); 8] = [
    (Look::BOLD, "bold"),
    (Look::ITALIC, "italic"),
    (Look::UNDERLINE, "underline"),
    (Look::ALL_CAPS, "allCaps"),
    (Look::SMALL_CAPS, "smallCaps"),
    (Look::STRIKETHROUGH, "strikethrough"),
    (Look::SUPERSCRIPT, "superscript"),
    (Look::SUBSCRIPT, "subscript"),
];

pub const MAX_STYLES_READ: usize = 1000;

const LINE_STYLES: [LineStyle; 5] = [
    LineStyle::None,
    LineStyle::Solid,
    LineStyle::Dashed,
    LineStyle::Dotted,
    LineStyle::Double,
];

const NO_SHADING: &str = "none";
const MAX_BORDER_WIDTH: f64 = 20.0;
const TEXT_SIZES: [f64; 2] = [4.0, 400.0];
const TENTHS: f64 = 10.0;

impl Styles {
    pub fn to_json(&self) -> Value {
        let mut saved = Map::new();
        saved.insert("styles".to_owned(), written_family(&self.paragraphs).into());
        for (name, styles) in [
            ("characterStyles", written_family(&self.characters)),
            ("boxStyles", written_family(&self.boxes)),
            ("tableStyles", written_tables(&self.tables)),
        ] {
            if !styles.is_empty() {
                saved.insert(name.to_owned(), styles.into());
            }
        }
        saved.into()
    }

    pub fn from_json(value: &Value) -> Self {
        Self {
            paragraphs: read_family(&value["styles"]),
            characters: read_family(&value["characterStyles"]),
            boxes: read_family(&value["boxStyles"]),
            tables: read_tables(&value["tableStyles"]),
        }
    }
}

trait Written: StyleKind {
    fn key_name(key: Self::Key) -> String;
    fn key_from_name(name: &str) -> Option<Self::Key>;
    fn write(changes: &Self::Changes) -> Value;
    fn read(changes: &Value) -> Self::Changes;
}

fn written_family<K: Written>(family: &StyleFamily<K>) -> Vec<Value> {
    let is_changed = |key: &K::Key| {
        K::is_own(*key)
            || !family.contains(*key)
            || family.changes(*key) != Some(&K::Changes::default())
    };
    let keys = family.keys().chain(family.removed_built_ins());
    keys.filter(is_changed)
        .map(|key| {
            let changes = family.changes(key).cloned().unwrap_or_default();
            let mut entry = json!({ "style": K::key_name(key), "changes": K::write(&changes) });
            if K::is_own(key) {
                entry["name"] = family.name(key).into();
                entry["basedOn"] = family
                    .based_on(key)
                    .map(K::key_name)
                    .unwrap_or_default()
                    .into();
            } else if !family.contains(key) {
                entry["removed"] = true.into();
            }
            entry
        })
        .collect()
}

fn read_family<K: Written>(list: &Value) -> StyleFamily<K> {
    let mut family = StyleFamily::default();
    let entries: Vec<(K::Key, &Value)> = entries_of(list)
        .filter_map(|entry| Some((K::key_from_name(entry["style"].as_str()?)?, entry)))
        .collect();
    for (key, entry) in &entries {
        family.add(*key, entry["name"].as_str().unwrap_or_default(), None);
        family.set_changes(*key, K::read(&entry["changes"]));
    }
    for (key, entry) in &entries {
        if let Some(base) = entry["basedOn"].as_str().and_then(K::key_from_name) {
            family.set_based_on(*key, Some(base));
        }
    }
    for (key, entry) in &entries {
        if !K::is_own(*key) && entry["removed"] == true {
            family.remove(*key);
        }
    }
    family
}

fn entries_of(list: &Value) -> impl Iterator<Item = &Value> {
    let entries = list.as_array().into_iter().flatten();
    entries.take(MAX_STYLES_READ)
}

#[derive(Default)]
struct Fields(Map<String, Value>);

impl Fields {
    fn add(&mut self, name: &str, value: Option<impl Into<Value>>) {
        if let Some(value) = value {
            self.0.insert(name.to_owned(), value.into());
        }
    }

    fn add_color(&mut self, name: &str, color: Option<Option<ColorChoice>>) {
        let written = |color: ColorChoice| color.text().into_owned();
        self.add(
            name,
            color.map(|color| color.map(written).unwrap_or_default()),
        );
    }

    fn add_text(&mut self, name: &str, text: &Option<Option<Arc<str>>>) {
        self.add(
            name,
            text.as_ref()
                .map(|text| text.as_deref().unwrap_or_default()),
        );
    }

    fn add_size(&mut self, tenths: Option<Option<u16>>) {
        let points = |tenths: Option<u16>| f64::from(tenths.unwrap_or(0)) / TENTHS;
        self.add("fontSize", tenths.map(points));
    }
}

fn read_color(value: &Value) -> Option<Option<ColorChoice>> {
    match value.as_str()? {
        "" => Some(None),
        text => ColorChoice::from_text(text).map(Some),
    }
}

fn read_text(value: &Value) -> Option<Option<Arc<str>>> {
    let text = value.as_str()?;
    Some((!text.is_empty()).then(|| text.into()))
}

fn read_font(value: &Value) -> Option<Option<Arc<str>>> {
    let family = value.as_str()?.trim();
    Some((!family.is_empty()).then(|| family.into()))
}

fn read_size(value: &Value) -> Option<Option<u16>> {
    let points = value.as_f64()?;
    let [smallest, largest] = TEXT_SIZES;
    let tenths = (points.clamp(smallest, largest) * TENTHS).round() as u16;
    Some((points > 0.0).then_some(tenths))
}

impl Written for ParagraphStyleKind {
    fn key_name(key: StyleRef) -> String {
        key.name().into_owned()
    }

    fn key_from_name(name: &str) -> Option<StyleRef> {
        StyleRef::from_name(name)
    }

    fn write(changes: &ParagraphChanges) -> Value {
        let ParagraphChanges {
            font_family,
            font_size,
            bold,
            italic,
            underline,
            all_caps,
            small_caps,
            letter_spacing,
            line_spacing,
            space_before,
            space_after,
            indent_start,
            indent_end,
            first_line_indent,
            alignment,
            columns,
            starts_page,
            keep_with_next,
        } = changes;
        let mut fields = Fields::default();
        fields.add("fontFamily", font_family.as_deref());
        fields.add("fontSize", *font_size);
        fields.add("bold", *bold);
        fields.add("italic", *italic);
        fields.add("underline", *underline);
        fields.add("allCaps", *all_caps);
        fields.add("smallCaps", *small_caps);
        fields.add("letterSpacing", *letter_spacing);
        fields.add(
            "lineSpacingMode",
            line_spacing.map(|spacing| spacing.rule.name()),
        );
        fields.add("lineSpacing", line_spacing.map(|spacing| spacing.value));
        fields.add("spaceBefore", *space_before);
        fields.add("spaceAfter", *space_after);
        fields.add("indentStart", *indent_start);
        fields.add("indentEnd", *indent_end);
        fields.add("firstLineIndent", *first_line_indent);
        fields.add("alignment", alignment.map(Alignment::name));
        fields.add("columns", *columns);
        fields.add("startsPage", *starts_page);
        fields.add("keepWithNext", *keep_with_next);
        fields.0.into()
    }

    fn read(changes: &Value) -> ParagraphChanges {
        let flag = |name: &str| changes[name].as_bool();
        let number = |name: &str| changes[name].as_f64();
        let text = |name: &str| changes[name].as_str();
        let rule = text("lineSpacingMode").and_then(LineSpacingRule::from_name);
        let alignment = text("alignment").and_then(Alignment::from_name);
        ParagraphChanges {
            font_family: text("fontFamily").map(Arc::from),
            font_size: number("fontSize"),
            bold: flag("bold"),
            italic: flag("italic"),
            underline: flag("underline"),
            all_caps: flag("allCaps"),
            small_caps: flag("smallCaps"),
            letter_spacing: number("letterSpacing"),
            line_spacing: rule
                .zip(number("lineSpacing"))
                .map(|(rule, value)| LineSpacing { rule, value }),
            space_before: number("spaceBefore"),
            space_after: number("spaceAfter"),
            indent_start: number("indentStart"),
            indent_end: number("indentEnd"),
            first_line_indent: number("firstLineIndent"),
            alignment: alignment.filter(|choice| *choice != Alignment::ExplicitStart),
            columns: number("columns").map(whole_columns),
            starts_page: flag("startsPage"),
            keep_with_next: flag("keepWithNext"),
        }
    }
}

fn whole_columns(columns: f64) -> u8 {
    if columns.fract() == 0.0 {
        columns.clamp(0.0, MAX_TEXT_COLUMNS.into()) as u8
    } else {
        0
    }
}

impl Written for CharacterStyleKind {
    fn key_name(key: CharacterStyleRef) -> String {
        key.name().into_owned()
    }

    fn key_from_name(name: &str) -> Option<CharacterStyleRef> {
        CharacterStyleRef::from_name(name)
    }

    fn write(changes: &CharacterChanges) -> Value {
        let CharacterChanges {
            added,
            removed,
            font,
            size_tenths,
            color,
            highlight,
            letter_spacing,
        } = changes;
        let mut fields = Fields::default();
        for (look, name) in LOOK_NAMES {
            let is_added = added.contains(look);
            fields.add(
                name,
                (is_added || removed.contains(look)).then_some(is_added),
            );
        }
        fields.add_text("fontFamily", font);
        fields.add_size(*size_tenths);
        fields.add_color("color", *color);
        fields.add_color("highlight", *highlight);
        fields.add("letterSpacing", *letter_spacing);
        fields.0.into()
    }

    fn read(changes: &Value) -> CharacterChanges {
        let looks_that_are = |wanted: bool| {
            let named = LOOK_NAMES.into_iter();
            let chosen = named.filter(|(_, name)| changes[*name] == wanted);
            chosen.fold(Look::default(), |looks, (look, _)| looks.united_with(look))
        };
        CharacterChanges {
            added: looks_that_are(true),
            removed: looks_that_are(false),
            font: read_text(&changes["fontFamily"]),
            size_tenths: read_size(&changes["fontSize"]),
            color: read_color(&changes["color"]),
            highlight: read_color(&changes["highlight"]),
            letter_spacing: changes["letterSpacing"].as_f64(),
        }
    }
}

impl Written for BoxStyleKind {
    fn key_name(key: BoxStyleRef) -> String {
        key.name().into_owned()
    }

    fn key_from_name(name: &str) -> Option<BoxStyleRef> {
        BoxStyleRef::from_name(name)
    }

    fn write(changes: &BoxChanges) -> Value {
        let BoxChanges {
            background,
            edge,
            edge_color,
            labelled,
            label,
            label_color,
            font,
            size_tenths,
            bold,
            italic,
            text_color,
        } = changes;
        let mut fields = Fields::default();
        fields.add_color("background", *background);
        fields.add("edge", edge.map(BoxEdge::name));
        fields.add_color("edgeColor", *edge_color);
        fields.add("labelled", *labelled);
        fields.add_text("label", label);
        fields.add_color("labelColor", *label_color);
        fields.add_text("fontFamily", font);
        fields.add_size(*size_tenths);
        fields.add("bold", *bold);
        fields.add("italic", *italic);
        fields.add_color("color", *text_color);
        fields.0.into()
    }

    fn read(changes: &Value) -> BoxChanges {
        let flag = |name: &str| changes[name].as_bool();
        let color = |name: &str| read_color(&changes[name]);
        BoxChanges {
            background: color("background"),
            edge: changes["edge"].as_str().and_then(BoxEdge::from_name),
            edge_color: color("edgeColor"),
            labelled: flag("labelled"),
            label: read_text(&changes["label"]),
            label_color: color("labelColor"),
            font: read_font(&changes["fontFamily"]),
            size_tenths: read_size(&changes["fontSize"]),
            bold: flag("bold"),
            italic: flag("italic"),
            text_color: color("color"),
        }
    }
}

fn written_tables(tables: &TableStyles) -> Vec<Value> {
    let own = tables.own();
    own.map(|id| {
        let key = id.to_string();
        let style = tables.style(&key);
        let parts: Map<String, Value> = TablePart::ALL
            .into_iter()
            .filter(|part| *style.own(*part) != PartLook::default())
            .map(|part| (part.name().to_owned(), written_part(style.own(part))))
            .collect();
        json!({
            "id": key,
            "name": tables.name(id),
            "header": style.header,
            "striped": style.striped,
            "parts": parts,
        })
    })
    .collect()
}

fn read_tables(list: &Value) -> TableStyles {
    let mut tables = TableStyles::default();
    for entry in entries_of(list) {
        let Some(id) = entry["id"].as_str().and_then(Id::parse) else {
            continue;
        };
        let mut style = TableStyle::default();
        style.header = entry["header"] == true;
        style.striped = entry["striped"] == true;
        for part in TablePart::ALL {
            *style.own_mut(part) = read_part(&entry["parts"][part.name()]);
        }
        tables.add(id, entry["name"].as_str().unwrap_or_default(), style);
    }
    tables
}

fn written_part(part: &PartLook) -> Value {
    let PartLook {
        shading,
        bold,
        italic,
        lines,
    } = part;
    let PartLines {
        top,
        right,
        bottom,
        left,
        inside_horizontal,
        inside_vertical,
    } = lines;
    let mut fields = Fields::default();
    fields.add("shading", shading.map(written_shading));
    fields.add("bold", bold.then_some(true));
    fields.add("italic", italic.then_some(true));
    let mut borders = Fields::default();
    borders.add("top", top.map(written_border));
    borders.add("right", right.map(written_border));
    borders.add("bottom", bottom.map(written_border));
    borders.add("left", left.map(written_border));
    borders.add("insideHorizontal", inside_horizontal.map(written_border));
    borders.add("insideVertical", inside_vertical.map(written_border));
    fields.add("lines", (!borders.0.is_empty()).then_some(borders.0));
    fields.0.into()
}

fn read_part(part: &Value) -> PartLook {
    let line = |name: &str| part["lines"][name].as_str().and_then(read_border);
    PartLook {
        shading: part["shading"].as_str().and_then(read_shading),
        bold: part["bold"] == true,
        italic: part["italic"] == true,
        lines: PartLines {
            top: line("top"),
            right: line("right"),
            bottom: line("bottom"),
            left: line("left"),
            inside_horizontal: line("insideHorizontal"),
            inside_vertical: line("insideVertical"),
        },
    }
}

fn written_shading(shading: Shading) -> String {
    match shading {
        Shading::None => NO_SHADING.to_owned(),
        Shading::Color(color) => color.text().into_owned(),
    }
}

fn read_shading(text: &str) -> Option<Shading> {
    if text == NO_SHADING {
        return Some(Shading::None);
    }
    ColorChoice::from_text(text).map(Shading::Color)
}

fn line_style_name(style: LineStyle) -> &'static str {
    match style {
        LineStyle::None => "none",
        LineStyle::Solid => "solid",
        LineStyle::Dashed => "dashed",
        LineStyle::Dotted => "dotted",
        LineStyle::Double => "double",
    }
}

fn written_border(line: BorderLine) -> String {
    let name = line_style_name(line.style);
    if line.style == LineStyle::None {
        return name.to_owned();
    }
    let width = line.width.clamp(0.0, MAX_BORDER_WIDTH);
    let color = line.color.map(|color| format!(" {}", color.text()));
    format!("{name} {width:.2}{}", color.unwrap_or_default())
}

fn read_border(text: &str) -> Option<BorderLine> {
    let mut words = text.split(' ');
    let name = words.next()?;
    let mut known = LINE_STYLES.into_iter();
    let style = known.find(|style| line_style_name(*style) == name)?;
    let none = BorderLine {
        style,
        width: 0.0,
        color: None,
    };
    if style == LineStyle::None {
        return Some(none);
    }
    let width = words.next().and_then(|width| width.parse::<f64>().ok());
    let width = width.filter(|width| width.is_finite() && *width >= 0.0);
    Some(BorderLine {
        width: width.unwrap_or(0.0).min(MAX_BORDER_WIDTH),
        color: words.next().and_then(Rgb::from_text),
        ..none
    })
}

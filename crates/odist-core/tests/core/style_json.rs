use odist_core::style::{
    BorderLine, BoxChanges, BoxEdge, BoxStyleRef, CharacterChanges, LOOK_NAMES, LineSpacing,
    LineSpacingRule, LineStyle, MAX_STYLES_READ, ParagraphChanges, PartLook, Shading,
    StyleSettings, Styles, TabKind, TabStop, TabStops, TablePart, TableStyle,
};
use odist_core::{Alignment, CharacterStyleRef, ColorChoice, Id, Look, NamedColor, Rgb, StyleRef};
use proptest::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

const REMARK: &str = "32a987fe-26a6-5f73-82c1-7e0a1da877c1";
const KEY: &str = "0eb500a3-2304-52a5-bf5c-ec6e7a245863";
const TRY_IT: &str = "d4f1cf95-54c9-57a3-82e4-afb27aaf869a";

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

fn sample() -> Value {
    json!({
        "styles": [{
            "style": format!("custom:{REMARK}"),
            "name": "Remark",
            "basedOn": "Body",
            "changes": {"italic": true, "alignment": "center", "spaceBefore": 6, "spaceAfter": 12},
        }],
        "characterStyles": [{
            "style": format!("custom:{KEY}"),
            "name": "Key",
            "basedOn": "",
            "changes": {"highlight": "grey"},
        }],
        "boxStyles": [{
            "style": format!("custom:{TRY_IT}"),
            "name": "Try it",
            "basedOn": "tip",
            "changes": {"label": "Try it"},
        }],
    })
}

fn as_floats(value: &Value) -> Value {
    match value {
        Value::Number(number) => json!(number.as_f64()),
        Value::Array(values) => values.iter().map(as_floats).collect(),
        Value::Object(entries) => {
            let entries = entries.iter();
            entries
                .map(|(name, value)| (name.clone(), as_floats(value)))
                .collect()
        }
        value => value.clone(),
    }
}

fn read_again(styles: &Styles) -> Styles {
    let text = styles.to_json().to_string();
    Styles::from_json(&serde_json::from_str(&text).unwrap())
}

#[test]
fn styles_of_a_template_replace_all_but_the_own_ones_it_does_not_know() {
    let (remark, key) = (id(REMARK), id(KEY));
    let bold = |name: &str| json!({ "style": name, "changes": { "bold": true } });
    let mut project = sample();
    project["styles"]
        .as_array_mut()
        .unwrap()
        .extend([bold("Quote"), bold("Body")]);
    project["tableStyles"] = json!([{ "id": KEY, "name": "Mine" }]);
    let project = Styles::from_json(&project);
    let template = Styles::from_json(&json!({
        "styles": [
            { "style": "Body", "changes": { "italic": true } },
            { "style": format!("custom:{REMARK}"), "name": "Aside", "basedOn": "Body", "changes": {} },
        ],
    }));
    let both = template.with_own_styles_of(&project);
    let body = both.paragraphs.look(StyleRef::Body).unwrap();
    assert!(body.italic && !body.bold);
    let usual = Styles::default().paragraphs.look(StyleRef::Quote);
    assert_ne!(project.paragraphs.look(StyleRef::Quote), usual);
    assert_eq!(
        both.paragraphs.changes(StyleRef::Quote),
        template.paragraphs.changes(StyleRef::Quote)
    );
    let remark = both.paragraphs.name(StyleRef::Custom(remark));
    assert_eq!(remark.as_deref(), Some("Aside"));
    let key = both.characters.name(CharacterStyleRef::Custom(key));
    assert_eq!(key.as_deref(), Some("Key"));
    assert!(both.boxes.look(BoxStyleRef::Custom(id(TRY_IT))).is_some());
    assert_eq!(both.tables, project.tables);
    assert_eq!(template.with_own_styles_of(&both), both);
}

#[test]
fn the_styles_of_the_sample_project_are_read_and_written() {
    let styles = Styles::from_json(&sample());
    let remark = StyleRef::Custom(id(REMARK));
    let look = styles.paragraphs.look(remark).unwrap();
    assert_eq!(styles.paragraphs.name(remark).as_deref(), Some("Remark"));
    assert_eq!(styles.paragraphs.based_on(remark), Some(StyleRef::Body));
    assert!(look.italic);
    assert_eq!(look.alignment, Alignment::Center);
    assert_eq!((look.space_before, look.space_after), (6.0, 12.0));

    let key = CharacterStyleRef::Custom(id(KEY));
    let grey = Some(ColorChoice::Named(NamedColor::Grey));
    assert_eq!(styles.characters.look(key).unwrap().highlight, grey);
    assert_eq!(styles.characters.based_on(key), None);

    let try_it = BoxStyleRef::Custom(id(TRY_IT));
    assert_eq!(styles.boxes.based_on(try_it), Some(BoxStyleRef::Tip));
    assert_eq!(
        styles.boxes.look(try_it).unwrap().label.as_deref(),
        Some("Try it")
    );
    assert_eq!(as_floats(&styles.to_json()), as_floats(&sample()));
}

#[test]
fn unchanged_styles_are_not_written() {
    assert_eq!(Styles::default().to_json(), json!({"styles": []}));
    assert_eq!(Styles::from_json(&json!({"styles": []})), Styles::default());
}

#[test]
fn removed_styles_stay_removed_and_keep_their_changes() {
    let mut styles = Styles::default();
    let changes = ParagraphChanges {
        starts_page: Some(true),
        ..ParagraphChanges::default()
    };
    styles.paragraphs.set_changes(StyleRef::Title, changes);
    styles.paragraphs.remove(StyleRef::Title);
    styles.characters.remove(CharacterStyleRef::Strong);
    styles.boxes.remove(BoxStyleRef::Sidebar);
    assert_eq!(
        styles.to_json(),
        json!({
            "styles": [{"style": "Title", "changes": {"startsPage": true}, "removed": true}],
            "characterStyles": [{"style": "Strong", "changes": {}, "removed": true}],
            "boxStyles": [{"style": "sidebar", "changes": {}, "removed": true}],
        })
    );
    let mut again = read_again(&styles);
    assert_eq!(again, styles);
    assert!(again.paragraphs.restore(StyleRef::Title));
    assert!(again.paragraphs.look(StyleRef::Title).unwrap().starts_page);
}

#[test]
fn styles_may_stand_before_their_base_and_on_a_removed_one() {
    let [one, two] = [Id::generate(), Id::generate()].map(StyleRef::Custom);
    let entry =
        |style: StyleRef, base: &str| json!({"style": style.name(), "name": "x", "basedOn": base});
    let styles = Styles::from_json(&json!({"styles": [
        entry(one, &two.name()),
        entry(two, "Quote"),
        {"style": "Quote", "removed": true},
    ]}));
    assert_eq!(styles.paragraphs.based_on(one), Some(two));
    assert_eq!(styles.paragraphs.based_on(two), Some(StyleRef::Quote));
    assert_eq!(styles.paragraphs.name(two).as_deref(), Some("x 2"));
    assert_eq!(read_again(&styles), styles);
}

#[test]
fn table_styles_are_read_by_their_words() {
    let mut style = TableStyle::default();
    style.header = true;
    style.own_mut(TablePart::Whole).lines.inside_vertical = Some(BorderLine {
        style: LineStyle::Dotted,
        width: 2.25,
        color: None,
    });
    style.own_mut(TablePart::Whole).lines.top = Some(BorderLine {
        style: LineStyle::Double,
        width: 0.5,
        color: Rgb::from_text("#1f5fbf"),
    });
    *style.own_mut(TablePart::HeaderRow) = PartLook {
        shading: Some(Shading::None),
        bold: true,
        italic: true,
        ..PartLook::default()
    };
    let mut styles = Styles::default();
    let own = Id::generate();
    styles.tables.add(own, "Prices", style.clone());
    styles
        .tables
        .add(Id::generate(), "Prices", TableStyle::default());
    let written = styles.to_json();
    assert_eq!(
        written["tableStyles"][0],
        json!({
            "id": own.to_string(),
            "name": "Prices",
            "header": true,
            "striped": false,
            "parts": {
                "whole": {"lines": {"top": "double 0.50 #1f5fbf", "insideVertical": "dotted 2.25"}},
                "header": {"shading": "none", "bold": true, "italic": true},
            },
        })
    );
    assert_eq!(written["tableStyles"][1]["name"], "Prices 2");
    let again = read_again(&styles);
    assert_eq!(again, styles);
    assert_eq!(**again.tables.style(&own.to_string()), style);
}

#[test]
fn damaged_values_count_as_missing() {
    for damaged in [
        json!(null),
        json!([]),
        json!({"styles": 5, "characterStyles": {}, "boxStyles": "x", "tableStyles": [7]}),
        json!({"styles": [7, {}, {"style": "Epigraph"}, {"style": "custom:x"}, {"style": "Body", "changes": 4}]}),
        json!({"styles": [{"style": "Body", "removed": true, "basedOn": "Title"}]}),
        json!({"styles": [{"style": "Body", "changes": {
            "bold": 1, "fontSize": "12", "alignment": "spiral", "lineSpacing": 14, "columns": "2",
        }}]}),
        json!({"styles": [{"style": "Body", "changes": {"alignment": "explicit-start", "lineSpacingMode": "loose", "lineSpacing": 1}}]}),
        json!({"characterStyles": [{"style": "Code", "changes": {"color": "blueish", "fontFamily": 1, "bold": "yes"}}]}),
        json!({"boxStyles": [{"style": "note", "removed": true, "changes": {"edge": "wavy", "background": "blueish"}}]}),
        json!({"tableStyles": [{"id": "x", "name": "a"}]}),
    ] {
        assert_eq!(Styles::from_json(&damaged), Styles::default(), "{damaged}");
    }
}

#[test]
fn values_out_of_range_are_limited() {
    let own = Id::generate();
    let styles = Styles::from_json(&json!({
        "styles": [{"style": "Body", "changes": {"fontSize": 500, "columns": 9, "spaceAfter": -3}}],
        "characterStyles": [{"style": "Code", "changes": {"fontSize": 1e300, "superscript": true, "subscript": true}}],
        "boxStyles": [{"style": "note", "changes": {"fontSize": 0, "label": "a\nb"}}],
        "tableStyles": [{"id": own.to_string(), "parts": {"whole": {"shading": "x", "lines": {
            "top": "solid 900", "left": "solid -1", "right": "solid NaN #12", "bottom": "wavy 1",
        }}}}],
    }));
    let body = styles.paragraphs.look(StyleRef::Body).unwrap();
    assert_eq!(
        (body.font_size, body.columns, body.space_after),
        (96.0, 3, 0.0)
    );
    let code = styles.characters.look(CharacterStyleRef::Code).unwrap();
    assert_eq!(
        (code.size_tenths, code.look),
        (Some(4000), Look::SUPERSCRIPT)
    );
    let note = styles.boxes.changes(BoxStyleRef::Note).unwrap();
    assert_eq!(
        (note.size_tenths, note.label.clone()),
        (Some(None), Some(Some("a b".into())))
    );
    let lines = &styles
        .tables
        .style(&own.to_string())
        .own(TablePart::Whole)
        .lines;
    let widths = [lines.top, lines.left, lines.right].map(|line| line.unwrap().width);
    assert_eq!((widths, lines.bottom), ([20.0, 0.0, 0.0], None));
}

#[test]
fn a_circle_of_styles_is_broken() {
    let [one, two] = [Id::generate(), Id::generate()].map(StyleRef::Custom);
    let entry = |style: StyleRef, base: StyleRef| json!({"style": style.name(), "name": "x", "basedOn": base.name()});
    let styles =
        Styles::from_json(&json!({"styles": [entry(one, two), entry(two, one), entry(one, one)]}));
    assert_eq!(styles.paragraphs.based_on(one), Some(two));
    assert_eq!(styles.paragraphs.based_on(two), Some(StyleRef::Body));
}

fn colors() -> impl Strategy<Value = Option<ColorChoice>> {
    let exact = any::<(u8, u8, u8)>().prop_map(|(red, green, blue)| Rgb { red, green, blue });
    prop::option::of(prop_oneof![
        prop::sample::select(NamedColor::ALL.to_vec()).prop_map(ColorChoice::Named),
        exact.prop_map(ColorChoice::Exact),
    ])
}

fn change<T: Clone + std::fmt::Debug>(
    values: impl Strategy<Value = T>,
) -> impl Strategy<Value = Option<T>> {
    prop::option::of(values)
}

fn fonts() -> impl Strategy<Value = Option<Arc<str>>> {
    prop::option::of("[a-zé\"]{1,5}").prop_map(|name| name.map(Arc::from))
}

fn tab_stops() -> impl Strategy<Value = TabStops> {
    let kind = prop::sample::select(TabKind::ALL.to_vec());
    let stop = (-10.0..2000.0, kind).prop_map(|(at, kind)| TabStop { at, kind });
    prop::collection::vec(stop, 0..5).prop_map(TabStops::new)
}

fn paragraph_changes() -> impl Strategy<Value = ParagraphChanges> {
    let rule = prop::sample::select(LineSpacingRule::ALL.to_vec());
    let spacing = (rule, -10.0..300.0).prop_map(|(rule, value)| LineSpacing { rule, value });
    let alignment = prop::sample::select(Alignment::ALL.to_vec());
    (
        prop::collection::vec(change(-300.0..500.0), 7),
        prop::collection::vec(any::<Option<bool>>(), 7),
        change(spacing),
        change(alignment),
        change(0_u8..5),
        fonts(),
        change(tab_stops()),
    )
        .prop_map(
            |(numbers, flags, line_spacing, alignment, columns, font_family, tab_stops)| {
                ParagraphChanges {
                    font_family,
                    font_size: numbers[0],
                    bold: flags[0],
                    italic: flags[1],
                    underline: flags[2],
                    all_caps: flags[3],
                    small_caps: flags[4],
                    letter_spacing: numbers[1],
                    line_spacing,
                    space_before: numbers[2],
                    space_after: numbers[3],
                    indent_start: numbers[4],
                    indent_end: numbers[5],
                    first_line_indent: numbers[6],
                    tab_stops,
                    alignment,
                    columns,
                    starts_page: flags[5],
                    keep_with_next: flags[6],
                }
            },
        )
}

fn character_changes() -> impl Strategy<Value = CharacterChanges> {
    let looks = || {
        let all = LOOK_NAMES.map(|(look, _)| look).to_vec();
        prop::sample::subsequence(all, 0..=8)
            .prop_map(|looks| looks.into_iter().fold(Look::default(), Look::with))
    };
    let size = change(prop::option::of(0_u16..5000));
    let colors = (change(colors()), change(colors()));
    (
        looks(),
        looks(),
        change(fonts()),
        size,
        colors,
        change(-10.0..30.0),
    )
        .prop_map(
            |(added, removed, font, size_tenths, (color, highlight), letter_spacing)| {
                CharacterChanges {
                    added,
                    removed,
                    font,
                    size_tenths,
                    color,
                    highlight,
                    letter_spacing,
                }
            },
        )
}

fn box_changes() -> impl Strategy<Value = BoxChanges> {
    let edge = prop::sample::select(BoxEdge::ALL.to_vec());
    let size = change(prop::option::of(0_u16..5000));
    let flags = any::<[Option<bool>; 3]>();
    let colors = prop::collection::vec(change(colors()), 4);
    (
        colors,
        change(edge),
        change(fonts()),
        change(fonts()),
        size,
        flags,
    )
        .prop_map(
            |(colors, edge, label, font, size_tenths, [labelled, bold, italic])| BoxChanges {
                background: colors[0],
                edge,
                edge_color: colors[1],
                labelled,
                label,
                label_color: colors[2],
                font,
                size_tenths,
                bold,
                italic,
                text_color: colors[3],
            },
        )
}

fn table_styles() -> impl Strategy<Value = TableStyle> {
    let drawn = [
        LineStyle::Solid,
        LineStyle::Dashed,
        LineStyle::Dotted,
        LineStyle::Double,
    ];
    let rgb = any::<Option<(u8, u8, u8)>>()
        .prop_map(|color| color.map(|(red, green, blue)| Rgb { red, green, blue }));
    let line = (prop::sample::select(drawn.to_vec()), 0_u16..=2000, rgb).prop_map(
        |(style, hundredths, color)| BorderLine {
            style,
            width: f64::from(hundredths) / 100.0,
            color,
        },
    );
    let none = Just(BorderLine {
        style: LineStyle::None,
        width: 0.0,
        color: None,
    });
    let lines = prop::collection::vec(change(prop_oneof![4 => line, 1 => none]), 6);
    let shading = change(colors().prop_map(|color| color.map_or(Shading::None, Shading::Color)));
    let part =
        (shading, any::<(bool, bool)>(), lines).prop_map(|(shading, (bold, italic), lines)| {
            let mut part = PartLook {
                shading,
                bold,
                italic,
                ..PartLook::default()
            };
            part.lines.top = lines[0];
            part.lines.right = lines[1];
            part.lines.bottom = lines[2];
            part.lines.left = lines[3];
            part.lines.inside_horizontal = lines[4];
            part.lines.inside_vertical = lines[5];
            part
        });
    let parts = prop::collection::vec(prop::option::of(part), TablePart::ALL.len());
    (parts, any::<(bool, bool)>()).prop_map(|(parts, (header, striped))| {
        let mut style = TableStyle::default();
        style.header = header;
        style.striped = striped;
        for (part, look) in TablePart::ALL.into_iter().zip(parts) {
            *style.own_mut(part) = look.unwrap_or_default();
        }
        style
    })
}

fn all_styles() -> impl Strategy<Value = Styles> {
    let any_index = any::<prop::sample::Index>;
    let paragraphs = prop::collection::vec((paragraph_changes(), any::<bool>(), any_index()), 0..6);
    let characters = prop::collection::vec((character_changes(), any::<bool>(), any_index()), 0..6);
    let boxes = prop::collection::vec((box_changes(), any::<bool>(), any_index()), 0..6);
    let tables = prop::collection::vec(("[a-c]{0,1}", table_styles()), 0..4);
    let removed = any::<[Option<prop::sample::Index>; 3]>();
    (paragraphs, characters, boxes, tables, removed).prop_map(
        |(paragraphs, characters, boxes, tables, removed)| {
            let mut styles = Styles::default();
            macro_rules! fill {
                ($family:expr, $changes:expr, $own:expr, $removed:expr) => {
                    for (changes, is_own, at) in $changes {
                        let keys: Vec<_> = $family.keys().collect();
                        let mut key = *at.get(&keys);
                        if is_own {
                            let base = key;
                            key = $own(Id::generate());
                            $family.add(key, "Own", Some(base));
                        }
                        $family.set_changes(key, changes);
                    }
                    if let Some(at) = $removed {
                        let keys: Vec<_> = $family.keys().collect();
                        $family.remove(*at.get(&keys));
                    }
                };
            }
            fill!(styles.paragraphs, paragraphs, StyleRef::Custom, &removed[0]);
            fill!(
                styles.characters,
                characters,
                CharacterStyleRef::Custom,
                &removed[1]
            );
            fill!(styles.boxes, boxes, BoxStyleRef::Custom, &removed[2]);
            for (name, style) in tables {
                styles.tables.add(Id::generate(), &name, style);
            }
            styles
        },
    )
}

proptest! {
    #[test]
    fn any_styles_survive(styles in all_styles()) {
        prop_assert_eq!(read_again(&styles), styles);
    }
}

#[test]
fn no_more_styles_are_read_than_the_limit() {
    let entry = |number: usize| {
        let style = StyleRef::Custom(Id::generate());
        json!({"style": style.name(), "name": format!("Own {number}")})
    };
    let list: Vec<Value> = (0..=MAX_STYLES_READ).map(entry).collect();
    let styles = Styles::from_json(&json!({"styles": list}));
    let own = styles
        .paragraphs
        .keys()
        .filter(|key| matches!(key, StyleRef::Custom(_)));
    assert_eq!(own.count(), MAX_STYLES_READ);
}

#[test]
fn every_style_is_a_setting_of_its_own() {
    let mut styles = Styles::from_json(&sample());
    styles.paragraphs.remove(StyleRef::Quote);
    let ledger = Id::parse(REMARK).unwrap();
    styles.tables.add(ledger, "Ledger", TableStyle::default());
    let settings = styles.to_settings();
    let keys: Vec<&str> = settings.keys().map(String::as_str).collect();
    let expected = [
        format!("boxStyle/custom:{TRY_IT}"),
        format!("characterStyle/custom:{KEY}"),
        "paragraphStyle/Quote".to_owned(),
        format!("paragraphStyle/custom:{REMARK}"),
        format!("tableStyle/{REMARK}"),
    ];
    assert_eq!(keys, expected);
    assert_eq!(
        settings["paragraphStyle/Quote"],
        json!({"changes": {}, "removed": true})
    );
    assert_eq!(Styles::from_settings(&settings), styles);
    assert_eq!(Styles::default().to_settings(), BTreeMap::new());
}

#[test]
fn styles_are_split_without_losing_what_is_unknown() {
    let split = StyleSettings::of(&json!({
        "styles": [
            {"style": "Epigraph", "glow": [1, 2]},
            {"name": "nameless"},
            {"style": ""},
            7,
        ],
        "boxStyles": "none",
    }));
    let expected = BTreeMap::from([(
        "paragraphStyle/Epigraph".to_owned(),
        json!({"glow": [1, 2]}),
    )]);
    assert_eq!(split.settings, expected);
    assert_eq!(split.unreadable, 3);
}

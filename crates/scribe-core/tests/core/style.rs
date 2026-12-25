use crate::sample::{build, container, paragraph};
use proptest::prelude::*;
use scribe_core::style::{
    BoxChanges, BoxEdge, BoxStyleRef, BoxStyles, CharacterChanges, CharacterLook, CharacterStyles,
    LineSpacing, LineSpacingRule, ParagraphChanges, ParagraphLook, ParagraphStyles, Shading,
    TablePart, TableStyle, TableStyles, built_in_table_styles,
};
use scribe_core::{
    Alignment, CharacterStyleRef, ColorChoice, Id, Look, Marks, NamedColor, Node, NodeKind,
    StyleRef, StyleSheet, attribute,
};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::sync::Arc;

const BLUE: Option<ColorChoice> = Some(ColorChoice::Named(NamedColor::Blue));
const RED: Option<ColorChoice> = Some(ColorChoice::Named(NamedColor::Red));

fn near(one: f64, other: f64) -> bool {
    (one - other).abs() < 1e-9
}

fn own_paragraph(styles: &mut ParagraphStyles, name: &str, base: StyleRef) -> StyleRef {
    let key = StyleRef::Custom(Id::generate());
    assert!(styles.add(key, name, Some(base)));
    key
}

fn own_character(
    styles: &mut CharacterStyles,
    name: &str,
    base: Option<CharacterStyleRef>,
) -> CharacterStyleRef {
    let key = CharacterStyleRef::Custom(Id::generate());
    assert!(styles.add(key, name, base));
    key
}

fn own_box(styles: &mut BoxStyles, name: &str, base: BoxStyleRef) -> BoxStyleRef {
    let key = BoxStyleRef::Custom(Id::generate());
    assert!(styles.add(key, name, Some(base)));
    key
}

fn sized(font_size: f64) -> ParagraphChanges {
    ParagraphChanges {
        font_size: Some(font_size),
        ..ParagraphChanges::default()
    }
}

fn spaced(rule: LineSpacingRule, value: f64) -> ParagraphChanges {
    ParagraphChanges {
        line_spacing: Some(LineSpacing { rule, value }),
        ..ParagraphChanges::default()
    }
}

fn in_columns(columns: u8) -> ParagraphChanges {
    ParagraphChanges {
        columns: Some(columns),
        ..ParagraphChanges::default()
    }
}

#[test]
fn headings_follow_the_body_font_and_size_until_they_are_changed() {
    let mut styles = ParagraphStyles::default();
    let look = |styles: &ParagraphStyles, style| styles.look(style).unwrap();
    assert_eq!(look(&styles, StyleRef::Body), ParagraphLook::default());
    assert!(look(&styles, StyleRef::Heading(1)).bold);
    let size = look(&styles, StyleRef::Title).font_size;
    assert!(near(size, 12.0 * 40.0 / 18.0));
    let body = ParagraphChanges {
        font_family: Some("DejaVu Sans".into()),
        italic: Some(true),
        ..sized(24.0)
    };
    assert!(styles.set_changes(StyleRef::Body, body));
    let heading = look(&styles, StyleRef::Heading(1));
    assert_eq!(&*heading.font_family, "DejaVu Sans");
    assert!(near(heading.font_size, 24.0 * 32.0 / 18.0) && !heading.italic);
    let own = ParagraphChanges {
        font_family: Some("Noto Serif".into()),
        bold: Some(false),
        ..sized(20.0)
    };
    assert!(styles.set_changes(StyleRef::Heading(1), own));
    let changed = look(&styles, StyleRef::Heading(1));
    assert_eq!((&*changed.font_family, changed.bold), ("Noto Serif", false));
    assert_eq!(changed.font_size, 20.0);
    assert_eq!(
        &*look(&styles, StyleRef::Heading(2)).font_family,
        "DejaVu Sans"
    );
    assert!(styles.set_changes(StyleRef::Heading(1), ParagraphChanges::default()));
    assert_eq!(look(&styles, StyleRef::Heading(1)), heading);
}

#[test]
fn fixed_line_spacing_grows_with_inherited_sizes_and_stays_exact_where_it_is_set() {
    let mut styles = ParagraphStyles::default();
    let spacing = |styles: &ParagraphStyles, style| styles.look(style).unwrap().line_spacing.value;
    let exactly = |value| spaced(LineSpacingRule::Exactly, value);
    assert!(styles.set_changes(StyleRef::Body, exactly(18.0)));
    assert_eq!(spacing(&styles, StyleRef::Body), 18.0);
    assert!(near(spacing(&styles, StyleRef::Heading(1)), 32.0));
    assert!(styles.set_changes(StyleRef::Heading(1), exactly(40.0)));
    assert_eq!(spacing(&styles, StyleRef::Heading(1)), 40.0);
    let larger = own_paragraph(&mut styles, "Larger", StyleRef::Heading(1));
    let size = styles.look(larger).unwrap().font_size;
    assert!(styles.set_changes(larger, sized(size * 1.5)));
    assert!(near(spacing(&styles, larger), 60.0));
    let half = spaced(LineSpacingRule::Proportional, 1.5);
    assert!(styles.set_changes(StyleRef::Body, half));
    assert_eq!(spacing(&styles, StyleRef::Heading(2)), 1.5);
}

#[test]
fn own_styles_inherit_from_the_style_they_are_based_on() {
    let mut styles = ParagraphStyles::default();
    let quote = own_paragraph(&mut styles, "Quote", StyleRef::Body);
    let verse = own_paragraph(&mut styles, "Verse", quote);
    let italic = ParagraphChanges {
        italic: Some(true),
        ..sized(10.0)
    };
    let centred = ParagraphChanges {
        alignment: Some(Alignment::Center),
        ..ParagraphChanges::default()
    };
    assert!(styles.set_changes(quote, italic));
    assert!(styles.set_changes(verse, centred));
    let look = styles.look(verse).unwrap();
    assert_eq!((look.font_size, look.italic), (10.0, true));
    assert_eq!(look.alignment, Alignment::Center);
    assert_eq!(styles.keys().last(), Some(verse));
    assert!(!styles.set_based_on(quote, Some(verse)));
    assert!(!styles.set_based_on(quote, Some(quote)));
    assert!(!styles.set_based_on(quote, None));
    assert!(!styles.set_based_on(StyleRef::Title, Some(quote)));
    assert!(styles.set_based_on(quote, Some(StyleRef::Heading(2))));
    assert_eq!(styles.built_in_base(verse), Some(StyleRef::Heading(2)));
    assert!(styles.look(verse).unwrap().bold);
}

#[test]
fn deleting_a_style_keeps_the_look_of_the_styles_based_on_it() {
    let mut styles = ParagraphStyles::default();
    let quote = own_paragraph(&mut styles, "Quote", StyleRef::Heading(3));
    let verse = own_paragraph(&mut styles, "Verse", quote);
    let italic = ParagraphChanges {
        italic: Some(true),
        ..sized(10.0)
    };
    assert!(styles.set_changes(quote, italic));
    assert!(styles.set_changes(verse, sized(11.0)));
    let before = styles.look(verse);
    assert!(styles.remove(quote));
    assert_eq!(styles.look(verse), before);
    assert_eq!(styles.based_on(verse), Some(StyleRef::Heading(3)));
    assert_eq!(styles.look(quote), None);
    assert!(!styles.remove(quote));
}

#[test]
fn built_in_styles_can_be_deleted_and_restored_except_body_text() {
    let mut styles = ParagraphStyles::default();
    let heading = StyleRef::Heading(4);
    assert!(!styles.remove(StyleRef::Body));
    assert!(styles.remove(heading));
    assert_eq!(styles.removed_built_ins().collect::<Vec<_>>(), [heading]);
    assert!(!styles.keys().any(|key| key == heading));
    assert!(!styles.set_changes(heading, sized(40.0)));
    assert!(styles.restore(heading));
    assert!(!styles.restore(heading));
    assert!(styles.contains(heading));
}

#[test]
fn style_names_stay_unique_and_values_stay_in_range() {
    let mut styles = ParagraphStyles::default();
    let first = own_paragraph(&mut styles, "  Verse ", StyleRef::Body);
    let second = own_paragraph(&mut styles, "Verse", StyleRef::Body);
    let name = |styles: &ParagraphStyles, key| styles.name(key).unwrap();
    assert_eq!(
        [first, second].map(|key| name(&styles, key)),
        ["Verse", "Verse 2"]
    );
    assert!(!styles.rename(second, "   "));
    assert!(styles.rename(second, "Title"));
    assert_eq!(name(&styles, second), "Title 2");
    assert!(styles.rename(first, "Verse"));
    assert_eq!(name(&styles, first), "Verse");
    assert!(!styles.rename(StyleRef::Title, "Big"));
    let extreme = ParagraphChanges {
        font_family: Some("  ".into()),
        letter_spacing: Some(-100.0),
        space_before: Some(f64::NAN),
        space_after: Some(-3.0),
        font_size: Some(500.0),
        ..spaced(LineSpacingRule::Proportional, 9.0)
    };
    assert!(styles.set_changes(first, extreme));
    let look = styles.look(first).unwrap();
    assert_eq!(&*look.font_family, "Noto Serif");
    assert_eq!([look.font_size, look.letter_spacing], [96.0, -5.0]);
    assert_eq!([look.space_before, look.space_after], [0.0, 0.0]);
    assert_eq!(look.line_spacing.value, 4.0);
}

#[test]
fn a_style_can_be_matched_to_a_look_and_keeps_inheriting_the_rest() {
    let mut styles = ParagraphStyles::default();
    let heading = StyleRef::Heading(1);
    let mut wanted = styles.look(heading).unwrap();
    assert!(styles.set_look(heading, &wanted));
    assert_eq!(styles, ParagraphStyles::default());
    wanted.font_family = "DejaVu Sans".into();
    wanted.italic = true;
    assert!(styles.set_look(heading, &wanted));
    assert_eq!(styles.look(heading), Some(wanted));
    let expected = ParagraphChanges {
        font_family: Some("DejaVu Sans".into()),
        italic: Some(true),
        ..ParagraphChanges::default()
    };
    assert_eq!(styles.changes(heading), Some(&expected));
    assert!(styles.set_changes(StyleRef::Body, spaced(LineSpacingRule::Exactly, 18.0)));
    let body = styles.look(StyleRef::Body).unwrap();
    assert!(styles.set_look(StyleRef::Title, &body));
    assert_eq!(styles.look(StyleRef::Title), Some(body.clone()));
    assert!(!styles.set_look(StyleRef::Custom(Id::generate()), &body));
}

#[test]
fn headings_do_not_take_their_columns_from_body_text() {
    let mut styles = ParagraphStyles::default();
    let columns = |styles: &ParagraphStyles, key| styles.look(key).unwrap().columns;
    assert!(styles.set_changes(StyleRef::Body, in_columns(2)));
    assert_eq!(columns(&styles, StyleRef::Heading(1)), 0);
    assert!(styles.set_changes(StyleRef::Title, in_columns(9)));
    let banner = own_paragraph(&mut styles, "Banner", StyleRef::Title);
    let plain = own_paragraph(&mut styles, "Plain", banner);
    assert_eq!(columns(&styles, plain), 3);
    assert!(styles.set_changes(banner, in_columns(0)));
    assert!(styles.remove(banner));
    assert_eq!(columns(&styles, plain), 0);
}

#[test]
fn reverting_restores_the_built_in_styles_and_keeps_own_ones() {
    let mut sheet = StyleSheet::default();
    let [verse, spell, quest] = sheet.change(|styles| {
        let verse = own_paragraph(&mut styles.paragraphs, "Verse", StyleRef::Body);
        styles.paragraphs.set_changes(verse, sized(10.0));
        styles.paragraphs.set_changes(StyleRef::Body, sized(20.0));
        assert!(styles.paragraphs.remove(StyleRef::Heading(6)));
        let spell = own_character(&mut styles.characters, "Spell", None);
        assert!(styles.characters.remove(CharacterStyleRef::Code));
        let quest = own_box(&mut styles.boxes, "Quest", BoxStyleRef::Tip);
        assert!(styles.boxes.remove(BoxStyleRef::Tip));
        styles.revert_built_ins();
        [
            styles.paragraphs.contains(verse) && styles.paragraphs.contains(StyleRef::Heading(6)),
            styles.characters.contains(spell)
                && styles.characters.contains(CharacterStyleRef::Code),
            styles.boxes.contains(quest) && styles.boxes.contains(BoxStyleRef::Tip),
        ]
    });
    assert!(verse && spell && quest);
    let body = sheet.resolved().paragraph(StyleRef::Body);
    assert_eq!(body, &ParagraphLook::default());
}

#[test]
fn a_new_generation_comes_only_with_a_new_look() {
    let mut sheet = StyleSheet::default();
    let first = sheet.resolved().generation();
    assert_ne!(StyleSheet::default().resolved().generation(), first);
    let verse =
        sheet.change(|styles| own_paragraph(&mut styles.paragraphs, "Verse", StyleRef::Quote));
    let second = sheet.resolved().generation();
    assert_ne!(first, second);
    let kept = Arc::clone(sheet.resolved());
    assert!(sheet.change(|styles| styles.paragraphs.rename(verse, "Poem")));
    assert!(Arc::ptr_eq(&kept, sheet.resolved()));
    assert!(sheet.change(|styles| styles.paragraphs.set_changes(StyleRef::Body, sized(14.0))));
    assert_ne!(sheet.resolved().generation(), second);
    assert_eq!(kept.paragraph(StyleRef::Body).font_size, 12.0);
    assert_eq!(sheet.resolved().paragraph(verse).font_size, 14.0);
}

#[test]
fn ready_styles_answer_for_deleted_and_own_ones() {
    let mut sheet = StyleSheet::default();
    let [verse, label] = sheet.change(|styles| {
        let paragraphs = &mut styles.paragraphs;
        assert!(paragraphs.remove(StyleRef::Heading(3)));
        [StyleRef::Heading(2), StyleRef::Caption].map(|base| own_paragraph(paragraphs, "Own", base))
    });
    let ready = sheet.resolved();
    let missing = StyleRef::Custom(Id::generate());
    for gone in [StyleRef::Heading(3), missing] {
        assert_eq!(ready.paragraph(gone), ready.paragraph(StyleRef::Body));
        assert_eq!(ready.displayed(gone), StyleRef::Body);
        assert!(!ready.is_heading(gone));
    }
    assert_eq!(ready.built_in_base(verse), StyleRef::Heading(2));
    assert!(ready.is_heading(verse) && ready.is_followed_by_body(verse));
    assert!(!ready.is_heading(label) && ready.is_followed_by_body(label));
    assert!(!ready.is_followed_by_body(StyleRef::Quote));
}

fn with(node: Node, entries: &[(&str, Value)]) -> Node {
    let attributes = entries
        .iter()
        .fold(node.attributes, |attributes, (name, value)| {
            attributes.with(name, Some(value.clone()))
        });
    Node { attributes, ..node }
}

#[test]
fn a_paragraph_adds_its_own_format_to_the_look_of_its_style() {
    let sheet = StyleSheet::default();
    let ready = sheet.resolved();
    let plain = paragraph("text").styled(StyleRef::Quote);
    assert!(matches!(ready.paragraph_of(&plain), Cow::Borrowed(_)));
    let listed = with(
        plain.clone(),
        &[(attribute::LIST, json!({"kind": "bullet"}))],
    );
    assert!(matches!(ready.paragraph_of(&listed), Cow::Borrowed(_)));
    let own = with(
        plain,
        &[
            (attribute::SPACE_AFTER, json!(9000)),
            (attribute::INDENT_START, json!("wide")),
            (attribute::FIRST_LINE_INDENT, json!(-18.5)),
            (attribute::LINE_SPACING_MODE, json!("atLeast")),
            (attribute::LINE_SPACING, json!(14)),
            (attribute::KEEP_WITH_NEXT, json!(true)),
            (attribute::ALIGNMENT, json!("justify")),
            (attribute::COLUMNS, json!(2)),
        ],
    );
    let expected = ParagraphLook {
        space_after: 144.0,
        first_line_indent: -18.5,
        line_spacing: LineSpacing {
            rule: LineSpacingRule::AtLeast,
            value: 14.0,
        },
        keep_with_next: true,
        alignment: Alignment::Justify,
        columns: 2,
        ..ready.paragraph(StyleRef::Quote).clone()
    };
    assert_eq!(*ready.paragraph_of(&own), expected);
}

#[test]
fn a_paragraph_can_stay_at_the_start_although_its_style_is_centred() {
    let mut sheet = StyleSheet::default();
    let centred = ParagraphChanges {
        alignment: Some(Alignment::Center),
        ..ParagraphChanges::default()
    };
    sheet.change(|styles| styles.paragraphs.set_changes(StyleRef::Body, centred));
    let aligned = |name: &str| with(paragraph("x"), &[(attribute::ALIGNMENT, json!(name))]);
    let alignment = |node: &Node| sheet.resolved().paragraph_of(node).alignment;
    assert_eq!(alignment(&paragraph("x")), Alignment::Center);
    assert_eq!(alignment(&aligned("explicit-start")), Alignment::Start);
}

#[test]
fn a_character_style_lies_between_the_paragraph_and_the_own_formatting() {
    let mut sheet = StyleSheet::default();
    let look = CharacterLook {
        look: Look::BOLD | Look::SUPERSCRIPT,
        size_tenths: Some(140),
        color: BLUE,
        letter_spacing: 2.0,
        ..CharacterLook::default()
    };
    let spell = sheet.change(|styles| {
        let spell = own_character(&mut styles.characters, "Spell", None);
        assert!(styles.characters.set_look(spell, &look));
        spell
    });
    let ready = sheet.resolved();
    let own = Marks {
        style: Some(spell),
        size_tenths: Some(200),
        ..Marks::of(Look::SUBSCRIPT | Look::ITALIC)
    };
    let shown = Marks {
        look: Look::BOLD | Look::SUBSCRIPT | Look::ITALIC,
        color: BLUE,
        ..own.clone()
    };
    assert_eq!(*ready.shown(&own), shown);
    let plain = Marks::of(Look::ITALIC);
    assert_eq!(*ready.shown(&plain), plain);
    assert_eq!(ready.character(spell), Some(&look));
    let built_in = |style| ready.character(style).unwrap();
    assert_eq!(built_in(CharacterStyleRef::Emphasis).look, Look::ITALIC);
    assert_eq!(built_in(CharacterStyleRef::Strong).look, Look::BOLD);
    assert!(built_in(CharacterStyleRef::Code).font.is_some());
}

#[test]
fn a_character_style_follows_the_one_it_is_based_on_except_where_it_differs() {
    let mut styles = CharacterStyles::default();
    let emphasis = Some(CharacterStyleRef::Emphasis);
    let parent = own_character(&mut styles, "Parent", emphasis);
    let child = own_character(&mut styles, "Child", Some(parent));
    let underlined = CharacterLook {
        look: Look::UNDERLINE,
        ..CharacterLook::default()
    };
    assert!(styles.set_look(child, &underlined));
    let red = CharacterLook {
        look: Look::ITALIC,
        color: RED,
        ..CharacterLook::default()
    };
    assert!(styles.set_look(parent, &red));
    let expected = CharacterLook {
        color: RED,
        ..underlined
    };
    assert_eq!(styles.look(child), Some(expected.clone()));
    assert_eq!(styles.built_in_base(child), emphasis);
    assert!(!styles.can_base_on(parent, Some(child)));
    assert!(!styles.set_based_on(parent, Some(parent)));
    assert!(styles.remove(parent));
    assert_eq!(styles.look(child), Some(expected));
    assert_eq!(styles.based_on(child), emphasis);
    let italic = CharacterLook {
        look: Look::ITALIC,
        ..CharacterLook::default()
    };
    assert!(styles.set_look(child, &italic));
    assert!(styles.changes(child).unwrap().is_empty());
    assert!(styles.set_based_on(child, None));
    assert_eq!(styles.look(child), Some(CharacterLook::default()));
}

#[test]
fn deleting_a_raised_style_does_not_bring_back_the_lowered_text_under_it() {
    let mut styles = CharacterStyles::default();
    let with_look = |look| CharacterLook {
        look,
        ..CharacterLook::default()
    };
    let lowered = own_character(&mut styles, "Lowered", None);
    assert!(styles.set_look(lowered, &with_look(Look::SUBSCRIPT)));
    let raised = own_character(&mut styles, "Raised", Some(lowered));
    assert!(styles.set_look(raised, &with_look(Look::SUPERSCRIPT)));
    let level = own_character(&mut styles, "Level", Some(raised));
    assert!(styles.set_look(level, &with_look(Look::default())));
    assert!(styles.remove(raised));
    assert_eq!(styles.based_on(level), Some(lowered));
    assert_eq!(styles.look(level), Some(CharacterLook::default()));
}

#[test]
fn text_of_a_deleted_character_style_looks_like_its_paragraph_until_the_style_returns() {
    let mut sheet = StyleSheet::default();
    let strong = CharacterStyleRef::Strong;
    let of = |style| Marks {
        style: Some(style),
        ..Marks::default()
    };
    assert!(sheet.change(|styles| styles.characters.remove(strong)));
    assert_eq!(*sheet.resolved().shown(&of(strong)), of(strong));
    let plain = CharacterLook::default();
    assert!(!sheet.change(|styles| styles.characters.set_look(strong, &plain)));
    assert!(sheet.change(|styles| styles.characters.restore(strong)));
    assert_eq!(sheet.resolved().shown(&of(strong)).look, Look::BOLD);
    let unknown = of(CharacterStyleRef::Custom(Id::generate()));
    assert_eq!(*sheet.resolved().shown(&unknown), unknown);
}

#[test]
fn character_styles_stay_free_of_contradictions() {
    let mut styles = CharacterStyles::default();
    let first = own_character(&mut styles, "Code", None);
    let second = own_character(&mut styles, "  ", None);
    assert_eq!(styles.name(first).as_deref(), Some("Code 2"));
    assert_eq!(styles.name(second).as_deref(), Some("New style"));
    let lowered = CharacterLook {
        look: Look::SUBSCRIPT,
        ..CharacterLook::default()
    };
    assert!(styles.set_look(first, &lowered));
    let changes = CharacterChanges {
        added: Look::BOLD,
        removed: Look::BOLD | Look::ITALIC,
        size_tenths: Some(Some(9000)),
        letter_spacing: Some(900.0),
        ..CharacterChanges::default()
    };
    assert!(styles.set_changes(first, changes));
    assert_eq!(styles.changes(first).unwrap().removed, Look::ITALIC);
    let look = styles.look(first).unwrap();
    assert_eq!((look.look, look.size_tenths), (Look::BOLD, Some(4000)));
    assert_eq!(look.letter_spacing, 20.0);
}

#[test]
fn the_built_in_boxes_have_their_edges_and_labels() {
    let sheet = StyleSheet::default();
    let shown = |kind: &str| {
        let callout = container(NodeKind::Callout);
        sheet
            .resolved()
            .callout(&with(callout, &[(attribute::CALLOUT_KIND, json!(kind))]))
    };
    let note = shown("note");
    assert_eq!(note.look.background, BLUE);
    assert_eq!(
        (note.look.edge, note.label.as_deref()),
        (BoxEdge::Start, Some("Note"))
    );
    assert_eq!(shown("sidebar").look.edge, BoxEdge::Box);
    assert_eq!(shown("sidebar").label, None);
    assert_eq!(shown("read-aloud").look.edge, BoxEdge::Sides);
    let unknown = shown("loot-table");
    assert_eq!(unknown.label.as_deref(), Some("Loot table"));
    assert_eq!(
        unknown.look.background,
        Some(ColorChoice::Named(NamedColor::Purple))
    );
    let gone = shown(&BoxStyleRef::Custom(Id::generate()).name());
    assert_eq!([gone, shown("")], [note.clone(), note]);
}

#[test]
fn a_box_style_follows_the_one_it_is_based_on_except_where_it_differs() {
    let mut styles = BoxStyles::default();
    let quest = own_box(&mut styles, "Quest", BoxStyleRef::Note);
    let secret = own_box(&mut styles, "Secret", quest);
    let mut wanted = styles.look(quest).unwrap();
    wanted.background = RED;
    wanted.bold = true;
    assert!(styles.set_look(quest, &wanted));
    assert_eq!(styles.look(secret), Some(wanted));
    assert_eq!(styles.changes(quest).unwrap().edge, None);
    let framed = BoxChanges {
        edge: Some(BoxEdge::Box),
        ..BoxChanges::default()
    };
    assert!(styles.set_changes(BoxStyleRef::Note, framed));
    assert_eq!(styles.look(secret).unwrap().edge, BoxEdge::Box);
    let labelled = BoxChanges {
        label: Some(Some("  A\nquest ".into())),
        size_tenths: Some(Some(9000)),
        ..BoxChanges::default()
    };
    assert!(styles.set_changes(quest, labelled));
    let before = styles.look(secret);
    let look = before.clone().unwrap();
    assert_eq!(
        (look.label.as_deref(), look.size_tenths),
        (Some("A quest"), Some(4000))
    );
    assert!(!styles.can_base_on(quest, Some(secret)));
    assert!(!styles.set_based_on(BoxStyleRef::Tip, Some(BoxStyleRef::Note)));
    assert!(!styles.remove(BoxStyleRef::Note));
    assert!(styles.remove(quest));
    assert_eq!(styles.look(secret), before);
    assert_eq!(styles.based_on(secret), Some(BoxStyleRef::Note));
}

#[test]
fn a_box_has_a_colour_and_a_title_of_its_own() {
    let mut sheet = StyleSheet::default();
    let callout = with(
        container(NodeKind::Callout),
        &[
            (attribute::CALLOUT_COLOR, json!("#804020")),
            (attribute::CALLOUT_TITLE, json!("Beware")),
        ],
    );
    let shown = sheet.resolved().callout(&callout);
    let own = ColorChoice::from_text("#804020");
    assert_eq!(
        [
            shown.look.background,
            shown.look.edge_color,
            shown.look.label_color
        ],
        [own; 3]
    );
    assert_eq!(shown.label.as_deref(), Some("Beware"));
    let bare = BoxChanges {
        background: Some(None),
        ..BoxChanges::default()
    };
    sheet.change(|styles| styles.boxes.set_changes(BoxStyleRef::Note, bare));
    assert_eq!(sheet.resolved().callout(&callout).look.background, None);
}

#[test]
fn text_takes_the_look_of_the_boxes_around_it_the_inner_one_first() {
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let outer = BoxChanges {
            font: Some(Some("DejaVu Sans".into())),
            size_tenths: Some(Some(100)),
            italic: Some(true),
            ..BoxChanges::default()
        };
        let inner = BoxChanges {
            size_tenths: Some(Some(90)),
            text_color: Some(RED),
            ..BoxChanges::default()
        };
        assert!(styles.boxes.set_changes(BoxStyleRef::Sidebar, outer));
        assert!(styles.boxes.set_changes(BoxStyleRef::Tip, inner));
    });
    let kind = |name: &str| [(attribute::CALLOUT_KIND, json!(name))];
    let outer = with(container(NodeKind::Callout), &kind("sidebar"));
    let inner = with(container(NodeKind::Callout), &kind("tip")).inside(outer.id);
    let text = paragraph("deep").inside(inner.id);
    let id = text.id;
    let document = build(vec![outer, inner, text]).unwrap();
    let expected = Marks {
        font: Some("DejaVu Sans".into()),
        size_tenths: Some(90),
        color: RED,
        ..Marks::of(Look::ITALIC)
    };
    assert_eq!(sheet.resolved().box_text_at(&document, id), expected);
}

#[test]
fn the_size_of_text_comes_from_its_character_style_or_its_box_and_paragraph() {
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let small = BoxChanges {
            size_tenths: Some(Some(90)),
            ..BoxChanges::default()
        };
        assert!(styles.boxes.set_changes(BoxStyleRef::Tip, small));
        let large = CharacterChanges {
            size_tenths: Some(Some(300)),
            ..CharacterChanges::default()
        };
        assert!(
            styles
                .characters
                .set_changes(CharacterStyleRef::Strong, large)
        );
    });
    let styles = sheet.resolved();
    let tip = with(
        container(NodeKind::Callout),
        &[(attribute::CALLOUT_KIND, json!("tip"))],
    );
    let boxed = paragraph("boxed").inside(tip.id);
    let heading = paragraph("heading")
        .styled(StyleRef::Heading(1))
        .inside(tip.id);
    let free = paragraph("free");
    let document = build(vec![tip, boxed.clone(), heading.clone(), free.clone()]).unwrap();
    let size = |node: &Node, marks: &Marks| styles.styled_text_size(&document, node, marks);
    let plain = Marks::default();
    let of_heading = styles.paragraph(StyleRef::Heading(1)).font_size;
    assert_eq!(size(&free, &plain), 12.0);
    assert_eq!(size(&boxed, &plain), 9.0);
    assert_eq!(size(&heading, &plain), of_heading * 9.0 / 12.0);
    let strong = Marks {
        style: Some(CharacterStyleRef::Strong),
        ..Marks::default()
    };
    assert_eq!(size(&boxed, &strong), 30.0);
}

#[test]
fn the_ready_made_table_styles_all_differ() {
    let styles = built_in_table_styles();
    assert_eq!(styles.len(), 27);
    for (index, one) in styles.iter().enumerate() {
        let others = styles.iter().skip(index + 1);
        assert!(
            others
                .clone()
                .all(|other| other.key != one.key && other.style != one.style)
        );
    }
    let sheet = StyleSheet::default();
    let grid = sheet.resolved().table("");
    assert_eq!(sheet.resolved().table("from another project"), grid);
    let blue = sheet.resolved().table("blue-stripes");
    assert!(blue.header && blue.striped);
    let fill = blue.look(TablePart::HeaderRow).shading;
    assert_eq!(fill, ColorChoice::from_text("#1f5fbf").map(Shading::Color));
    assert!(!grid.own(TablePart::FirstColumn).bold && grid.look(TablePart::FirstColumn).bold);
}

#[test]
fn own_table_styles_can_be_added_changed_and_removed() {
    let mut styles = TableStyles::default();
    let [first, second] = [Id::generate(), Id::generate()];
    assert!(styles.add(first, "Loot", TableStyle::default()));
    assert!(styles.add(second, "Loot", TableStyle::default()));
    assert!(!styles.add(first, "Again", TableStyle::default()));
    assert_eq!(styles.name(second), Some("Loot 2"));
    assert!(!styles.rename(second, " "));
    let mut striped = TableStyle::default();
    striped.striped = true;
    assert!(styles.set(first, striped.clone()));
    assert_eq!(**styles.style(&first.to_string()), striped);
    assert!(styles.remove(first) && !styles.remove(first));
    assert_eq!(styles.style(&first.to_string()), styles.style(""));
}

fn toggled(look: Look, choice: u32) -> Look {
    let known = [
        Look::BOLD,
        Look::ITALIC,
        Look::UNDERLINE,
        Look::ALL_CAPS,
        Look::SMALL_CAPS,
        Look::STRIKETHROUGH,
        Look::SUPERSCRIPT,
        Look::SUBSCRIPT,
    ];
    let one = known[choice as usize % known.len()];
    if look.contains(one) {
        look.without(one)
    } else {
        look.with(one)
    }
}

proptest! {
    #[test]
    fn any_chain_of_changes_gives_the_character_style_that_was_asked_for(
        choices in proptest::collection::vec(any::<[u32; 4]>(), 1..40),
    ) {
        let mut styles = CharacterStyles::default();
        let mut known: Vec<_> = styles.keys().collect();
        for [style, step, look, other] in choices {
            let index = style as usize % known.len();
            let style = known[index];
            if step % 5 == 0 {
                let added = own_character(&mut styles, "Style", Some(style));
                prop_assert_eq!(styles.look(added), styles.look(style));
                known.push(added);
                continue;
            }
            if step % 11 == 1 && matches!(style, CharacterStyleRef::Custom(_)) {
                known.remove(index);
                let before: Vec<_> = known.iter().map(|key| styles.look(*key)).collect();
                prop_assert!(styles.remove(style));
                let after: Vec<_> = known.iter().map(|key| styles.look(*key)).collect();
                prop_assert_eq!(before, after);
                continue;
            }
            let now = styles.look(style).unwrap();
            let wanted = CharacterLook {
                look: toggled(now.look, look),
                size_tenths: (other % 2 == 0).then_some(140),
                color: if other % 3 == 0 { RED } else { now.color },
                ..now
            };
            prop_assert!(styles.set_look(style, &wanted));
            prop_assert_eq!(styles.look(style), Some(wanted));
        }
    }

    #[test]
    fn any_chain_of_changes_gives_the_box_style_that_was_asked_for(
        choices in proptest::collection::vec(any::<[u32; 4]>(), 1..40),
    ) {
        let mut styles = BoxStyles::default();
        let mut known: Vec<_> = styles.keys().collect();
        for [style, step, field, value] in choices {
            let index = style as usize % known.len();
            let style = known[index];
            if step % 6 == 0 {
                let added = own_box(&mut styles, "Style", style);
                prop_assert_eq!(styles.look(added), styles.look(style));
                known.push(added);
                continue;
            }
            if step % 11 == 1 && matches!(style, BoxStyleRef::Custom(_)) {
                known.remove(index);
                let before: Vec<_> = known.iter().map(|key| styles.look(*key)).collect();
                prop_assert!(styles.remove(style));
                let after: Vec<_> = known.iter().map(|key| styles.look(*key)).collect();
                prop_assert_eq!(before, after);
                continue;
            }
            let mut wanted = styles.look(style).unwrap();
            let color = [None, RED, BLUE][value as usize % 3];
            match field % 6 {
                0 => wanted.background = color,
                1 => wanted.edge = BoxEdge::ALL[value as usize % 4],
                2 => wanted.labelled = !wanted.labelled,
                3 => wanted.label = (value % 2 == 0).then(|| "Beware".into()),
                4 => wanted.size_tenths = (value % 2 == 0).then_some(140),
                _ => wanted.italic = !wanted.italic,
            }
            prop_assert!(styles.set_look(style, &wanted));
            prop_assert_eq!(styles.look(style), Some(wanted));
        }
    }
}

#[test]
fn names_and_colours_give_back_the_same_value() {
    let id = Id::generate();
    for style in [CharacterStyleRef::Code, CharacterStyleRef::Custom(id)] {
        assert_eq!(CharacterStyleRef::from_name(&style.name()), Some(style));
    }
    for style in [BoxStyleRef::ReadAloud, BoxStyleRef::Custom(id)] {
        assert_eq!(BoxStyleRef::from_name(&style.name()), Some(style));
    }
    for text in ["grey", "purple", "#804020"] {
        assert_eq!(ColorChoice::from_text(text).unwrap().text(), text);
    }
    for damaged in ["", "pink", "#80402", "#+04020", "804020", "#ééé"] {
        assert_eq!(ColorChoice::from_text(damaged), None);
    }
    assert_eq!(BoxStyleRef::from_name("custom:nonsense"), None);
}

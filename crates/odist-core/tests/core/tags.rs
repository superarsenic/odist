use crate::sample::{at, block, build, container, document_of, paragraph, texts};
use odist_core::edit::{
    complete_tag, give_tags, rename_tag, taggable_at, with_given_tags_in_text, without_tags,
};
use odist_core::{
    AnnotationMark, AnnotationRole, AnnotationSet, CharOffset, CharacterStyleRef, Document, Id,
    Marks, Node, NodeKind, Selection, StyleRef, StyleSheet, Text, count_tags, find_tagged,
    given_tags, tag_begun_before, tag_name, wanted_tags, written_tags,
};

fn names(text: &str) -> Vec<String> {
    let found = written_tags(&Text::plain(text)).into_iter();
    found.map(|tag| tag.name.to_string()).collect()
}

fn heading(level: u8, text: &str) -> Node {
    let mut heading = paragraph(text);
    heading.style = StyleRef::Heading(level);
    heading
}

fn found(document: &Document, wanted: &str) -> Vec<usize> {
    let wanted = wanted_tags(wanted).unwrap();
    let styles = StyleSheet::default();
    let places = find_tagged(document, styles.resolved(), &wanted);
    let index = |id: Id| document.blocks().position(|block| block.id == id);
    places
        .iter()
        .filter_map(|place| index(place.node))
        .collect()
}

fn given(document: &Document, to: Option<Id>, names: &[&str]) -> Document {
    let caret = Selection::at(at(document, 0, 0));
    document
        .apply(&give_tags(document, caret, to, names))
        .unwrap()
}

#[test]
fn a_tag_begins_with_a_letter_after_a_space_or_a_sign() {
    assert_eq!(
        names("#one and (#Two_b), #été-3."),
        ["one", "Two_b", "été-3"]
    );
    assert_eq!(names("#ends- #a-b--"), ["ends", "a-b"]);
    assert!(names("# #1 C# a#b ##c &#x; /#d =#e").is_empty());
    assert_eq!(names(&format!("#{}", "a".repeat(60))).len(), 1);
    assert!(names(&format!("#{}", "a".repeat(61))).is_empty());
    let places = written_tags(&Text::plain("é #tag"));
    assert_eq!(
        (places[0].from, places[0].to),
        (CharOffset(2), CharOffset(6))
    );
}

#[test]
fn code_and_deleted_words_hold_no_tags() {
    let code = Marks {
        style: Some(CharacterStyleRef::Code),
        ..Marks::default()
    };
    assert!(written_tags(&Text::marked("#tag", code)).is_empty());
    let deleted = AnnotationMark {
        annotation: Id::generate(),
        role: AnnotationRole::Deletion,
    };
    let deleted = Marks {
        annotations: AnnotationSet::default().with(deleted),
        ..Marks::default()
    };
    assert!(written_tags(&Text::marked("#tag", deleted)).is_empty());
}

#[test]
fn typed_names_are_checked() {
    assert_eq!(tag_name(" #Plot "), Some("Plot"));
    assert_eq!(tag_name("plot"), Some("plot"));
    for wrong in ["", "#", "two words", "1st", "end-", "##a"] {
        assert_eq!(tag_name(wrong), None, "{wrong}");
    }
    assert_eq!(wanted_tags("#A  #b"), Some(vec!["a".into(), "b".into()]));
    for text in ["", "#a b", "a", "#"] {
        assert_eq!(wanted_tags(text), None, "{text}");
    }
}

#[test]
fn a_tag_is_begun_at_the_caret() {
    let begun = |text: &str, caret| {
        let begun = tag_begun_before(&Text::plain(text), CharOffset(caret));
        begun.map(|tag| (tag.from.0, tag.name.to_string()))
    };
    assert_eq!(begun("see #pl", 7), Some((4, "pl".into())));
    assert_eq!(begun("see #", 5), Some((4, String::new())));
    assert_eq!(begun("see #pl ", 8), None);
    assert_eq!(begun("a#pl", 4), None);
    assert_eq!(begun("#1", 2), None);
}

#[test]
fn tags_are_counted_without_regard_to_capitals() {
    let callout = container(NodeKind::Callout);
    let inside = paragraph("#war").inside(callout.id);
    let nodes = vec![paragraph("#Peace and #war"), callout, inside];
    let document = build(nodes).unwrap();
    let holder = block(&document, 1).parent;
    let document = given(&document, holder, &["WAR"]);
    let document = given(&document, None, &["peace", "Draft", "draft"]);
    let counts = count_tags(&document);
    let counts: Vec<_> = counts.iter().map(|tag| (&*tag.name, tag.count)).collect();
    assert_eq!(counts, [("Draft", 1), ("peace", 2), ("war", 3)]);
}

#[test]
fn a_part_is_found_by_its_own_tags_and_those_around_it() {
    let nodes = vec![
        paragraph("before #a"),
        heading(1, "One #a"),
        paragraph("text #b"),
        heading(2, "Inner #b"),
        paragraph("text #b"),
        heading(1, "Two"),
        paragraph("text #b"),
        paragraph("#a #b"),
    ];
    let document = build(nodes).unwrap();
    assert_eq!(found(&document, "#a"), [0, 1, 7]);
    assert_eq!(found(&document, "#a #B"), [2, 3, 7]);
    let all = given(&document, None, &["a"]);
    assert_eq!(found(&all, "#a"), [0]);
    assert_eq!(found(&all, "#b"), [2, 3, 6, 7]);
    assert!(found(&document, "#c").is_empty());
}

#[test]
fn a_box_is_found_once_with_the_tags_of_all_its_text() {
    let callout = container(NodeKind::Callout);
    let first = paragraph("#a").inside(callout.id);
    let second = paragraph("#b").inside(callout.id);
    let document = build(vec![paragraph("x"), callout, first, second]).unwrap();
    assert_eq!(found(&document, "#a #b"), [1]);
    assert_eq!(found(&document, "#b"), [1]);
    let caret = Selection::at(at(&document, 2, 0));
    let holder = taggable_at(&document, caret).unwrap().id;
    assert_eq!(Some(holder), block(&document, 2).parent);
    let document = given(&document, Some(holder), &["c"]);
    let holder = document.node(holder).unwrap();
    assert_eq!(given_tags(&holder.attributes), ["c"]);
    assert_eq!(found(&document, "#c"), [1]);
}

#[test]
fn a_tag_is_renamed_everywhere_with_its_marks() {
    let bold = Marks {
        size_tenths: Some(200),
        ..Marks::default()
    };
    let nodes = vec![
        paragraph("#Old, #older and #old"),
        Node::paragraph(Text::marked("#OLD", bold.clone())),
    ];
    let document = given(&build(nodes).unwrap(), None, &["old", "x"]);
    let caret = Selection::at(at(&document, 0, 0));
    let edit = rename_tag(&document, caret, "old", "new-name");
    let renamed = document.apply(&edit).unwrap();
    assert_eq!(
        texts(&renamed),
        ["#new-name, #older and #new-name", "#new-name"]
    );
    let text = block(&renamed, 1).text().unwrap();
    assert_eq!(text.marks_at(CharOffset(5)), Some(&bold));
    assert_eq!(given_tags(renamed.details()), ["new-name", "x"]);
    assert!(rename_tag(&renamed, caret, "old", "new").is_empty());
}

#[test]
fn renaming_to_a_tag_that_is_there_joins_the_two() {
    let document = given(&document_of(&["x"]), None, &["a", "b"]);
    let caret = Selection::at(at(&document, 0, 0));
    let joined = document.apply(&rename_tag(&document, caret, "a", "B"));
    assert_eq!(given_tags(joined.unwrap().details()), ["B"]);
}

#[test]
fn a_begun_tag_is_completed_with_a_space() {
    let document = document_of(&["see #pl here"]);
    let caret = Selection::at(at(&document, 0, 7));
    let edit = complete_tag(&document, caret, CharOffset(4), "Plot");
    assert_eq!(edit.selection_after.unwrap().caret.offset, CharOffset(10));
    assert_eq!(texts(&document.apply(&edit).unwrap()), ["see #Plot here"]);
    let document = document_of(&["#pl"]);
    let caret = Selection::at(at(&document, 0, 3));
    let edit = complete_tag(&document, caret, CharOffset(0), "Plot");
    assert_eq!(edit.selection_after.unwrap().caret.offset, CharOffset(6));
    assert_eq!(texts(&document.apply(&edit).unwrap()), ["#Plot "]);
}

#[test]
fn written_tags_are_left_out_with_one_space() {
    let document = document_of(&[
        "#a start",
        "in #a the #b",
        "#a #b",
        "#a #b x",
        "C# stays",
        "end #a.",
    ]);
    let shown = without_tags(&document);
    assert_eq!(texts(&shown), ["start", "in the", "x", "C# stays", "end."]);
    let only = document_of(&["#a"]);
    assert_eq!(texts(&without_tags(&only)), [""]);
}

#[test]
fn given_tags_are_written_once_at_the_end_of_the_text() {
    let document = document_of(&["Storm", "in #a", "ends ", ""]);
    let ids: Vec<Id> = document.blocks().map(|block| block.id).collect();
    let mut tagged = document;
    for (id, names) in ids
        .iter()
        .zip([&["b", "c"][..], &["A", "d"], &["e"], &["f"]])
    {
        tagged = given(&tagged, Some(*id), names);
    }
    let written = with_given_tags_in_text(&tagged);
    assert_eq!(
        texts(&written),
        ["Storm #b #c", "in #a #d", "ends #e", "#f"]
    );
    assert_eq!(texts(&with_given_tags_in_text(&written)), texts(&written));
}

#[test]
fn nested_tags_are_one_tag_and_found_by_their_parents() {
    assert_eq!(
        names("#world/city, #a/b/c. #b/ #c//d #y/1984 #e-/f #g/-h"),
        ["world/city", "a/b/c", "b", "c", "y/1984", "e-/f", "g"]
    );
    assert_eq!(tag_name("world/city"), Some("world/city"));
    for wrong in ["world/", "/city", "a//b"] {
        assert_eq!(tag_name(wrong), None, "{wrong}");
    }
    let begun = tag_begun_before(&Text::plain("#World/"), CharOffset(7));
    assert_eq!(&*begun.unwrap().name, "World/");
    let document = document_of(&["#World/City", "#world", "#worlds", "#city"]);
    assert_eq!(found(&document, "#world"), [0, 1]);
    assert_eq!(found(&document, "#world/city"), [0]);
    assert_eq!(count_tags(&document).len(), 4);
    let id = block(&document, 3).id;
    let document = given(&document, Some(id), &["world/sea/deep"]);
    assert_eq!(found(&document, "#world/sea"), [3]);
}

#[test]
fn renaming_a_tag_renames_the_tags_in_it() {
    let document = document_of(&["#World/City #world #worlds/x #my/world"]);
    let document = given(&document, None, &["world/sea", "x"]);
    let caret = Selection::at(at(&document, 0, 0));
    let renamed = |former: &str, name: &str| {
        let edit = rename_tag(&document, caret, former, name);
        document.apply(&edit).unwrap()
    };
    let realm = renamed("world", "realm/one");
    assert_eq!(
        texts(&realm),
        ["#realm/one/City #realm/one #worlds/x #my/world"]
    );
    assert_eq!(given_tags(realm.details()), ["realm/one/sea", "x"]);
    let inner = renamed("world/city", "town");
    assert_eq!(texts(&inner), ["#town #world #worlds/x #my/world"]);
    let long = "a".repeat(58);
    let kept = renamed("world", &long);
    assert_eq!(
        texts(&kept),
        [format!("#World/City #{long} #worlds/x #my/world")]
    );
}

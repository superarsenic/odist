use crate::page::Page;
use crate::sample::{
    build, comment, container, custom, document_of, everything, image, marked, paragraph,
};
use crate::settling::{assert_settled, shown};
use crate::table::{between_paragraphs, first_table, table_of, three_by_three, with_span};
use scribe_core::edit::{
    self, Side, copy_fragment, insert_table_part, paste_fragment, paste_nested,
};
use scribe_core::{
    AnnotationRole, CellPlace, Document, Id, Look, MAX_CONTAINER_DEPTH, MAX_TABLE_DEPTH, Marks,
    Node, NodeKind, ParagraphBreak, Selection, StyleRef, TableExtent, Transaction, attribute,
};
use serde_json::json;
use std::collections::HashSet;

fn copied(page: &Page, selection: Selection) -> Page {
    let fragment = copy_fragment(&page.document, selection);
    assert_eq!(fragment.validate(), Ok(()));
    fragment.into()
}

fn pasted(page: &Page, selection: Selection, fragment: &Document) -> Page {
    page.after(|document| paste_fragment(document, selection, fragment))
}

fn broken(node: Node) -> Node {
    let page = Some(ParagraphBreak::Page.name().into());
    let attributes = node.attributes.with(attribute::BREAK, page);
    Node { attributes, ..node }
}

fn ids(document: &Document) -> HashSet<Id> {
    let mut found = HashSet::new();
    let mut open = document.roots().to_vec();
    while let Some(id) = open.pop() {
        open.extend(document.node(id).unwrap().children());
        found.insert(id);
    }
    found
}

fn kinds(page: &Page) -> Vec<NodeKind> {
    let roots = page.document.roots().iter();
    roots
        .map(|id| page.document.node(*id).unwrap().kind.clone())
        .collect()
}

fn unknown_nodes(document: &Document) -> Vec<Node> {
    let mut nodes: Vec<Node> = ids(document)
        .into_iter()
        .map(|id| Node::clone(document.node(id).unwrap()))
        .filter(Node::is_unknown)
        .map(|node| Node {
            id: Id::NIL,
            parent: None,
            content: scribe_core::Content::Leaf,
            ..node
        })
        .collect();
    nodes.sort_by_key(|node| node.kind.name().to_owned());
    nodes
}

#[test]
fn a_part_of_a_line_joins_the_text_it_is_pasted_into() {
    let page = Page::of(&["one two", "three"]);
    let word = copied(&page, page.between((0, 4), (0, 7)));
    assert_eq!(word.texts(), ["two"]);
    let mut target = page.clone();
    let caret =
        target.change(|document| paste_fragment(document, page.caret(1, 2), &word.document));
    assert_eq!(target.texts(), ["one two", "thtworee"]);
    assert_eq!(caret, page.caret(1, 5));
    let over = pasted(&page, page.between((0, 1), (1, 4)), &word.document);
    assert_eq!(over.texts(), ["otwoe"]);
}

#[test]
fn pasted_paragraphs_keep_their_look_and_leave_the_rest_alone() {
    let page = build(vec![
        paragraph("head").styled(StyleRef::Heading(2)),
        marked("body", Marks::of(Look::BOLD)),
        paragraph("onetwo"),
    ]);
    let page = Page::from(page.unwrap());
    let both = copied(&page, page.whole(0, 1));
    let inside = pasted(&page, page.caret(2, 3), &both.document);
    assert_eq!(inside.texts(), ["head", "body", "onehead", "bodytwo"]);
    assert_eq!(inside.block(2).style, StyleRef::Body);
    assert_eq!(inside.looks(3), [(4, Look::BOLD), (3, Look::default())]);
    let before = pasted(&page, page.caret(2, 0), &both.document);
    assert_eq!(before.texts(), ["head", "body", "head", "bodyonetwo"]);
    assert_eq!(before.block(2).style, StyleRef::Heading(2));
    assert_eq!(before.block(2).id, page.block(2).id);
}

#[test]
fn everything_pasted_gets_new_ids() {
    let page: Page = everything().into();
    let copy = copied(&page, page.whole(0, 8));
    let target = Page::of(&["x"]);
    let result = pasted(&target, target.caret(0, 1), &copy.document);
    assert!(ids(&copy.document).is_subset(&ids(&page.document)));
    assert!(ids(&result.document).is_disjoint(&ids(&page.document)));
    assert_eq!(result.document.roots().len(), copy.document.roots().len());
    let twice = pasted(&page, page.caret(8, 0), &copy.document);
    assert!(ids(&page.document).is_subset(&ids(&twice.document)));
}

#[test]
fn a_break_moves_with_its_paragraph() {
    let nodes = ["one", "two", "three", ""].map(paragraph).to_vec();
    let mut nodes = nodes;
    nodes[1] = broken(nodes[1].clone());
    let page = Page::from(build(nodes).unwrap());
    let both = copied(&page, page.whole(1, 2));
    let result = pasted(&page, page.caret(3, 0), &both.document);
    assert_eq!(result.texts()[3..], ["two", "three"]);
    assert_eq!(result.block(3).own_break(), Some(ParagraphBreak::Page));
    let tail = copied(&page, page.between((1, 1), (2, 2)));
    assert_eq!(tail.block(0).own_break(), None);
    let middle = pasted(&page, page.caret(1, 1), &both.document);
    assert_eq!(middle.texts()[1..3], ["ttwo", "threewo"]);
    assert_eq!(middle.block(2).own_break(), None);
}

#[test]
fn a_callout_is_copied_whole_and_its_text_alone() {
    let page: Page = everything().into();
    let whole = copied(&page, page.whole(0, 2));
    assert_eq!(kinds(&whole), [NodeKind::Paragraph, NodeKind::Callout]);
    let text = copied(&page, page.between((1, 1), (1, 3)));
    assert_eq!(kinds(&text), [NodeKind::Paragraph]);
    let inside = copied(&page, page.whole(1, 2));
    assert_eq!(kinds(&inside), [NodeKind::Callout]);
    let part = copied(&page, page.between((0, 0), (2, 3)));
    assert_eq!(kinds(&part), vec![NodeKind::Paragraph; 3]);
    assert_eq!(part.texts(), ["title", "boxed", "sti"]);
}

#[test]
fn an_unknown_block_is_copied_and_pasted_whole() {
    let statblock = Node {
        attributes: scribe_core::Attributes::default()
            .with("size", Some(json!("Large")))
            .with("moves", Some(json!(["bite", {"dice": "2d6"}]))),
        ..custom("acme.ttrpg/statblock")
    };
    let field = custom("field").inside(statblock.id);
    let id = statblock.id;
    let portrait = Node {
        kind: NodeKind::from_name("acme.ttrpg/portrait"),
        ..image().inside(id)
    };
    let page = build(vec![
        paragraph("before"),
        statblock,
        paragraph("A scaly beast").inside(field.id),
        field,
        portrait,
        paragraph("after"),
    ]);
    let page = Page::from(page.unwrap());
    let whole = copied(&page, page.whole(1, 2));
    assert_eq!(
        unknown_nodes(&whole.document),
        unknown_nodes(&page.document)
    );
    let target = Page::of(&["one two"]);
    let result = pasted(&target, target.caret(0, 3), &whole.document);
    assert_eq!(
        unknown_nodes(&result.document),
        unknown_nodes(&page.document)
    );
    assert_eq!(result.texts(), ["one", "A scaly beast", "", " two"]);
    let text = copied(&page, page.whole(1, 1));
    assert_eq!(text.document.node_count(), 1);
}

#[test]
fn pasting_beside_an_unknown_block_without_text_leaves_it_alone() {
    let page: Page = everything().into();
    let fragment = document_of(&["pasted"]);
    let result = pasted(&page, page.caret(7, 0), &fragment);
    assert_eq!(result.block(7), page.block(7));
    assert_eq!(result.block(8).kind, NodeKind::Paragraph);
    assert_eq!(result.block(8).parent, page.block(7).parent);
    assert_eq!(result.texts()[8], "pasted");
}

#[test]
fn a_part_of_a_table_is_copied_without_the_rest() {
    let page = three_by_three();
    let part = copied(&page, page.between((5, 0), (9, 0)));
    assert_eq!(part.texts(), ["e", "f", "h", "i"]);
    assert_eq!(first_table(&part.document).column_count(), 2);
    let through = copied(&page, page.between((5, 0), (10, 2)));
    assert_eq!(through.texts(), ["d", "e", "f", "g", "h", "i", "af"]);
    let one = copied(&page, page.whole(5, 5));
    assert_eq!(kinds(&one), [NodeKind::Paragraph]);
}

#[test]
fn copied_cells_keep_their_merges_and_the_widths_of_their_columns() {
    let page = with_span(&three_by_three(), 4, attribute::COLUMN_SPAN, json!(2));
    let page = with_span(&page, 4, attribute::ROW_SPAN, json!(2));
    let merged = copied(&page, page.between((4, 0), (5, 0)));
    let table = first_table(&merged.document);
    let cell = table.owner(CellPlace::default()).unwrap();
    assert_eq!((cell.row_span, cell.column_span), (2, 2));

    let tall = with_span(&three_by_three(), 1, attribute::ROW_SPAN, json!(2));
    let mut nodes = table_of(&[&["a", "b"], &["c"]]);
    nodes[0].attributes = nodes[0]
        .attributes
        .with(attribute::COLUMN_WIDTHS, Some(json!("2000,6000")));
    let page = between_paragraphs(nodes);
    let widths = page.document.column_shares(&first_table(&page.document));
    assert_eq!(widths, [0.2, 0.6]);
    let column = copied(&page, page.between((1, 0), (3, 0)));
    let widths = column
        .document
        .column_shares(&first_table(&column.document));
    assert_eq!(widths, [0.8]);
    assert_eq!(column.texts(), ["a", "c"]);
    let beside = copied(&tall, tall.between((2, 0), (3, 0)));
    assert_eq!(beside.texts(), ["b", "c"]);
}

#[test]
fn rows_that_only_continue_merged_cells_are_left_out() {
    let mut page = between_paragraphs(table_of(&[&["a", "b", "x"], &["y"], &["c", "d", "z"]]));
    for block in [1, 2] {
        page = with_span(&page, block, attribute::ROW_SPAN, json!(2));
    }
    let part = copied(&page, page.between((1, 0), (2, 0)));
    let table = first_table(&part.document);
    assert_eq!((table.row_count(), table.column_count()), (1, 2));
    let cell = part.document.node(table.cells()[0].id).unwrap();
    assert_eq!(cell.attributes.get(attribute::ROW_SPAN), None);
}

#[test]
fn a_table_pasted_into_a_paragraph_splits_it() {
    let page = Page::of(&["onetwo"]);
    let table = build(table_of(&[&["a", "b"], &["c", ""]]));
    let mut result = page.clone();
    let caret = result
        .change(|document| paste_fragment(document, page.caret(0, 3), table.as_ref().unwrap()));
    assert_eq!(result.texts(), ["one", "a", "b", "c", "", "two"]);
    assert_eq!(caret, result.caret(5, 0));
}

#[test]
fn a_single_cell_gives_its_content_to_another_cell() {
    let page = three_by_three();
    let cell = build(table_of(&[&["new"]])).unwrap();
    let result = pasted(&page, page.caret(5, 1), &cell);
    assert_eq!(result.texts()[5], "enew");
    assert_eq!(result.document.node_count(), page.document.node_count());
}

#[test]
fn an_empty_paragraph_gives_its_place_and_its_break_to_what_is_pasted() {
    let page = build(vec![
        paragraph("one"),
        broken(paragraph("")),
        paragraph("two"),
    ]);
    let page = Page::from(page.unwrap());
    let result = pasted(
        &page,
        page.caret(1, 0),
        &build(vec![image(), image()]).unwrap(),
    );
    assert_eq!(
        kinds(&result),
        [
            NodeKind::Paragraph,
            NodeKind::Image,
            NodeKind::Image,
            NodeKind::Paragraph
        ]
    );
    assert_eq!(result.block(1).own_break(), Some(ParagraphBreak::Page));
}

fn nested(kind: &NodeKind, levels: usize) -> Document {
    let mut nodes: Vec<Node> = Vec::new();
    let mut parent = None;
    for _ in 0..levels {
        let node = container(kind.clone()).inside(parent);
        parent = Some(node.id);
        nodes.push(node);
        if *kind == NodeKind::Table {
            let row = container(NodeKind::Row).inside(parent);
            let cell = container(NodeKind::Cell).inside(row.id);
            nodes.push(paragraph("line").inside(cell.id));
            parent = Some(cell.id);
            nodes.extend([row, cell]);
        }
    }
    nodes.push(paragraph("deep").inside(parent));
    build(nodes).unwrap()
}

#[test]
fn what_would_be_nested_too_deeply_arrives_without_its_containers() {
    let table = build(table_of(&[&["a", "b"]])).unwrap();
    let box_with_text = nested(&NodeKind::Callout, 1);
    let limits = [
        (NodeKind::Callout, MAX_CONTAINER_DEPTH, box_with_text, 1),
        (NodeKind::Table, MAX_TABLE_DEPTH, table, 2),
    ];
    for (kind, deepest, small, blocks) in limits {
        let containers = |page: &Page| page.document.node_count() - page.document.block_count();
        let page = Page::from(nested(&kind, deepest));
        let caret = page.caret(page.document.block_count() - 1, 2);
        let flat = page.after(|document| paste_nested(document, caret, &small));
        assert_eq!(containers(&flat), containers(&page));
        assert!(flat.document.block_count() >= page.document.block_count() + blocks);
        let above = Page::from(nested(&kind, deepest - 1));
        let caret = above.caret(above.document.block_count() - 1, 2);
        let fits = above.after(|document| paste_nested(document, caret, &small));
        assert!(containers(&fits) > containers(&above));
    }
}

#[test]
fn only_the_cells_that_hold_too_many_tables_lose_them() {
    let page = Page::from(nested(&NodeKind::Table, MAX_TABLE_DEPTH - 1));
    let caret = page.caret(page.document.block_count() - 1, 0);
    let mut row = table_of(&[&["one", "two"]]);
    let cells: Vec<Id> = row
        .iter()
        .filter(|node| node.kind == NodeKind::Cell)
        .map(|node| node.id)
        .collect();
    let mut inner = table_of(&[&["x", "y"]]);
    inner[0].parent = Some(cells[0]);
    let mut deep = table_of(&[&["deep"]]);
    deep[0].parent = Some(cells[1]);
    let deepest = deep.iter().find(|node| node.kind == NodeKind::Cell);
    let mut deeper = table_of(&[&["deeper", "deepest"]]);
    deeper[0].parent = deepest.map(|cell| cell.id);
    row.extend([inner, deep, deeper].concat());
    let part = build(row).unwrap();
    let kinds_of = |page: &Page, text: &str| {
        let mut blocks = page.document.blocks();
        let block = blocks.find(|node| node.text().unwrap().as_str() == text);
        let around = page.document.ancestors(block.unwrap().id);
        around.filter(|node| node.kind == NodeKind::Table).count()
    };
    let pasted_part = |document: &Document| paste_fragment(document, caret, &part);
    let inserted_part = |document: &Document| {
        insert_table_part(document, caret, &part, TableExtent::Row, Side::After)
    };
    for edit in [
        &pasted_part as &dyn Fn(&Document) -> Transaction,
        &inserted_part,
    ] {
        let changed = page.after(edit);
        let texts = ["one", "x", "y", "two", "deep", "deeper", "deepest"];
        let depths = texts.map(|text| kinds_of(&changed, text));
        let own = MAX_TABLE_DEPTH - 1;
        assert_eq!(depths, [own, own + 1, own + 1, own, own, own + 1, own + 1]);
    }
}

fn noted() -> Page {
    let mut page = Page::of(&["one", "two"]);
    let caret = page.caret(0, 3);
    let caret = page.change(|document| edit::insert_footnote(document, caret, &Marks::default()));
    page.change(|document| edit::insert_text(document, caret, "first"));
    page
}

#[test]
fn copied_text_brings_its_own_copy_of_the_note() {
    let page = noted();
    let part = copied(&page, page.between((0, 1), (0, 4)));
    assert_eq!(shown(&part.document), "ne[1]\n[1] first");
    let end = page.caret(2, 5);
    let page = page.after(|document| edit::insert_text(document, end, " changed"));
    let page = pasted(&page, page.caret(1, 3), &part.document);
    assert_eq!(
        shown(&page.document),
        "one[1]\ntwone[2]\n[1] first changed\n[2] first"
    );
    let page = pasted(&page, page.caret(0, 0), &part.document);
    let expected = "ne[1]one[2]\ntwone[3]\n[1] first\n[2] first changed\n[3] first";
    assert_eq!(shown(&page.document), expected);
    assert_settled(&page.document);
}

#[test]
fn text_and_notes_copied_together_take_each_note_once() {
    let page = noted();
    let part = copied(&page, page.between((0, 0), (2, 3)));
    assert_eq!(shown(&part.document), "one[1]\ntwo\n[1] first");
    let note = copied(&page, page.whole(2, 2));
    assert_eq!(shown(&note.document), "first");
}

#[test]
fn text_with_a_mark_leaves_the_mark_out_inside_a_note() {
    let page = noted();
    let part = copied(&page, page.whole(0, 0));
    let result = pasted(&page, page.caret(2, 5), &part.document);
    assert_eq!(shown(&result.document), "one[1]\ntwo\n[1] firstone");
    assert_settled(&result.document);
}

#[test]
fn copies_carry_no_annotations() {
    let mut page = Page::of(&["one two", "three"]);
    let all = page.whole(0, 1);
    let caret = page.caret(1, 0);
    for selection in [all, caret] {
        page.change(|document| {
            edit::annotate(document, selection, &comment(), AnnotationRole::Range)
        });
    }
    let part = copied(&page, all);
    assert!(
        part.runs(0)
            .iter()
            .all(|(_, marks)| marks.annotations.is_empty())
    );
    assert!(part.block(1).annotations.is_empty());
    let foreign = pasted(&page, page.caret(1, 5), &page.document);
    assert_eq!(foreign.texts(), ["one two", "threeone two", "three"]);
    assert!(foreign.runs(2)[0].1.annotations.is_empty());
}

#[test]
fn nothing_is_pasted_or_copied_at_a_place_that_does_not_exist() {
    let page = Page::of(&["one"]);
    let nowhere = Selection::at(scribe_core::Position::new(Id::generate(), 0));
    page.assert_unchanged_by(|document| paste_fragment(document, nowhere, document));
    assert_eq!(copied(&page, nowhere).texts(), [""]);
}

fn with_a_beast() -> Page {
    let statblock = Node {
        attributes: scribe_core::Attributes::default()
            .with("columns", Some(json!({"left": 2})))
            .with("size", Some(json!("Large"))),
        ..custom("acme.ttrpg/statblock")
    };
    let field = custom("field").inside(statblock.id);
    let page = build(vec![
        paragraph("before"),
        paragraph("A scaly beast").inside(statblock.id),
        paragraph("Claw").inside(field.id),
        field,
        statblock,
        paragraph("after"),
    ]);
    page.unwrap().into()
}

fn holds_the_beast(page: &Page) -> bool {
    assert_eq!(page.document.validate(), Ok(()));
    unknown_nodes(&page.document) == unknown_nodes(&with_a_beast().document)
}

#[test]
fn an_unknown_block_survives_whatever_happens_to_the_cell_around_it() {
    let beast = with_a_beast();
    let whole = copied(&beast, beast.whole(1, 2));
    let empty = Page::of(&["x", ""]);
    let grid = empty.after(|document| edit::insert_table(document, empty.caret(1, 0), 1, 2));
    let filled = pasted(&grid, grid.caret(2, 0), &whole.document);
    assert!(holds_the_beast(&filled));
    let table = first_table(&filled.document);
    let last = filled.document.block_count() - 1;
    let both = filled.between((1, 0), (last, 0));
    assert_eq!((table.row_count(), table.column_count()), (1, 2));

    let merged = filled.after(|document| edit::merge_cells(document, both));
    assert!(holds_the_beast(&merged));
    let cells = copied(&filled, both);
    assert!(holds_the_beast(&cells));
    let over = pasted(&grid, grid.caret(1, 0), &cells.document);
    assert!(holds_the_beast(&over));
    filled.assert_unchanged_by(|document| edit::table_to_text(document, both));
    let inside = beast.whole(1, 2);
    beast.assert_unchanged_by(|document| edit::text_to_table(document, inside));
}

#[test]
fn a_table_is_pasted_into_an_unknown_block_and_works_there() {
    let beast = with_a_beast();
    let grid = three_by_three();
    let cells = copied(&grid, grid.whole(1, 9));
    let filled = pasted(&beast, beast.caret(2, 4), &cells.document);
    assert!(holds_the_beast(&filled));
    let pasted = filled.document.table_around(filled.caret(4, 0)).unwrap();
    assert_eq!((pasted.row_count(), pasted.column_count()), (3, 3));
    let made = beast.after(|document| edit::insert_table(document, beast.caret(2, 4), 2, 2));
    assert!(holds_the_beast(&made));
    let cell = made.caret(3, 0);
    assert!(made.document.table_around(cell).is_some());
    let without = made.after(|document| edit::delete_table(document, cell));
    assert!(holds_the_beast(&without));
}

#[test]
fn the_fields_of_an_unknown_block_do_not_lay_out_its_text() {
    let beast = with_a_beast();
    let block = beast.block(1).id;
    assert_eq!(edit::text_columns_of(&beast.document, block), None);
    let caret = beast.caret(1, 0);
    let columns = beast.after(|document| edit::set_text_columns(document, caret, Some(2)));
    assert!(holds_the_beast(&columns));
    assert_eq!(edit::text_columns_of(&columns.document, block), Some(2));
}

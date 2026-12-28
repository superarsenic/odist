use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_core::{NodeKind, PageNumberPosition, RunningText, StyleRef};
use odist_workspace::{Format, ProjectPath};
use std::path::{Path, PathBuf};

const BOOK: &[u8] = include_bytes!("data/long-road.docx");
const PARTS: usize = 6;
const PARAGRAPHS: usize = 72;

fn shape(shelf: &mut Shelf) -> (usize, usize, usize, usize) {
    shelf.view(|view, _, _| {
        let document = view.page().document();
        let of_style = |style| {
            let blocks = document.blocks();
            blocks.filter(|block| block.style == style).count()
        };
        let tables = document.blocks().filter_map(|block| {
            let mut around = document.ancestors(block.id);
            around.find(|node| node.kind == NodeKind::Table)
        });
        let tables: std::collections::HashSet<_> = tables.map(|table| table.id).collect();
        let lists = document.blocks().filter(|block| block.list().is_some());
        (
            of_style(StyleRef::Heading(1)),
            of_style(StyleRef::Heading(2)),
            lists.count(),
            tables.len(),
        )
    })
}

fn export(shelf: &mut Shelf, format: Format, file: &Path) {
    let mut plan = shelf.plan_all(format);
    plan.include(&ProjectPath::new("One.odist").unwrap(), false);
    let target = plan.target(file, &[]).unwrap();
    assert_eq!(shelf.write_out(target), Ok(()));
    shelf.wait_for("the book is written", |shelf| !shelf.is_exporting());
    assert!(!shelf.has_problem());
}

#[gpui::test]
fn a_book_written_in_word_is_searched_exported_and_sent_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let book = folder.beside("The long road.docx", BOOK);
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1200.0), px(900.0)));
    shelf.import(&[&book]);
    shelf.wait_for_title(Some("The long road"));
    let imported = shape(&mut shelf);
    assert_eq!(imported, (1, PARTS, 2 * PARTS, PARTS));
    let text = shelf.text();
    assert_eq!(text.matches("café Ω").count(), PARAGRAPHS);

    shelf.strike("ctrl-alt-shift-f");
    shelf.cx.simulate_input("harbour");
    shelf.wait_for("every place is found", |shelf| {
        shelf.has("found-72 in 1 chapter")
    });
    shelf.strike("escape");

    shelf.act(|project, _, cx| {
        project.change_page_setup(
            |setup| {
                let texts = &mut setup.running_texts;
                texts.put(PageNumberPosition::TopLeft, RunningText::Project);
                texts.put(PageNumberPosition::TopRight, RunningText::Chapter);
            },
            cx,
        );
    });
    let place = std::env::var_os("ODIST_SAMPLES").map_or_else(|| folder.0.clone(), PathBuf::from);
    let pdf = place.join("long-road-out.pdf");
    let word = place.join("long-road-out.docx");
    export(&mut shelf, Format::Pdf, &pdf);
    export(&mut shelf, Format::Word, &word);
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));

    let back = folder.beside("Back.docx", std::fs::read(&word).unwrap());
    shelf.import(&[&back]);
    shelf.wait_for_title(Some("Back"));
    assert_eq!(shape(&mut shelf), imported);
    assert_eq!(shelf.text(), text);
    finish(&mut shelf);
}

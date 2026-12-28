use odist_core::{
    LONGEST_RUNNING_TEXT, Margins, NotePlace, PageKind, PageNumberFormat, PageNumberPosition,
    PageSetup, Paper, RunningNames, RunningPart, RunningText, RunningTexts, roman_numeral,
};
use serde_json::json;

fn assert_near(one: f64, other: f64) {
    assert!((one - other).abs() < 1e-9, "{one} is not {other}");
}

fn margins(all: f64) -> Margins {
    Margins {
        top: all,
        right: all,
        bottom: all,
        left: all,
    }
}

#[test]
fn a_page_starts_as_a4_with_margins_of_an_inch() {
    let setup = PageSetup::default();
    let page = setup.in_points();
    assert_eq!(setup.millimetres(), [210.0, 297.0]);
    assert_near(page.width, 210.0 / 25.4 * 72.0);
    assert_near(page.margins.left, 72.0);
    assert_eq!((page.columns, setup.pageless), (1, false));
    assert_eq!(setup.page_number(0).as_deref(), Some("1"));
}

#[test]
fn values_stay_in_range_and_leave_room_for_text() {
    let setup = PageSetup {
        columns: 9,
        margins: margins(500.0),
        column_gap: f64::NAN,
        first_page_number: 20_000,
        ..PageSetup::default()
    };
    let limited = setup.clone().within_limits();
    assert_eq!((limited.columns, limited.first_page_number), (3, 9999));
    assert_eq!(limited.margins, margins(100.0));
    assert_eq!(limited.column_gap, 8.0);
    let page = setup.in_points();
    let left = page.width - page.margins.left - page.margins.right;
    assert_near(left, 30.0 / 25.4 * 72.0);
    let none = PageSetup {
        columns: 0,
        ..setup
    };
    assert_eq!(none.in_points().columns, 1);
}

#[test]
fn paper_and_orientation_set_the_size() {
    let letter = PageSetup {
        paper: Paper::Letter,
        ..PageSetup::default()
    };
    assert_near(letter.in_points().width, 612.0);
    assert_near(letter.in_points().height, 792.0);
    let turned = PageSetup {
        landscape: true,
        ..letter
    };
    assert_near(turned.in_points().width, 792.0);
    assert_near(turned.in_points().height, 612.0);
}

#[test]
fn page_numbers_follow_the_format_and_the_first_number() {
    let mut setup = PageSetup {
        first_page_number: 4,
        ..PageSetup::default()
    };
    assert_eq!(setup.page_number(5).as_deref(), Some("9"));
    setup.page_number_format = PageNumberFormat::LowerRoman;
    assert_eq!(setup.page_number(0).as_deref(), Some("iv"));
    setup.page_number_format = PageNumberFormat::UpperRoman;
    assert_eq!(setup.page_number(10).as_deref(), Some("XIV"));
    setup.number_first_page = false;
    assert_eq!(setup.page_number(0), None);
    assert_eq!(setup.page_number(1).as_deref(), Some("V"));
    setup.page_numbers = false;
    assert_eq!(setup.page_number(1), None);
    let numerals = [1994, 0, 4000].map(roman_numeral);
    assert_eq!(numerals, ["MCMXCIV", "0", "4000"]);
}

#[test]
fn a_page_setup_is_read_back_and_damage_falls_back_to_the_usual() {
    let setup = PageSetup {
        pageless: true,
        paper: Paper::Digest,
        landscape: true,
        margins: Margins {
            top: 1.5,
            right: 2.0,
            bottom: 3.0,
            left: 4.0,
        },
        columns: 2,
        column_gap: 12.5,
        page_numbers: false,
        page_number_position: PageNumberPosition::TopRight,
        page_number_format: PageNumberFormat::LowerRoman,
        first_page_number: 7,
        number_first_page: false,
        note_place: NotePlace::FootOfPage,
        running_texts: texts(&[(PageNumberPosition::TopLeft, RunningText::Project)]),
        left_running_texts: texts(&[(PageNumberPosition::BottomRight, RunningText::own("Ann"))]),
        left_pages_differ: true,
        running_text_on_first_page: true,
    };
    assert_eq!(PageSetup::from_json(&setup.to_json()), setup);
    let usual = PageSetup::default();
    for damaged in [
        json!(null),
        json!([1]),
        json!({"paper": "Napkin", "marginTop": "large"}),
    ] {
        assert_eq!(PageSetup::from_json(&damaged), usual);
    }
    let odd = PageSetup::from_json(&json!({"columns": 700, "firstPageNumber": -3, "paper": "B5"}));
    assert_eq!(
        (odd.columns, odd.first_page_number, odd.paper),
        (3, 0, Paper::B5)
    );
}

fn texts(given: &[(PageNumberPosition, RunningText)]) -> RunningTexts {
    let mut texts = RunningTexts::default();
    for (place, text) in given {
        texts.put(*place, text.clone());
    }
    texts
}

#[test]
fn running_texts_depend_on_the_page() {
    use PageNumberPosition::{BottomLeft, BottomRight, TopCenter, TopLeft, TopRight};
    let names = RunningNames {
        project: "Storm".into(),
        chapter: "One".into(),
    };
    let mut setup = PageSetup {
        page_number_position: BottomRight,
        number_first_page: false,
        running_texts: texts(&[
            (TopLeft, RunningText::Project),
            (TopRight, RunningText::Chapter),
            (BottomRight, RunningText::own("Ann\u{7} Lee")),
            (TopCenter, RunningText::own(" ")),
        ]),
        ..PageSetup::default()
    };
    let shown = |setup: &PageSetup, page: PageKind| {
        let places = PageNumberPosition::ALL.into_iter();
        let written = places.map(|place| {
            let parts = setup.running_parts(page, place, &names).into_iter();
            let parts = parts.map(|part| match part {
                RunningPart::Text(text) => text.to_string(),
                RunningPart::Number => "#".to_owned(),
            });
            parts.collect::<Vec<_>>().join(" ")
        });
        written.collect::<Vec<_>>().join("|")
    };
    let usual = PageKind::default();
    let left = PageKind {
        is_left: true,
        ..usual
    };
    let opening = PageKind {
        opens_chapter: true,
        ..usual
    };
    let first = PageKind {
        opens_book: true,
        ..opening
    };
    assert_eq!(shown(&setup, usual), "Storm||One|||Ann Lee #");
    assert_eq!(shown(&setup, left), "Storm||One|||Ann Lee #");
    assert_eq!(shown(&setup, opening), "|||||#");
    assert_eq!(shown(&setup, first), "|||||");
    setup.left_running_texts = setup.running_texts.mirrored();
    setup.left_pages_differ = true;
    setup.running_text_on_first_page = true;
    assert_eq!(shown(&setup, left), "One||Storm|# Ann Lee||");
    assert_eq!(shown(&setup, usual), "Storm||One|||Ann Lee #");
    assert_eq!(shown(&setup, first), "Storm||One|||Ann Lee");
    assert!(setup.is_left_page(1) && !setup.is_left_page(0));
    setup.first_page_number = 2;
    assert!(setup.is_left_page(0));
    assert_eq!(setup.number_place(left), Some(BottomLeft));
}

#[test]
fn damaged_running_texts_are_left_out_and_long_ones_are_cut() {
    let long = "a".repeat(LONGEST_RUNNING_TEXT + 5);
    let written = serde_json::json!({
        "top-left": "chapter",
        "top-right": 7,
        "bottom-left": {"text": long},
        "bottom-right": "unknown",
        "nowhere": "project",
    });
    let read = RunningTexts::from_json(&written);
    let expected = texts(&[
        (PageNumberPosition::TopLeft, RunningText::Chapter),
        (
            PageNumberPosition::BottomLeft,
            RunningText::Own("a".repeat(LONGEST_RUNNING_TEXT).into()),
        ),
    ]);
    assert_eq!(read, expected);
}

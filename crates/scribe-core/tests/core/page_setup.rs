use scribe_core::{
    Margins, NotePlace, PageNumberFormat, PageNumberPosition, PageSetup, Paper, roman_numeral,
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
    let limited = setup.within_limits();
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

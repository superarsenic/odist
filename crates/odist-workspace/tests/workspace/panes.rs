use crate::path;
use odist_workspace::SplitDirection::{Down, Right};
use odist_workspace::{
    Area, Direction, LARGEST_PANE_COUNT, PaneId, Panes, ProjectPath, Resize, SMALLEST_SHARE,
};
use proptest::prelude::*;
use serde_json::{Value, json};

const ACCURACY: f64 = 1e-9;

fn plain() -> Panes {
    Panes::plain(Some(path("one.odist")))
}

fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
    Area {
        x,
        y,
        width,
        height,
    }
}

fn area_of(panes: &Panes, id: PaneId) -> Area {
    let all = panes.all();
    all.iter().find(|pane| pane.id == id).unwrap().area
}

fn left_top_bottom() -> (Panes, [PaneId; 3]) {
    let mut panes = plain();
    let left = panes.active();
    assert!(panes.split(Right));
    let top = panes.active();
    assert!(panes.split(Down));
    let bottom = panes.active();
    (panes, [left, top, bottom])
}

fn chapters(panes: &Panes) -> Vec<String> {
    let all = panes.all();
    all.iter()
        .map(|pane| pane.chapter.unwrap().to_string())
        .collect()
}

fn from_text(text: &str, find: &mut dyn FnMut(ProjectPath) -> Option<ProjectPath>) -> Panes {
    Panes::from_json(&serde_json::from_str(text).unwrap_or(Value::Null), find)
}

fn restored(text: &str) -> Panes {
    from_text(text, &mut Some)
}

#[test]
fn splits_divide_the_active_pane_and_focus_moves_by_place() {
    let (mut panes, [left, top, bottom]) = left_top_bottom();
    assert_eq!(area_of(&panes, left), area(0.0, 0.0, 0.5, 1.0));
    assert_eq!(area_of(&panes, top), area(0.5, 0.0, 0.5, 0.5));
    assert_eq!(area_of(&panes, bottom), area(0.5, 0.5, 0.5, 0.5));
    assert_eq!(panes.beside(Direction::Up), Some(top));
    assert_eq!(panes.beside(Direction::Left), Some(left));
    assert_eq!(panes.beside(Direction::Right), None);
    assert!(!panes.focus(Direction::Down));
    assert!(panes.focus_next());
    assert_eq!(panes.active(), left);
    assert!(panes.focus_previous());
    assert_eq!(panes.active(), bottom);
    assert!(panes.focus_previous());
    assert_eq!(panes.active(), top);
}

#[test]
fn the_neighbour_with_the_longest_common_side_is_chosen() {
    let (mut panes, [left, top, bottom]) = left_top_bottom();
    panes.activate(left);
    assert_eq!(panes.beside(Direction::Right), Some(top));
    assert!(panes.move_divider(1, 0.3));
    assert_eq!(panes.beside(Direction::Right), Some(bottom));
}

#[test]
fn a_split_shows_the_same_chapter_until_another_is_opened() {
    let (mut panes, [left, _, bottom]) = left_top_bottom();
    assert_eq!(chapters(&panes), ["one.odist"; 3]);
    panes.show(path("two.odist"));
    assert_eq!(panes.chapter_of(left), Some(&path("one.odist")));
    assert_eq!(panes.chapter_of(bottom), Some(&path("two.odist")));
    assert_eq!(panes.active_chapter(), Some(&path("two.odist")));
}

#[test]
fn a_window_without_a_chapter_is_not_split() {
    let mut panes = Panes::default();
    assert!(!panes.can_split() && !panes.split(Right));
    panes.show(path("one.odist"));
    assert!(panes.can_split() && panes.split(Right));
}

#[test]
fn closing_a_pane_gives_its_room_to_its_neighbour() {
    let (mut panes, [left, top, bottom]) = left_top_bottom();
    assert!(panes.close(bottom));
    assert_eq!(panes.active(), top);
    assert_eq!(area_of(&panes, top), area(0.5, 0.0, 0.5, 1.0));
    assert!(panes.close(left));
    assert_eq!(area_of(&panes, top), Area::WHOLE);
    assert!(!panes.close(top));
    assert_eq!(panes.count(), 1);
}

#[test]
fn closing_a_pane_that_is_not_active_keeps_the_focus() {
    let (mut panes, [left, top, bottom]) = left_top_bottom();
    assert!(panes.close(top));
    assert_eq!(panes.active(), bottom);
    panes.activate(left);
    assert!(panes.close(left));
    assert_eq!(panes.active(), bottom);
}

#[test]
fn dividers_keep_a_smallest_size_and_there_is_a_largest_number_of_panes() {
    let mut panes = plain();
    let left = panes.active();
    panes.split(Right);
    assert!(panes.move_divider(0, 0.7));
    assert!(!panes.move_divider(0, 0.7));
    assert_eq!(area_of(&panes, left).width, 0.7);
    panes.move_divider(0, -3.0);
    assert_eq!(area_of(&panes, left).width, SMALLEST_SHARE);
    assert!(!panes.move_divider(0, f64::NAN));
    assert!(!panes.move_divider(1, 0.5));
    while panes.count() < LARGEST_PANE_COUNT {
        assert!(panes.split(Right));
    }
    assert!(!panes.can_split() && !panes.split(Right));
    panes.equalize();
    for pane in panes.all() {
        assert!((pane.area.width - 1.0 / LARGEST_PANE_COUNT as f64).abs() < ACCURACY);
    }
    let active = panes.active();
    assert!(panes.close_others());
    assert!(!panes.close_others());
    assert_eq!((panes.count(), panes.active()), (1, active));
    assert_eq!(area_of(&panes, active), Area::WHOLE);
}

#[test]
fn equal_panes_count_a_stack_beside_them_once() {
    let (mut panes, [left, top, _]) = left_top_bottom();
    panes.move_divider(0, 0.2);
    panes.move_divider(1, 0.2);
    panes.equalize();
    assert_eq!(area_of(&panes, left), area(0.0, 0.0, 0.5, 1.0));
    assert_eq!(area_of(&panes, top), area(0.5, 0.0, 0.5, 0.5));
}

#[test]
fn a_divider_moves_within_its_own_part() {
    let (mut panes, [_, top, _]) = left_top_bottom();
    panes.focus(Direction::Up);
    panes.split(Right);
    let dividers = panes.dividers();
    assert_eq!(dividers[2].area, area(0.5, 0.0, 0.5, 0.5));
    assert_eq!(dividers[2].direction, Right);
    assert!(panes.move_divider(2, 0.6));
    assert!((area_of(&panes, top).width - 0.1).abs() < ACCURACY);
}

#[test]
fn the_active_pane_grows_and_shrinks_on_either_side_of_its_divider() {
    let (mut panes, [left, top, bottom]) = left_top_bottom();
    assert!(panes.resize(Resize::Wider) && panes.resize(Resize::Taller));
    assert!((area_of(&panes, bottom).width - 0.55).abs() < ACCURACY);
    assert!((area_of(&panes, bottom).height - 0.55).abs() < ACCURACY);
    panes.activate(top);
    assert!(panes.resize(Resize::Taller));
    assert!((area_of(&panes, top).height - 0.5).abs() < ACCURACY);
    panes.activate(left);
    assert!(panes.resize(Resize::Wider) && panes.resize(Resize::Wider));
    assert!((area_of(&panes, left).width - 0.55).abs() < ACCURACY);
    assert!(!panes.can_resize(Resize::Taller) && !panes.resize(Resize::Shorter));
    while panes.resize(Resize::Narrower) {}
    assert_eq!(area_of(&panes, left).width, SMALLEST_SHARE);
    assert!(!plain().can_resize(Resize::Wider));
}

#[test]
fn the_nearest_divider_moves_when_a_pane_changes_its_size() {
    let mut panes = plain();
    let first = panes.active();
    panes.split(Right);
    panes.split(Right);
    assert!(panes.resize(Resize::Wider));
    assert_eq!(area_of(&panes, first).width, 0.5);
    assert!((area_of(&panes, panes.active()).width - 0.3).abs() < ACCURACY);
}

#[test]
fn closing_a_chapter_closes_its_other_panes() {
    let (mut panes, [_, top, bottom]) = left_top_bottom();
    panes.show(path("two.odist"));
    let mut other = panes.clone();
    panes.close_chapter(&path("one.odist"), None);
    assert_eq!(chapters(&panes), ["two.odist"]);
    assert_eq!(panes.active(), bottom);
    other.activate(top);
    other.close_chapter(&path("one.odist"), Some(path("three.odist")));
    assert_eq!(chapters(&other), ["three.odist", "two.odist"]);
    assert_eq!(other.active(), top);
}

#[test]
fn closing_the_last_chapter_leaves_an_empty_pane() {
    let (mut panes, _) = left_top_bottom();
    panes.close_chapter(&path("one.odist"), Some(path("one.odist")));
    assert_eq!((panes.count(), panes.active_chapter()), (1, None));
}

#[test]
fn a_renamed_chapter_keeps_its_split() {
    let (mut panes, _) = left_top_bottom();
    panes.show(path("part/two.odist"));
    panes.rename(&path("one.odist"), &path("uno.odist"));
    panes.rename(&path("part"), &path("teil"));
    assert_eq!(
        chapters(&panes),
        ["uno.odist", "uno.odist", "teil/two.odist"]
    );
}

#[test]
fn panes_come_back_without_chapters_that_are_gone() {
    let (mut panes, _) = left_top_bottom();
    panes.show(path("two.odist"));
    panes.move_divider(0, 0.3);
    let text = panes.to_json().to_string();
    let mut again = restored(&text);
    assert_eq!(again.count(), 3);
    assert_eq!(again.to_json(), panes.to_json());
    assert_eq!(area_of(&again, again.active()), area(0.3, 0.5, 0.7, 0.5));
    assert_eq!(again.active_chapter(), Some(&path("two.odist")));
    assert!(again.focus(Direction::Left));
    assert_eq!(area_of(&again, again.active()).width, 0.3);

    let without = |gone: &'static str| {
        let mut find = |chapter: ProjectPath| (chapter.as_str() != gone).then_some(chapter);
        from_text(&text, &mut find)
    };
    let fewer = without("two.odist");
    assert_eq!(chapters(&fewer), ["one.odist"; 2]);
    assert!(fewer.all()[0].is_active);
    let single = without("one.odist");
    assert_eq!(chapters(&single), ["two.odist"]);
    assert_eq!(single.all()[0].area, Area::WHOLE);
}

#[test]
fn chapters_can_come_back_under_another_name() {
    let text = json!({"chapter": "one.odist", "active": true}).to_string();
    let panes = from_text(&text, &mut |_| Some(path("one (converted).odist")));
    assert_eq!(chapters(&panes), ["one (converted).odist"]);
}

#[test]
fn nested_splits_are_read() {
    let text = concat!(
        r#"{"first":{"chapter":"one.odist"},"second":{"first":{"chapter":"part/two.odist"},"#,
        r#""second":{"active":true,"chapter":"part/two.odist"},"share":0.5,"split":"down"},"#,
        r#""share":0.3,"split":"right"}"#
    );
    let panes = restored(text);
    assert_eq!(
        chapters(&panes),
        ["one.odist", "part/two.odist", "part/two.odist"]
    );
    let all = panes.all();
    assert_eq!(all[0].area, area(0.0, 0.0, 0.3, 1.0));
    assert!(all[2].is_active);
}

#[test]
fn damaged_descriptions_leave_one_pane() {
    let nested = "{\"split\":\"right\",\"first\":".repeat(50_000);
    for text in [
        "",
        "[]",
        "{",
        "null",
        "7",
        r#"{"split":"right"}"#,
        r#"{"chapter":""}"#,
        r#"{"chapter":7}"#,
        r#"{"chapter":"../secret.odist"}"#,
        r#"{"chapter":"a"} and more"#,
        r#"{"split":"right","first":[],"second":{"chapter":null}}"#,
        &nested,
    ] {
        assert_eq!(restored(text), Panes::default(), "{:.60}", text);
    }
    let gone = from_text(r#"{"chapter":"a"}"#, &mut |_| None);
    assert_eq!(gone, Panes::default());
}

#[test]
fn half_damaged_descriptions_keep_what_is_readable() {
    let text = r#"{"split":"sideways","share":"wide",
        "first":{"chapter":"a","active":"yes"},"second":{"chapter":"b"}}"#;
    let panes = restored(text);
    assert_eq!(chapters(&panes), ["a", "b"]);
    assert_eq!(panes.all()[0].area, area(0.0, 0.0, 0.5, 1.0));
    assert!(panes.all()[0].is_active);
    let wide = r#"{"split":"down","share":9e99,"first":{"chapter":"a"},"second":{"chapter":"b"}}"#;
    assert_eq!(restored(wide).dividers()[0].share, 1.0 - SMALLEST_SHARE);
}

#[test]
fn at_most_eight_panes_are_read() {
    let mut value = json!({"chapter": "last"});
    for index in 0..20 {
        value = json!({"split": "right", "first": {"chapter": index.to_string()}, "second": value});
    }
    let mut asked = 0;
    let panes = Panes::from_json(&value, &mut |chapter| {
        asked += 1;
        Some(chapter)
    });
    assert_eq!((panes.count(), asked), (LARGEST_PANE_COUNT, 8));
}

fn assert_sound(panes: &Panes) {
    let all = panes.all();
    assert!((1..=LARGEST_PANE_COUNT).contains(&all.len()));
    assert_eq!(all.iter().filter(|pane| pane.is_active).count(), 1);
    assert_eq!(panes.dividers().len(), all.len() - 1);
    let covered: f64 = all
        .iter()
        .map(|pane| pane.area.width * pane.area.height)
        .sum();
    assert!((covered - 1.0).abs() < ACCURACY);
    assert!(all.len() == 1 || all.iter().all(|pane| pane.chapter.is_some()));
}

proptest! {
    #[test]
    fn any_steps_leave_panes_that_fill_the_window_and_come_back(
        steps in proptest::collection::vec((0..13_u8, 0..8_usize, 0.0..1.0_f64), 0..40),
    ) {
        let mut panes = plain();
        for (kind, index, position) in steps {
            let id = panes.all()[index % panes.count()].id;
            let chapter = path(&format!("{}.odist", index % 3));
            match kind {
                0..=2 => { panes.split(Right); }
                3 | 4 => { panes.split(Down); }
                5 => { panes.close(id); }
                6 => { panes.activate(id); }
                7 => panes.show(chapter),
                8 => { panes.move_divider(index, position); }
                9 => panes.close_chapter(&chapter, (position < 0.5).then(|| path("next"))),
                10 => {
                    let before = panes.active();
                    if panes.focus(Direction::Left) {
                        prop_assert_ne!(panes.active(), before);
                    }
                }
                11 => {
                    let all = [Resize::Wider, Resize::Narrower, Resize::Taller, Resize::Shorter];
                    let resize = all[index % all.len()];
                    let before = area_of(&panes, panes.active());
                    let is_change = panes.resize(resize);
                    let after = area_of(&panes, panes.active());
                    prop_assert!(!is_change || panes.can_resize(resize));
                    prop_assert_eq!(is_change, before != after);
                    match resize {
                        Resize::Wider => prop_assert!(after.width >= before.width),
                        Resize::Narrower => prop_assert!(after.width <= before.width),
                        Resize::Taller => prop_assert!(after.height >= before.height),
                        Resize::Shorter => prop_assert!(after.height <= before.height),
                    }
                }
                _ => panes.equalize(),
            }
            assert_sound(&panes);
            let again = restored(&panes.to_json().to_string());
            if panes.active_chapter().is_some() {
                prop_assert_eq!(again.to_json(), panes.to_json());
            } else {
                prop_assert_eq!(again, Panes::default());
            }
        }
    }

    #[test]
    fn any_json_gives_panes(text in "[\\[\\]{}:,\"a-z0-9]{0,60}") {
        assert_sound(&restored(&text));
    }
}

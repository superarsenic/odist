use crate::desk::Desk;
use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};
use scribe_app::editor::{LinkEvent, Pointed, Target};
use scribe_app::platform::{CopiedImage, MemoryClipboard, use_clipboard};
use scribe_commands::Condition;
use scribe_core::CharOffset;
use std::cell::RefCell;
use std::rc::Rc;

const MAP: &str = "https://example.org/a";
const TEXT: &str = "see the map now";

type Heard = Rc<RefCell<Vec<LinkEvent>>>;

impl Desk {
    fn linked(cx: &mut TestAppContext) -> (Self, Heard) {
        let mut desk = Self::new(&[TEXT], cx);
        desk.select((0, 4), (0, 11));
        desk.change(|page| page.link_to(MAP, "").unwrap());
        desk.put_caret(0, 0);
        let heard = Heard::default();
        let told = Rc::clone(&heard);
        desk.cx.update(|_, cx| {
            cx.subscribe(&desk.view, move |_, event: &LinkEvent, _| {
                told.borrow_mut().push(event.clone());
            })
            .detach();
        });
        (desk, heard)
    }

    pub fn middle_of(&mut self, offset: usize) -> Point<Pixels> {
        let caret = self.caret();
        self.put_caret(0, 0);
        let area = self.bounds(offset..offset + 1);
        self.put_caret(caret.0, caret.1);
        area.center()
    }

    fn address_at(&mut self, offset: u32) -> Option<String> {
        let node = self.node(0);
        let marks = node.text().unwrap().marks_at(CharOffset(offset));
        marks.unwrap().link.as_deref().map(str::to_owned)
    }

    pub fn click_with(&mut self, place: Point<Pixels>, modifiers: Modifiers) {
        self.cx.simulate_click(place, modifiers);
    }
}

fn opened(heard: &Heard) -> usize {
    let is_open =
        |event: &&LinkEvent| matches!(event, LinkEvent::Open(address) if **address == *MAP);
    heard.borrow().iter().filter(is_open).count()
}

#[gpui::test]
fn a_click_with_control_opens_a_link_and_a_plain_one_places_the_caret(cx: &mut TestAppContext) {
    let (mut desk, heard) = Desk::linked(cx);
    let held = desk.cx.read(Modifiers::secondary_key);
    let [outside, first, inside, last, beyond] = [1, 4, 5, 10, 14].map(|at| desk.middle_of(at));
    desk.click_with(inside, Modifiers::none());
    assert!((5..=6).contains(&desk.caret().1));
    desk.click_with(outside, held);
    assert!((1..=2).contains(&desk.caret().1));
    desk.click_with(beyond + point(px(200.0), px(0.0)), held);
    assert_eq!(opened(&heard), 0);
    desk.put_caret(0, 0);
    desk.click_with(first, held);
    desk.click_with(last, held);
    assert_eq!(opened(&heard), 2);
    assert_eq!(desk.caret(), (0, 0));
    let away = inside + point(px(60.0), px(60.0));
    desk.cx.simulate_mouse_down(inside, MouseButton::Left, held);
    desk.cx
        .simulate_mouse_move(away, Some(MouseButton::Left), held);
    desk.cx.simulate_mouse_up(away, MouseButton::Left, held);
    assert_eq!(opened(&heard), 2);
}

#[gpui::test]
fn pointing_at_a_link_is_told_once_until_the_mouse_or_the_text_moves(cx: &mut TestAppContext) {
    let (mut desk, heard) = Desk::linked(cx);
    let [outside, inside, further] = [1, 5, 8].map(|at| desk.middle_of(at));
    let addresses = |heard: &Heard| -> Vec<bool> {
        let events = heard.borrow_mut().split_off(0);
        let pointed = events.into_iter().map(|event| match event {
            LinkEvent::PointedAt(pointed) => {
                pointed.is_some_and(|Pointed { target, .. }| target == Target::Link(MAP.into()))
            }
            other => panic!("{other:?}"),
        });
        pointed.collect()
    };
    desk.move_to(outside, None);
    assert!(addresses(&heard).is_empty());
    desk.move_to(inside, None);
    desk.move_to(further, None);
    assert_eq!(addresses(&heard), [true]);
    desk.move_to(outside, None);
    assert_eq!(addresses(&heard), [false]);
    desk.move_to(inside, None);
    desk.write("x");
    assert_eq!(addresses(&heard), [true, false]);
}

#[gpui::test]
fn an_address_pasted_over_text_links_it(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[TEXT], cx);
    desk.put_on_clipboard(&format!(" {MAP}\n"));
    desk.select((0, 4), (0, 11));
    desk.press("ctrl-v");
    assert_eq!(desk.text().trim_end(), TEXT);
    let linked = [3, 4, 10, 11].map(|at| desk.address_at(at).is_some());
    assert_eq!(linked, [false, true, true, false]);
    desk.run("editor.undo");
    assert_eq!(desk.address_at(5), None);
    desk.press("ctrl-shift-v");
    assert_eq!(desk.text().trim(), format!("see  {MAP}\n now"));
}

#[gpui::test]
fn an_address_replaces_another_address_and_goes_where_nothing_is_selected(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["https://old.org"], cx);
    desk.put_on_clipboard(MAP);
    desk.select((0, 0), (0, 15));
    desk.press("ctrl-v");
    assert_eq!(desk.text().trim_end(), MAP);
    desk.put_caret(0, 0);
    desk.press("ctrl-v");
    assert_eq!(desk.text().trim_end(), format!("{MAP}{MAP}"));
}

#[gpui::test]
fn an_image_with_its_address_does_not_link_the_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[TEXT], cx);
    let image = CopiedImage {
        width: 1,
        height: 1,
        rgba: vec![0; 4],
    };
    let copied = MemoryClipboard::holding_image(image, Some(MAP));
    desk.cx.update(|_, cx| use_clipboard(copied, cx));
    desk.select((0, 4), (0, 11));
    desk.press("ctrl-v");
    assert_eq!(desk.text().trim_end(), format!("see {MAP} now"));
}

#[gpui::test]
fn a_link_is_removed_as_a_whole_from_a_place_inside_it(cx: &mut TestAppContext) {
    let (mut desk, heard) = Desk::linked(cx);
    assert!(!desk.meets(Condition::OnLink));
    desk.put_caret(0, 7);
    assert!(desk.meets(Condition::OnLink));
    desk.press("alt-enter");
    assert_eq!(opened(&heard), 1);
    desk.run("editor.link.remove");
    assert!([4, 7, 10].iter().all(|at| desk.address_at(*at).is_none()));
    assert!(!desk.meets(Condition::OnLink));
}

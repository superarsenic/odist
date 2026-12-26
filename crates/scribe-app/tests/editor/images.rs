use crate::desk::Desk;
use gpui::{
    Bounds, CursorStyle, ExternalPaths, FileDropEvent, Modifiers, MouseButton, Pixels,
    TestAppContext, point, px,
};
use scribe_app::editor::{ImageForm, NamedPart, Notice, PictureSource, PicturesPasted};
use scribe_app::platform::{CopiedImage, MemoryClipboard, use_clipboard};
use scribe_commands::Condition;
use scribe_core::{BlockPicture, Id, Node, NodeKind, Picture, Position, Text, TextPicture};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

const DOT: &[u8] = include_bytes!("../files/data/dot.png");
const OBJECT: &str = "\u{fffc}";

struct Files(PathBuf);

impl Files {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("scribe-images-{}", Id::generate()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn picture(pixel_width: u32, pixel_height: u32) -> Picture {
    Picture {
        asset: "c".repeat(64),
        pixel_width,
        pixel_height,
        description: String::new(),
    }
}

fn block(pixel_width: u32, pixel_height: u32) -> Node {
    BlockPicture::new(picture(pixel_width, pixel_height)).to_node()
}

fn blue(width: u32, height: u32) -> CopiedImage {
    CopiedImage {
        width,
        height,
        rgba: [0, 0, 255, 255].repeat((width * height) as usize),
    }
}

impl Desk {
    fn with_a_block_picture(width: u32, height: u32, cx: &mut TestAppContext) -> Self {
        let after = Node::paragraph(Text::plain("after"));
        let mut desk = Self::of_nodes(vec![block(width, height), after], cx);
        desk.put_caret(0, 0);
        desk.cx.run_until_parked();
        desk
    }

    fn insert_in_text(&mut self, width: u32, height: u32) {
        let pictures = vec![picture(width, height)];
        self.change(|page| page.insert_pictures(pictures, ImageForm::InText).unwrap());
    }

    fn picture_area(&mut self, paragraph: usize, offset: u32) -> Bounds<Pixels> {
        self.cx.run_until_parked();
        let place = Position::new(self.node(paragraph).id, offset);
        let view = self.view.clone();
        self.cx.update(|_, cx| {
            view.update(cx, |view, _| {
                view.place_to_name(NamedPart::Picture(place)).unwrap()
            })
        })
    }

    fn picture_width(&mut self) -> f32 {
        self.picture_area(0, 0).size.width.into()
    }

    fn on_own_line(&mut self, paragraph: usize) -> BlockPicture {
        BlockPicture::of(&self.node(paragraph)).unwrap()
    }

    fn in_text(&mut self, paragraph: usize, offset: u32) -> TextPicture {
        let node = self.node(paragraph);
        node.picture_in_text(Position::new(node.id, offset).offset)
            .unwrap()
    }

    fn told(&mut self) -> Rc<RefCell<Vec<Notice>>> {
        let told = Rc::new(RefCell::new(Vec::new()));
        let heard = Rc::clone(&told);
        self.cx.update(|_, cx| {
            cx.subscribe(&self.view, move |_, notice: &Notice, _| {
                heard.borrow_mut().push(notice.clone());
            })
            .detach();
        });
        told
    }

    fn brought(&mut self) -> Rc<RefCell<Vec<String>>> {
        let brought = Rc::new(RefCell::new(Vec::new()));
        let heard = Rc::clone(&brought);
        self.cx.update(|_, cx| {
            cx.subscribe(&self.view, move |_, pasted: &PicturesPasted, _| {
                heard.borrow_mut().extend(pasted.0.keys().cloned());
            })
            .detach();
        });
        brought
    }

    fn drop_on(&mut self, position: gpui::Point<Pixels>, files: Vec<PathBuf>) {
        let paths = ExternalPaths(files.into());
        self.cx
            .simulate_event(FileDropEvent::Entered { position, paths });
        self.cx.simulate_event(FileDropEvent::Pending { position });
        self.cx.simulate_event(FileDropEvent::Submit { position });
        self.cx.run_until_parked();
    }
}

#[track_caller]
fn assert_near(one: f32, other: f32) {
    assert!((one - other).abs() <= 8.0, "{one} is not near {other}");
}

#[gpui::test]
fn dragging_a_corner_resizes_a_picture_in_one_undo_step(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    let before = desk.picture_area(0, 0);
    let corner = before.bottom_right();
    desk.cx
        .simulate_mouse_down(corner, MouseButton::Left, Modifiers::none());
    let end = corner - point(px(120.0), px(0.0));
    desk.move_to(corner - point(px(60.0), px(0.0)), Some(MouseButton::Left));
    desk.move_to(end, Some(MouseButton::Left));
    assert_near(desk.picture_width(), 180.0);
    assert!(!desk.meets(Condition::CanUndo));
    desk.cx
        .simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    assert_near(desk.picture_width(), 180.0);
    assert!(desk.on_own_line(0).width_percent.is_some());
    desk.run("editor.undo");
    assert_eq!(desk.picture_area(0, 0).size, before.size);
    assert!(!desk.meets(Condition::CanUndo));
}

#[gpui::test]
fn a_centred_picture_follows_the_corner_and_a_left_corner_grows_to_the_left(
    cx: &mut TestAppContext,
) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    let corner = desk.picture_area(0, 0).bottom_left();
    desk.drag(corner, point(px(100.0), px(0.0)));
    assert_near(desk.picture_width(), 200.0);
    desk.run("editor.undo");
    desk.run("editor.align.center");
    let corner = desk.picture_area(0, 0).bottom_right();
    desk.drag(corner, point(px(-50.0), px(0.0)));
    assert_near(desk.picture_width(), 200.0);
    assert_near(
        desk.picture_area(0, 0).right().into(),
        (corner.x - px(50.0)).into(),
    );
}

#[gpui::test]
fn a_press_on_a_corner_without_moving_changes_nothing(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    let corner = desk.picture_area(0, 0).bottom_right();
    desk.cx.simulate_click(corner, Modifiers::none());
    assert_eq!(desk.on_own_line(0).width_percent, None);
    assert!(!desk.meets(Condition::CanUndo));
    assert!(desk.meets(Condition::OnBlockImage));
}

#[gpui::test]
fn a_corner_let_go_outside_the_window_or_typed_over_goes_back(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    let corner = desk.picture_area(0, 0).bottom_right();
    let away = corner - point(px(100.0), px(0.0));
    desk.cx
        .simulate_mouse_down(corner, MouseButton::Left, Modifiers::none());
    desk.move_to(away, Some(MouseButton::Left));
    desk.move_to(away, None);
    assert_near(desk.picture_width(), 300.0);
    assert!(!desk.meets(Condition::CanUndo));
}

#[gpui::test]
fn the_mouse_shows_which_way_a_corner_can_be_dragged(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    let area = desk.picture_area(0, 0);
    let corners = [
        (area.bottom_right(), CursorStyle::ResizeUpLeftDownRight),
        (area.top_right(), CursorStyle::ResizeUpRightDownLeft),
        (area.bottom_left(), CursorStyle::ResizeUpRightDownLeft),
    ];
    for (corner, cursor) in corners {
        desk.move_to(corner, None);
        let handle = desk.cx.read(|cx| desk.view.read(cx).handle_at_hand());
        let is_rising = handle.map(|handle| handle.is_at_the_top == handle.is_on_the_right);
        assert_eq!(
            is_rising,
            Some(cursor == CursorStyle::ResizeUpRightDownLeft)
        );
    }
    desk.move_to(area.center(), None);
    assert!(
        desk.cx
            .read(|cx| desk.view.read(cx).handle_at_hand())
            .is_none()
    );
}

#[gpui::test]
fn the_commands_change_the_share_of_the_text_width(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    desk.run("editor.image.full");
    let full = desk.picture_width();
    desk.run("editor.image.half");
    assert!((desk.picture_width() * 2.0 - full).abs() < 1.0);
    desk.run("editor.image.wider");
    assert_eq!(desk.on_own_line(0).width_percent, Some(60));
    desk.run("editor.image.full");
    desk.run("editor.image.wider");
    assert_eq!(desk.on_own_line(0).width_percent, Some(100));
    desk.run("editor.image.narrower");
    assert_eq!(desk.on_own_line(0).width_percent, Some(90));
    desk.run("editor.image.original");
    assert_eq!(desk.on_own_line(0).width_percent, None);
    assert!((desk.picture_width() - 300.0).abs() < 1.0);
    desk.run("editor.image.narrower");
    let expected = (300.0 / full * 100.0).round() as u16 - 10;
    assert_eq!(desk.on_own_line(0).width_percent, Some(expected));
}

#[gpui::test]
fn the_commands_need_a_picture_of_their_kind(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    let conditions = [
        Condition::OnImage,
        Condition::OnBlockImage,
        Condition::OnInlineImage,
    ];
    assert_eq!(conditions.map(|c| desk.meets(c)), [true, true, false]);
    desk.put_caret(1, 0);
    assert_eq!(conditions.map(|c| desk.meets(c)), [false; 3]);
    desk.insert_in_text(20, 20);
    desk.select((1, 0), (1, 1));
    assert_eq!(conditions.map(|c| desk.meets(c)), [true, false, true]);
}

#[gpui::test]
fn a_caption_is_written_below_a_picture(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    desk.run("editor.image.caption");
    desk.write("The mill at night");
    assert_eq!(desk.styles()[1], scribe_core::StyleRef::Caption);
    assert_eq!(desk.node(1).text().unwrap().as_str(), "The mill at night");
}

#[gpui::test]
fn a_picture_in_the_text_is_chosen_with_a_click_and_resized_at_its_corner(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["ab"], cx);
    desk.put_caret(0, 1);
    desk.insert_in_text(100, 100);
    desk.select((0, 1), (0, 2));
    for _ in 0..20 {
        desk.run("editor.image.wider");
    }
    assert_eq!(desk.in_text(0, 1).height_percent, 600);
    desk.put_caret(0, 0);
    let before = desk.picture_area(0, 1);
    desk.cx.simulate_click(before.center(), Modifiers::none());
    assert_eq!((desk.anchor(), desk.caret()), ((0, 1), (0, 2)));
    desk.drag(before.bottom_right(), point(px(40.0), px(0.0)));
    let after = desk.picture_area(0, 1);
    assert_near(
        after.size.width.into(),
        (before.size.width + px(40.0)).into(),
    );
    assert_eq!(desk.text().trim_end(), format!("a{OBJECT}b"));
    desk.run("editor.undo");
    assert_eq!(desk.in_text(0, 1).height_percent, 600);
}

#[gpui::test]
fn a_picture_in_the_text_is_set_to_the_height_and_the_middle_of_the_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    desk.insert_in_text(100, 100);
    desk.select((0, 0), (0, 1));
    desk.run("editor.image.wider");
    assert_eq!(desk.in_text(0, 0).height_percent, 125);
    desk.run("editor.image.textHigh");
    assert_eq!(desk.in_text(0, 0).height_percent, 100);
    desk.run("editor.image.centered");
    assert!(desk.in_text(0, 0).is_centered);
    desk.run("editor.image.centered");
    assert!(!desk.in_text(0, 0).is_centered);
}

#[gpui::test]
fn a_picture_moves_between_the_text_and_a_line_of_its_own(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&["one"], cx);
    desk.put_caret(0, 3);
    desk.insert_in_text(40, 20);
    desk.select((0, 3), (0, 4));
    desk.run("editor.image.move");
    assert_eq!(desk.node(1).kind, NodeKind::Image);
    desk.put_caret(1, 0);
    desk.run("editor.image.move");
    assert_eq!(
        desk.node(0).text().unwrap().as_str(),
        format!("one{OBJECT}")
    );
}

#[gpui::test]
fn a_picture_alone_can_be_copied_cut_and_pasted(cx: &mut TestAppContext) {
    let mut desk = Desk::with_a_block_picture(300, 150, cx);
    assert!(desk.page(|page| page.can_run(
        scribe_app::editor::EditorCommand::Copy,
        Condition::HasSelection
    )));
    desk.run("editor.cut");
    assert!(desk.page(|page| page.document().blocks().all(|b| b.kind != NodeKind::Image)));
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    let pictures = |desk: &mut Desk| {
        desk.page(|page| {
            let blocks = page.document().blocks();
            blocks.filter(|b| b.kind == NodeKind::Image).count()
        })
    };
    assert_eq!(pictures(&mut desk), 1);
}

#[gpui::test]
fn an_image_and_copied_files_are_pasted(cx: &mut TestAppContext) {
    let files = Files::new();
    let good = files.write("map.PNG", DOT);
    let bad = files.write("broken.png", b"nothing");
    let mut desk = Desk::new(&[""], cx);
    let (told, brought) = (desk.told(), desk.brought());
    let image = MemoryClipboard::holding_image(blue(30, 10), None);
    desk.cx.update(|_, cx| use_clipboard(image, cx));
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    assert_eq!(desk.on_own_line(0).picture.pixel_width, 30);
    assert_eq!(*brought.borrow(), [desk.on_own_line(0).picture.asset]);
    assert!(told.borrow().is_empty());
    let copied = MemoryClipboard::holding_files(vec![good, bad]);
    desk.cx.update(|_, cx| use_clipboard(copied, cx));
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    assert_eq!(desk.on_own_line(1).picture.pixel_width, 1);
    assert_eq!(
        *told.borrow(),
        [Notice::ImagesRefused(vec!["broken.png".into()])]
    );
    assert!(told.borrow()[0].text().ends_with(": broken.png"));
}

#[gpui::test]
fn text_beside_an_image_is_pasted_as_text(cx: &mut TestAppContext) {
    let mut desk = Desk::new(&[""], cx);
    let image = MemoryClipboard::holding_image(blue(30, 10), Some("cells"));
    desk.cx.update(|_, cx| use_clipboard(image, cx));
    desk.press("ctrl-v");
    desk.cx.run_until_parked();
    assert_eq!(desk.text().trim_end(), "cells");
}

#[gpui::test]
fn dropped_files_are_inserted_where_they_land(cx: &mut TestAppContext) {
    let files = Files::new();
    let picture = files.write("map.png", DOT);
    let notes = files.write("notes.txt", b"text");
    let mut desk = Desk::new(&["one", "two"], cx);
    desk.put_caret(0, 3);
    let first = desk.after(3);
    desk.put_caret(1, 0);
    desk.drop_on(first, vec![picture.clone(), notes]);
    assert_eq!(desk.page(|page| page.document().block_count()), 2);
    desk.drop_on(first, vec![picture]);
    assert_eq!(desk.node(0).text().unwrap().as_str(), "one");
    assert_eq!(desk.node(1).kind, NodeKind::Image);
}

#[gpui::test]
fn a_folder_or_missing_file_is_refused_by_name(cx: &mut TestAppContext) {
    let files = Files::new();
    let folder = files.0.join("folder.png");
    std::fs::create_dir(&folder).unwrap();
    let mut desk = Desk::new(&["one"], cx);
    let told = desk.told();
    let source = PictureSource::Files(vec![folder, files.0.join("gone.png")]);
    let view = desk.view.clone();
    desk.cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.insert_images(source, ImageForm::InText, window, cx);
        });
    });
    desk.cx.run_until_parked();
    assert_eq!(desk.text().trim_end(), "one");
    let names = vec!["folder.png".into(), "gone.png".into()];
    assert_eq!(*told.borrow(), [Notice::ImagesRefused(names)]);
}

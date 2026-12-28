use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_workspace::{Switch, ttrpg_blocks};

fn block_names(shelf: &mut Shelf) -> Vec<String> {
    shelf.cx.run_until_parked();
    shelf.cx.read(|cx| {
        let blocks = shelf.project.read(cx).extension_blocks().iter();
        blocks.map(|block| block.name.to_string()).collect()
    })
}

#[gpui::test]
fn blocks_are_added_and_listed_in_a_tab(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    assert!(block_names(&mut shelf).is_empty());
    shelf.command("app.extensions.ttrpg");
    assert!(shelf.is_turned_on(Switch::TtrpgExtension));
    shelf.wait_for("the blocks are offered", |shelf| {
        block_names(shelf).len() == ttrpg_blocks().len()
    });
    shelf.command("editor.extensionBlock.list");
    assert!(shelf.has("put-Stat block") && shelf.has("put-Trap"));
    assert!(!shelf.has("block-row-1"));
    shelf.point_and_click("put-Trap");
    shelf.cx.simulate_input("Falling stone");
    shelf.strike("ctrl-end");
    shelf.point_and_click("put-Spell");
    shelf.cx.simulate_input("Light");
    let text = shelf.text();
    assert!(text.contains("Falling stone") && text.contains("Light"));
    assert!(shelf.has("block-row-1") && shelf.has("block-row-2"));
    assert!(!shelf.has("block-row-3"));
    shelf.point_and_click("block-row-2");
    shelf.cx.simulate_input("A ");
    assert!(shelf.text().contains("A Falling stone"));

    shelf.command("app.extensions.ttrpg");
    shelf.wait_for("the blocks are gone", |shelf| block_names(shelf).is_empty());
    assert!(!shelf.has("block-row-1"));
    assert!(shelf.text().contains("A Falling stone"));
    finish(&mut shelf);
}

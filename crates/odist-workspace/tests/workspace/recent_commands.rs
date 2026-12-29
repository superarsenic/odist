use crate::computer_settings::Computer;

#[test]
fn the_last_five_commands_are_kept_once_each_with_the_latest_first() {
    let computer = Computer::new();
    let window = computer.window();
    assert!(window.recent_commands().is_empty());
    for id in ["a", "b", "c", "b", "d", "e", "f"] {
        window.remember_command(id);
    }
    assert_eq!(window.recent_commands(), ["f", "e", "d", "b", "c"]);
    window.close().unwrap();
    assert_eq!(computer.window().recent_commands().len(), 5);
}

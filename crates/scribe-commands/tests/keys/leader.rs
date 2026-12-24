use scribe_commands::{Hint, Keymap, Leader, LeaderStep, in_sections};

fn labels(hints: &[Hint]) -> Vec<(&str, &str)> {
    hints
        .iter()
        .map(|hint| (hint.keys.as_str(), hint.label.as_str()))
        .collect()
}

#[test]
fn a_sequence_runs_waits_or_leads_nowhere() {
    let leader = Leader::standard();
    let bold = LeaderStep::Run("editor.format.bold".to_owned());
    assert_eq!(leader.step("fb"), bold);
    assert_eq!(leader.step("f"), LeaderStep::Waiting);
    assert_eq!(leader.step("fq"), LeaderStep::Unknown);
}

#[test]
fn hints_show_groups_and_the_titles_of_commands() {
    let leader = Leader::standard();
    let chapters = leader.hints("c");
    assert!(labels(&chapters).contains(&("n", "New chapter")));
    let top = leader.hints("");
    assert!(labels(&top).contains(&("c", "chapter")));
    assert!(labels(&top).contains(&("k", "more")));
    assert!(leader.hints("zz").is_empty());
}

#[test]
fn hints_come_in_sections_with_groups_first() {
    let titles: Vec<&str> = in_sections(Leader::standard().hints(""))
        .iter()
        .map(|section| section.title)
        .collect();
    assert_eq!(
        titles,
        [
            "Groups",
            "Navigation",
            "Chapters",
            "Projects",
            "Edit",
            "Document",
            "Application"
        ]
    );
}

#[test]
fn sections_that_are_not_ranked_keep_their_order() {
    let hint = |section| Hint {
        section,
        ..Hint::default()
    };
    let sections = in_sections(vec![
        hint("Words"),
        hint("Find"),
        hint("Words"),
        hint("Groups"),
    ]);
    let counted: Vec<(&str, usize)> = sections
        .iter()
        .map(|section| (section.title, section.hints.len()))
        .collect();
    assert_eq!(counted, [("Groups", 1), ("Words", 2), ("Find", 1)]);
}

#[test]
fn commands_of_the_project_are_shown_by_their_id() {
    let mut leader = Leader::standard();
    leader.bind("sx", "editor.style.apply.0193-a");
    assert!(labels(&leader.hints("s")).contains(&("x", "editor.style.apply.0193-a")));
}

#[test]
fn the_shortest_sequence_of_a_command_is_shown() {
    let mut keymap = Keymap::default();
    let italic = "editor.format.italic";
    assert_eq!(keymap.leader.keys_of(italic).as_deref(), Some("Space f i"));
    keymap.leader.bind("x", italic);
    assert_eq!(keymap.leader.keys_of(italic).as_deref(), Some("Space x"));
    keymap.leader.bind("é ", "palette.navigate");
    keymap.leader.bind(" ", "");
    assert_eq!(
        keymap.leader.keys_of("palette.navigate").as_deref(),
        Some("Space é Space")
    );
}

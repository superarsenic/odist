use odist_script::{
    Effect, Facts, LONGEST_RUN, Place, Scope, Script, ScriptProblem, Used, Widget, WidgetId,
};
use serde_json::json;
use std::time::{Duration, Instant};

const GOALS: &str = include_str!("goals.luau");

fn place(title: &str, words: usize) -> Place {
    Place {
        title: title.to_owned(),
        words: Some(words),
        ..Place::default()
    }
}

fn facts(chapter: usize, project: usize) -> Facts {
    Facts {
        chapter: Some(place("One", chapter)),
        project: place("Book", project),
    }
}

fn started(code: &str) -> Script {
    match Script::start("Test", code) {
        Ok(script) => script,
        Err(problem) => panic!("{problem}: {code}"),
    }
}

fn problem_of(code: &str) -> ScriptProblem {
    match Script::start("Test", code) {
        Ok(_) => panic!("it ran: {code}"),
        Err(problem) => problem,
    }
}

fn numbers(widgets: &[Widget]) -> Vec<(WidgetId, Option<f64>)> {
    let numbers = widgets.iter().filter_map(|widget| match widget {
        Widget::Number { id, value, .. } => Some((id.clone(), *value)),
        _ => None,
    });
    numbers.collect()
}

fn texts(widgets: &[Widget]) -> Vec<&str> {
    let texts = widgets.iter().filter_map(|widget| match widget {
        Widget::Text(text) => Some(text.as_str()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn goals_can_be_written_as_an_extension() {
    let mut script = started(GOALS);
    assert_eq!(script.tab().unwrap().title, "Goals");
    assert_eq!(script.commands()[0].title, "Writing goals");
    assert_eq!(script.run_command("show"), Ok(vec![Effect::ShowTab]));

    let mut known = facts(4, 6);
    script.learn(known.clone());
    assert_eq!(script.status(), Ok(None));
    let widgets = script.draw_tab().unwrap();
    assert_eq!(texts(&widgets), ["4 words", "6 words"]);
    assert!(script.asks_for_project_words());
    let fields = numbers(&widgets);
    assert_eq!(fields.len(), 2);

    let effects = script.use_widget(&fields[0].0, Used::Number(Some(8.0)));
    let kept = |scope, value| Effect::Keep {
        scope,
        key: "goal".to_owned(),
        value,
    };
    assert_eq!(effects, Ok(vec![kept(Scope::Chapter, Some(json!(8)))]));
    let data = &mut known.chapter.as_mut().unwrap().data;
    data.insert("goal".to_owned(), json!(8));
    script.learn(known.clone());
    assert_eq!(script.status(), Ok(Some("4 of 8 words".to_owned())));
    let widgets = script.draw_tab().unwrap();
    assert!(widgets.contains(&Widget::Progress {
        part: 0.5,
        label: "4 of 8 words".to_owned()
    }));
    assert_eq!(numbers(&widgets)[0].1, Some(8.0));

    let effects = script.use_widget(&fields[0].0, Used::Number(None));
    assert_eq!(effects, Ok(vec![kept(Scope::Chapter, None)]));
    let effects = script.use_widget(&fields[1].0, Used::Number(Some(12.0)));
    assert_eq!(effects, Ok(vec![kept(Scope::Project, Some(json!(12)))]));
}

#[test]
fn a_field_keeps_its_meaning_when_another_section_goes_away() {
    let mut script = started(GOALS);
    script.learn(facts(4, 6));
    let before = numbers(&script.draw_tab().unwrap());
    script.learn(Facts {
        chapter: None,
        ..facts(4, 6)
    });
    let after = numbers(&script.draw_tab().unwrap());
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].0, before[1].0);
    let gone = script.use_widget(&before[0].0, Used::Number(Some(1.0)));
    assert_eq!(gone, Ok(Vec::new()));
}

#[test]
fn what_an_extension_reads_is_always_current() {
    let mut script =
        started("odist.status(function() return odist.chapter.title .. odist.chapter.words end)");
    for words in [1, 2, 3] {
        script.learn(facts(words, 0));
        assert_eq!(script.status(), Ok(Some(format!("One{words}"))));
    }
}

#[test]
fn a_script_that_never_ends_is_stopped_and_stays_stopped() {
    for body in [
        "while true do end",
        "while true do pcall(function() while true do end end) end",
        "coroutine.wrap(function() while true do end end)()",
        "string.find(string.rep('a', 200), string.rep('a*', 30) .. 'b')",
        "error(setmetatable({}, { __tostring = function() while true do end end }))",
    ] {
        let mut script = started(&format!(
            "odist.command('go', 'Go', function() {body} end) odist.status(function() return 'x' end)"
        ));
        let start = Instant::now();
        assert!(script.run_command("go").is_err(), "{body}");
        assert!(
            start.elapsed() < LONGEST_RUN + Duration::from_secs(2),
            "{body}"
        );
        assert_eq!(script.status(), Err(ScriptProblem::Stopped), "{body}");
    }
    assert_eq!(problem_of("while true do end"), ScriptProblem::Slow);
}

#[test]
fn a_script_cannot_fill_the_memory() {
    for code in [
        "local t = {} while true do t[#t + 1] = {} end",
        "local s = 'x' while true do s = s .. s end",
    ] {
        let problem = problem_of(code);
        let is_stopped = matches!(problem, ScriptProblem::Memory | ScriptProblem::Slow);
        assert!(is_stopped, "{code}: {problem:?}");
    }
}

#[test]
fn a_script_sees_only_lua_and_the_api() {
    for name in [
        "collectgarbage",
        "debug",
        "gcinfo",
        "getfenv",
        "io",
        "loadstring",
        "newproxy",
        "os",
        "package",
        "print",
        "require",
        "setfenv",
        "buffer",
        "vector",
    ] {
        started(&format!("assert({name} == nil)"));
    }
    for change in [
        "string.rep = nil",
        "odist.text = nil",
        "odist.other = 1",
        "odist.project.words = 5",
        "setmetatable(odist, {})",
        "setmetatable(odist.project, {})",
        "getmetatable(odist).__index = nil",
        "getmetatable('').__index = nil",
        "rawset(odist, 'text', 1)",
    ] {
        assert!(
            matches!(problem_of(change), ScriptProblem::Failed(_)),
            "{change}"
        );
    }
}

#[test]
fn values_are_kept_only_when_something_is_used() {
    let refused = [
        "odist.project.data.goal = 5",
        "odist.showTab()",
        "odist.command('a', 'A', function() end) odist.command('a', 'B', function() end)",
        "odist.command('a b', 'A', function() end)",
        "odist.tab(' ', function() end)",
    ];
    for code in refused {
        assert!(
            matches!(problem_of(code), ScriptProblem::Failed(_)),
            "{code}"
        );
    }
    let mut drawing = started("odist.tab('T', function() odist.project.data.a = 1 return {} end)");
    assert!(matches!(drawing.draw_tab(), Err(ScriptProblem::Failed(_))));
    let mut late =
        started("odist.command('a', 'A', function() odist.command('b', 'B', function() end) end)");
    assert!(late.run_command("a").is_err());
    for value in ["{}", "0/0", "function() end", "string.rep('x', 20000)"] {
        let code =
            format!("odist.command('a', 'A', function() odist.project.data.a = {value} end)");
        assert!(started(&code).run_command("a").is_err(), "{value}");
    }
}

#[test]
fn nothing_is_kept_when_a_command_fails_halfway() {
    let mut script =
        started("odist.command('a', 'A', function() odist.project.data.a = 1 error('no') end)");
    let failed = ScriptProblem::Failed("Test:1: no".to_owned());
    assert_eq!(script.run_command("a"), Err(failed));
}

#[test]
fn a_problem_names_the_extension_and_the_line() {
    let ScriptProblem::Failed(text) = problem_of("local a = 1\nlocal b = a.b.c") else {
        panic!("another problem");
    };
    assert!(text.starts_with("Test:2:"), "{text}");
    let ScriptProblem::Failed(text) = problem_of("\n\nlocal = 5") else {
        panic!("another problem");
    };
    assert!(text.starts_with("Test:3:"), "{text}");
}

#[test]
fn a_tab_holds_only_so_much() {
    for rows in [
        "local t = {} for i = 1, 1000 do t[i] = odist.text('x') end return t",
        "return { odist.text(string.rep('x', 5000)) }",
        "return { 5 }",
        "return { { kind = 'window' } }",
        "return 5",
    ] {
        let mut script = started(&format!("odist.tab('T', function() {rows} end)"));
        assert!(
            matches!(script.draw_tab(), Err(ScriptProblem::Failed(_))),
            "{rows}"
        );
    }
}

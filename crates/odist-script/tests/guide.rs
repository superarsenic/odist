use odist_script::{Data, Facts, Place, Script, Used, Widget};

const GUIDE: &str = include_str!("../../../docs/extensions.md");

fn examples() -> Vec<String> {
    let guide = GUIDE.replace("\r\n", "\n");
    let parts = guide.split("\n```lua\n").skip(1);
    parts
        .filter_map(|part| part.split_once("\n```"))
        .map(|(code, _)| code.to_owned())
        .collect()
}

fn place(title: &str, words: Option<usize>, data: &Data) -> Place {
    Place {
        title: title.to_owned(),
        words,
        data: data.clone(),
    }
}

fn situations() -> Vec<Facts> {
    let kept: Data = [("goal", 500.into()), ("mark", 10.into())]
        .map(|(name, value)| (name.to_owned(), value))
        .into();
    let mut situations = Vec::new();
    for data in [Data::new(), kept] {
        for words in [None, Some(0), Some(1200)] {
            for chapter in [None, Some(place("One", words, &data))] {
                let project = place("Book", words, &data);
                situations.push(Facts { chapter, project });
            }
        }
    }
    situations
}

#[test]
fn every_example_of_the_guide_runs() {
    let examples = examples();
    assert!(examples.len() >= 14);
    for code in &examples {
        let check = |result: Result<(), _>| {
            if let Err(problem) = result {
                panic!("{problem}\n{code}");
            }
        };
        for facts in situations() {
            let mut script =
                Script::start("Guide", code).unwrap_or_else(|problem| panic!("{problem}\n{code}"));
            assert!(script.tab().is_some() || script.status().is_ok());
            script.learn(facts);
            check(script.status().map(drop));
            let widgets = script.draw_tab();
            check(widgets.as_ref().map(drop).map_err(Clone::clone));
            assert_eq!(widgets.as_ref().unwrap().is_empty(), script.tab().is_none());
            for widget in widgets.unwrap() {
                match widget {
                    Widget::Button { id, .. } => {
                        check(script.use_widget(&id, Used::Pressed).map(drop));
                    }
                    Widget::Number { id, .. } => {
                        for number in [Some(300.0), None] {
                            check(script.use_widget(&id, Used::Number(number)).map(drop));
                        }
                    }
                    Widget::Section(_) | Widget::Text(_) | Widget::Progress { .. } => {}
                }
            }
            for command in script.commands() {
                check(script.run_command(&command.id).map(drop));
            }
            check(script.draw_tab().map(drop));
            check(script.status().map(drop));
        }
    }
}

fn names_in(code: &str) -> Vec<String> {
    let code = format!("odist.status(function() {code} end)");
    let shown = Script::start("Guide", &code).and_then(|mut script| script.status());
    let Ok(Some(names)) = shown else {
        panic!("{shown:?}: {code}");
    };
    names.split(' ').map(str::to_owned).collect()
}

#[test]
fn the_guide_explains_everything_that_can_be_called() {
    let offered = names_in(
        "local names = {} for name in pairs(odist) do table.insert(names, name) end \
         return table.concat(names, ' ')",
    );
    assert_eq!(offered.len(), 9);
    for name in &offered {
        assert!(GUIDE.contains(&format!("\n### odist.{name}(")), "{name}");
        assert!(GUIDE.contains(&format!("| [`odist.{name}(")), "{name}");
    }
    assert!(GUIDE.contains("\n### odist.chapter") && GUIDE.contains("\n### odist.project"));
}

#[test]
fn the_guide_is_right_about_what_lua_has() {
    let row = |line: &&str| line.starts_with("| `") && line.matches(" | ").count() == 1;
    let table = GUIDE.split("| Available | Not available |").nth(1).unwrap();
    let rows: Vec<&str> = table.lines().skip(2).take_while(row).collect();
    assert_eq!(rows.len(), 3);
    for line in rows {
        let (there, missing) = line.split_once(" | ").unwrap();
        for (cell, wanted) in [(there, "there"), (missing, "missing")] {
            for name in cell.split('`').skip(1).step_by(2) {
                let code = format!("return {name} ~= nil and 'there' or 'missing'");
                assert_eq!(names_in(&code), [wanted], "{name}");
            }
        }
    }
}

#[test]
fn the_messages_in_the_guide_are_those_of_odist() {
    let guide = GUIDE.replace("\r\n", "\n");
    let long = "local n = 0 while true do n += 1 end";
    let hungry = "local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1e6) .. i end";
    for (drawing, code) in [
        (true, "odist.command('a', 'A', print)"),
        (true, "odist.showTab()"),
        (true, "return odist.chapter.title"),
        (false, "odist.project.data.a = {}"),
        (false, "odist.showTab() chapter.data.a = 1"),
        (true, long),
        (true, hungry),
    ] {
        let code = if drawing {
            format!("local function print() end odist.status(function() {code} end)")
        } else {
            format!(
                "local chapter odist.status(function() chapter = odist.chapter or chapter end) \
                 odist.command('a', 'A', function() {code} end)"
            )
        };
        let mut script = Script::start("Guide", &code).unwrap();
        let open = Facts {
            chapter: (!drawing).then(Place::default),
            ..Facts::default()
        };
        script.learn(open);
        let shown = script.status().map(drop);
        script.learn(Facts::default());
        let problem = shown.and_then(|()| script.run_command("a").map(drop));
        let problem = problem.unwrap_err().to_string();
        let message = problem.split_once(": ").map_or(&*problem, |(_, text)| text);
        assert!(guide.contains(&format!("| `{message}` |")), "{problem}");
    }
}

use crate::files::ExtensionCode;
use gpui::{AppContext, Context, EventEmitter, Task};
use odist_script::{Effect, Facts, Script, ScriptProblem, Used, Widget, WidgetId};
use std::sync::Arc;

pub struct ExtensionStopped {
    pub name: String,
    pub problem: ScriptProblem,
}

struct Running {
    serial: u32,
    code: ExtensionCode,
    script: Option<Script>,
    known: Option<(Facts, bool)>,
    widgets: Vec<Widget>,
    status: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtensionCommand {
    pub extension: String,
    pub id: String,
    pub title: String,
}

#[derive(Default)]
pub struct RunningExtensions {
    running: Vec<Running>,
    wanted: Arc<[ExtensionCode]>,
    started: u32,
    starting: Option<Task<()>>,
}

impl EventEmitter<ExtensionStopped> for RunningExtensions {}

impl Running {
    fn refresh(&mut self, facts: Facts, is_shown: bool) -> Result<bool, ScriptProblem> {
        let Some(script) = &mut self.script else {
            return Ok(false);
        };
        let known = (facts, is_shown);
        if self.known.as_ref() == Some(&known) {
            return Ok(false);
        }
        script.learn(known.0.clone());
        self.known = Some(known);
        let status = script.status()?;
        let widgets = if is_shown {
            script.draw_tab()?
        } else {
            Vec::new()
        };
        let is_other = status != self.status || widgets != self.widgets;
        self.status = status;
        self.widgets = widgets;
        Ok(is_other)
    }

    fn stop(&mut self, problem: ScriptProblem) -> ExtensionStopped {
        self.script = None;
        self.widgets.clear();
        self.status = None;
        ExtensionStopped {
            name: self.code.name.clone(),
            problem,
        }
    }
}

impl RunningExtensions {
    pub fn follow(&mut self, wanted: &Arc<[ExtensionCode]>, cx: &mut Context<Self>) {
        if Arc::ptr_eq(&self.wanted, wanted) || self.wanted == *wanted {
            return;
        }
        self.wanted = Arc::clone(wanted);
        self.running
            .retain(|running| wanted.contains(&running.code));
        let is_running = |code: &&ExtensionCode| {
            let mut running = self.running.iter();
            running.any(|running| running.code == **code)
        };
        let new: Vec<_> = wanted.iter().filter(|code| !is_running(code)).collect();
        let new: Vec<ExtensionCode> = new.into_iter().cloned().collect();
        cx.notify();
        let starting = cx.background_spawn(async move {
            let started = new.into_iter().map(|code| {
                let script = Script::start(&code.name, &code.code);
                (code, script)
            });
            started.collect::<Vec<_>>()
        });
        self.starting = Some(cx.spawn(async move |extensions, cx| {
            let started = starting.await;
            let _ = extensions.update(cx, |extensions, cx| {
                for (code, script) in started {
                    extensions.add(code, script, cx);
                }
                cx.notify();
            });
        }));
    }

    fn add(
        &mut self,
        code: ExtensionCode,
        script: Result<Script, ScriptProblem>,
        cx: &mut Context<Self>,
    ) {
        self.started += 1;
        let mut running = Running {
            serial: self.started,
            code,
            script: None,
            known: None,
            widgets: Vec::new(),
            status: None,
        };
        match script {
            Ok(script) => running.script = Some(script),
            Err(problem) => cx.emit(running.stop(problem)),
        }
        self.running.push(running);
        let place = |code: &ExtensionCode| self.wanted.iter().position(|wanted| wanted == code);
        self.running.sort_by_key(|running| place(&running.code));
    }

    pub fn ids(&self) -> Vec<String> {
        let running = self.running.iter();
        running.map(|running| running.code.id.clone()).collect()
    }

    pub fn learn(&mut self, facts: Vec<Facts>, shown: Option<u32>, cx: &mut Context<Self>) {
        let mut is_other = false;
        for (running, facts) in self.running.iter_mut().zip(facts) {
            match running.refresh(facts, shown == Some(running.serial)) {
                Ok(is_changed) => is_other |= is_changed,
                Err(problem) => {
                    is_other = true;
                    cx.emit(running.stop(problem));
                }
            }
        }
        if is_other {
            cx.notify();
        }
    }

    pub fn asks_for_project_words(&self) -> bool {
        let mut scripts = self.running.iter().filter_map(|one| one.script.as_ref());
        scripts.any(Script::asks_for_project_words)
    }

    pub fn tabs(&self) -> Vec<(u32, String)> {
        let running = self.running.iter();
        let tabs = running
            .filter_map(|running| Some((running.serial, running.script.as_ref()?.tab()?.title)));
        tabs.collect()
    }

    pub fn tab_of(&self, extension: &str) -> Option<u32> {
        let mut running = self.running.iter();
        let running = running.find(|running| running.code.id == extension)?;
        running.script.as_ref()?.tab()?;
        Some(running.serial)
    }

    pub fn commands(&self) -> Vec<ExtensionCommand> {
        let of = |running: &Running| {
            let commands = running.script.as_ref().map(Script::commands);
            let commands = commands.unwrap_or_default().into_iter();
            let extension = running.code.id.clone();
            commands.map(move |command| ExtensionCommand {
                extension: extension.clone(),
                id: command.id,
                title: command.title,
            })
        };
        self.running.iter().flat_map(of).collect()
    }

    pub fn statuses(&self) -> Vec<String> {
        let running = self.running.iter();
        running
            .filter_map(|running| running.status.clone())
            .collect()
    }

    pub fn widgets(&self, serial: u32) -> &[Widget] {
        let mut running = self.running.iter();
        running
            .find(|running| running.serial == serial)
            .map_or(&[], |running| &running.widgets)
    }

    pub fn use_widget(
        &mut self,
        serial: u32,
        widget: &WidgetId,
        used: Used,
        cx: &mut Context<Self>,
    ) -> Option<(String, Vec<Effect>)> {
        self.act(
            |running| running.serial == serial,
            |script| script.use_widget(widget, used),
            cx,
        )
    }

    pub fn run_command(
        &mut self,
        extension: &str,
        command: &str,
        cx: &mut Context<Self>,
    ) -> Option<(String, Vec<Effect>)> {
        self.act(
            |running| running.code.id == extension,
            |script| script.run_command(command),
            cx,
        )
    }

    fn act(
        &mut self,
        is_meant: impl Fn(&Running) -> bool,
        action: impl FnOnce(&mut Script) -> Result<Vec<Effect>, ScriptProblem>,
        cx: &mut Context<Self>,
    ) -> Option<(String, Vec<Effect>)> {
        let running = self.running.iter_mut().find(|running| is_meant(running))?;
        let done = action(running.script.as_mut()?);
        running.known = None;
        match done {
            Ok(effects) => Some((running.code.id.clone(), effects)),
            Err(problem) => {
                cx.emit(running.stop(problem));
                cx.notify();
                None
            }
        }
    }
}

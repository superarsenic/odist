use crate::api::{Doing, Shared, offer};
use crate::facts::{Effect, Facts};
use crate::limits::{Clock, limited};
use crate::problem::ScriptProblem;
use crate::widgets::{Drawn, Used, Widget, WidgetId, short};
use mlua::chunk::Compiler;
use mlua::{Error, Function, Lua, Result, Table, Value};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub title: String,
}

pub struct Script {
    lua: Lua,
    clock: Arc<Clock>,
    shared: Shared,
    drawn: Drawn,
    is_stopped: bool,
}

impl Script {
    pub fn start(name: &str, code: &str) -> std::result::Result<Self, ScriptProblem> {
        let shared = Shared::default();
        let prepared = limited().and_then(|(lua, clock)| {
            offer(&lua, &shared)?;
            lua.sandbox(true)?;
            Ok((lua, clock))
        });
        let (lua, clock) = prepared.map_err(|error| ScriptProblem::of(&error))?;
        let mut script = Self {
            lua,
            clock,
            shared,
            drawn: Drawn::default(),
            is_stopped: false,
        };
        let name = format!("={}", name.replace(char::is_control, " "));
        script.run(Doing::Starting, |script| {
            let compiler = Compiler::new().add_mutable_global("odist");
            let chunk = script.lua.load(code).set_name(name);
            chunk.set_compiler(compiler).exec()
        })?;
        Ok(script)
    }

    fn run<T>(
        &mut self,
        doing: Doing,
        work: impl FnOnce(&mut Self) -> Result<T>,
    ) -> std::result::Result<T, ScriptProblem> {
        if self.is_stopped {
            return Err(ScriptProblem::Stopped);
        }
        self.shared.lock().doing = doing;
        self.clock.begin();
        let done = work(self);
        let is_over = self.clock.is_over();
        done.map_err(|error| {
            self.is_stopped = true;
            self.shared.lock().effects.clear();
            if is_over {
                ScriptProblem::Slow
            } else {
                ScriptProblem::of(&error)
            }
        })
    }

    pub fn commands(&self) -> Vec<Command> {
        let state = self.shared.lock();
        let commands = state.commands.iter();
        commands.map(|(command, _)| command.clone()).collect()
    }

    pub fn tab(&self) -> Option<Tab> {
        let state = self.shared.lock();
        state.tab.as_ref().map(|(tab, _)| tab.clone())
    }

    pub fn asks_for_project_words(&self) -> bool {
        self.shared.lock().asks_for_project_words
    }

    pub fn learn(&self, facts: Facts) {
        let mut state = self.shared.lock();
        state.facts = facts;
        state.asks_for_project_words = false;
    }

    pub fn draw_tab(&mut self) -> std::result::Result<Vec<Widget>, ScriptProblem> {
        let view = self
            .shared
            .lock()
            .tab
            .as_ref()
            .map(|(_, view)| view.clone());
        let Some(view) = view else {
            return Ok(Vec::new());
        };
        self.drawn = self.run(Doing::Showing, |_| Drawn::of(&view.call::<Table>(())?))?;
        Ok(self.drawn.widgets.clone())
    }

    pub fn status(&mut self) -> std::result::Result<Option<String>, ScriptProblem> {
        let Some(view) = self.shared.lock().status.clone() else {
            return Ok(None);
        };
        self.run(Doing::Showing, |_| {
            let text = view.call::<Option<String>>(())?;
            text.map(|text| short(&text)).transpose()
        })
    }

    pub fn run_command(&mut self, id: &str) -> std::result::Result<Vec<Effect>, ScriptProblem> {
        let run = {
            let state = self.shared.lock();
            let mut commands = state.commands.iter();
            commands
                .find(|(command, _)| command.id == id)
                .map(|(_, run)| run.clone())
        };
        self.act(run, Value::Nil)
    }

    pub fn use_widget(
        &mut self,
        id: &WidgetId,
        used: Used,
    ) -> std::result::Result<Vec<Effect>, ScriptProblem> {
        let value = match used {
            Used::Pressed | Used::Number(None) => Value::Nil,
            Used::Number(Some(number)) => Value::Number(number),
        };
        self.act(self.drawn.handler(id), value)
    }

    fn act(
        &mut self,
        run: Option<Function>,
        value: Value,
    ) -> std::result::Result<Vec<Effect>, ScriptProblem> {
        let Some(run) = run else {
            return Ok(Vec::new());
        };
        self.run(Doing::Acting, |script| {
            run.call::<()>(value)?;
            if script.clock.is_over() {
                return Err(Error::runtime("too slow"));
            }
            Ok(std::mem::take(&mut script.shared.lock().effects))
        })
    }
}

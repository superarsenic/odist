use crate::facts::{Effect, Facts, Scope};
use crate::script::{Command, Tab};
use crate::widgets::short;
use mlua::{Error, Function, IntoLua, Lua, Result, Table, Value};
use serde_json::Value as Kept;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const MOST_COMMANDS: usize = 50;
const MOST_KEYS: usize = 200;
const LONGEST_KEY: usize = 60;
const LONGEST_TITLE: usize = 28;
const LONGEST_KEPT: usize = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doing {
    #[default]
    Starting,
    Showing,
    Acting,
}

#[derive(Default)]
pub struct State {
    pub doing: Doing,
    pub facts: Facts,
    pub effects: Vec<Effect>,
    pub tab: Option<(Tab, Function)>,
    pub status: Option<Function>,
    pub commands: Vec<(Command, Function)>,
    pub asks_for_project_words: bool,
}

#[derive(Clone, Default)]
pub struct Shared(Arc<Mutex<State>>);

impl Shared {
    pub fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn while_starting(&self) -> Result<MutexGuard<'_, State>> {
        let state = self.lock();
        if state.doing == Doing::Starting {
            Ok(state)
        } else {
            Err(Error::runtime(
                "commands, the tab and the status are named only at the start",
            ))
        }
    }

    fn while_acting(&self) -> Result<MutexGuard<'_, State>> {
        let state = self.lock();
        if state.doing == Doing::Acting {
            Ok(state)
        } else {
            Err(Error::runtime(
                "this is possible only when a command, a button or a field is used",
            ))
        }
    }
}

fn is_id(id: &str) -> bool {
    let is_allowed = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
    !id.is_empty() && id.len() <= LONGEST_KEY && id.chars().all(is_allowed)
}

fn named(text: &str) -> Result<String> {
    let text = short(text)?.trim().to_owned();
    if text.is_empty() {
        return Err(Error::runtime("a title is empty"));
    }
    if text.chars().count() > LONGEST_TITLE {
        return Err(Error::runtime(format!(
            "the title {text:?} has more than {LONGEST_TITLE} letters"
        )));
    }
    Ok(text)
}

fn to_lua(lua: &Lua, kept: Option<&Kept>) -> Result<Value> {
    match kept {
        Some(Kept::Bool(is_on)) => is_on.into_lua(lua),
        Some(Kept::Number(number)) => number.as_f64().into_lua(lua),
        Some(Kept::String(text)) => text.as_str().into_lua(lua),
        _ => Ok(Value::Nil),
    }
}

fn to_keep(value: &Value) -> Result<Option<Kept>> {
    let refused = || Error::runtime("only numbers, texts, true and false can be kept");
    match value {
        Value::Nil => Ok(None),
        Value::Boolean(is_on) => Ok(Some(Kept::Bool(*is_on))),
        Value::Integer(number) => Ok(Some(Kept::from(*number))),
        Value::Number(number) => {
            let whole = *number as i64;
            let kept = if whole as f64 == *number {
                Some(Kept::from(whole))
            } else {
                serde_json::Number::from_f64(*number).map(Kept::Number)
            };
            kept.map(Some).ok_or_else(refused)
        }
        Value::String(text) => {
            let text = text.to_str()?;
            if text.len() > LONGEST_KEPT {
                return Err(Error::runtime("a text is too long to be kept"));
            }
            Ok(Some(Kept::String(text.to_owned())))
        }
        _ => Err(refused()),
    }
}

fn read_only(table: &Table) {
    table.set_readonly(true);
}

fn data(lua: &Lua, shared: &Shared, scope: Scope) -> Result<Table> {
    let reading = shared.clone();
    let get = lua.create_function(move |lua, (_, key): (Table, String)| {
        let state = reading.lock();
        let place = state.facts.place(scope);
        to_lua(lua, place.and_then(|place| place.data.get(&key)))
    })?;
    let writing = shared.clone();
    let set = lua.create_function(move |_, (_, key, value): (Table, String, Value)| {
        let value = to_keep(&value)?;
        if !is_id(&key) {
            return Err(Error::runtime(
                "a name of a value has letters and digits only",
            ));
        }
        let mut state = writing.while_acting()?;
        let Some(place) = state.facts.place_mut(scope) else {
            return Err(Error::runtime("no chapter is open"));
        };
        if place.data.get(&key) == value.as_ref() {
            return Ok(());
        }
        match &value {
            Some(value) => {
                if place.data.len() >= MOST_KEYS && !place.data.contains_key(&key) {
                    return Err(Error::runtime("too many values are kept"));
                }
                place.data.insert(key.clone(), value.clone());
            }
            None => {
                place.data.remove(&key);
            }
        }
        state.effects.push(Effect::Keep { scope, key, value });
        Ok(())
    })?;
    with_access(lua, get, Some(set))
}

fn with_access(lua: &Lua, get: Function, set: Option<Function>) -> Result<Table> {
    let access = lua.create_table()?;
    access.set("__index", get)?;
    access.set("__metatable", false)?;
    if let Some(set) = set {
        access.set("__newindex", set)?;
    }
    let table = lua.create_table()?;
    table.set_metatable(Some(access))?;
    if set_is_missing(&table) {
        read_only(&table);
    }
    Ok(table)
}

fn set_is_missing(table: &Table) -> bool {
    let access = table.metatable();
    access.is_some_and(|access| !access.contains_key("__newindex").unwrap_or(false))
}

fn place(lua: &Lua, shared: &Shared, scope: Scope) -> Result<Table> {
    let data = data(lua, shared, scope)?;
    let shared = shared.clone();
    let get = lua.create_function(move |lua, (_, field): (Table, String)| {
        let mut state = shared.lock();
        if field == "data" {
            return Ok(Value::Table(data.clone()));
        }
        if field == "words" && scope == Scope::Project {
            state.asks_for_project_words = true;
        }
        let Some(place) = state.facts.place(scope) else {
            return Ok(Value::Nil);
        };
        match field.as_str() {
            "title" => place.title.as_str().into_lua(lua),
            "words" => place.words.into_lua(lua),
            _ => Ok(Value::Nil),
        }
    })?;
    with_access(lua, get, None)
}

fn widgets(lua: &Lua, odist: &Table) -> Result<()> {
    for kind in ["section", "text"] {
        let make = lua.create_function(move |lua, text: String| {
            let row = lua.create_table()?;
            row.set("kind", kind)?;
            row.set("text", text)?;
            Ok(row)
        })?;
        odist.set(kind, make)?;
    }
    let progress = lua.create_function(|lua, (part, label): (f64, String)| {
        let row = lua.create_table()?;
        row.set("kind", "progress")?;
        row.set("part", part)?;
        row.set("label", label)?;
        Ok(row)
    })?;
    odist.set("progress", progress)?;
    let number = lua.create_function(
        |lua, (label, value, run, step): (String, Option<f64>, Function, Option<f64>)| {
            let row = lua.create_table()?;
            row.set("kind", "number")?;
            row.set("label", label)?;
            row.set("value", value)?;
            row.set("step", step.unwrap_or(1.0))?;
            row.set("run", run)?;
            Ok(row)
        },
    )?;
    odist.set("number", number)?;
    let button = lua.create_function(|lua, (label, run): (String, Function)| {
        let row = lua.create_table()?;
        row.set("kind", "button")?;
        row.set("label", label)?;
        row.set("run", run)?;
        Ok(row)
    })?;
    odist.set("button", button)
}

pub fn offer(lua: &Lua, shared: &Shared) -> Result<()> {
    let odist = lua.create_table()?;
    widgets(lua, &odist)?;

    let naming = shared.clone();
    let command = lua.create_function(move |_, (id, title, run): (String, String, Function)| {
        let title = named(&title)?;
        let mut state = naming.while_starting()?;
        if !is_id(&id) || state.commands.iter().any(|(known, _)| known.id == id) {
            return Err(Error::runtime(format!(
                "the command {id:?} needs another id"
            )));
        }
        if state.commands.len() >= MOST_COMMANDS {
            return Err(Error::runtime("too many commands"));
        }
        state.commands.push((Command { id, title }, run));
        Ok(())
    })?;
    odist.set("command", command)?;

    let naming = shared.clone();
    let tab = lua.create_function(move |_, (title, view): (String, Function)| {
        let title = named(&title)?;
        let mut state = naming.while_starting()?;
        if state.tab.is_some() {
            return Err(Error::runtime("an extension has one tab"));
        }
        state.tab = Some((Tab { title }, view));
        Ok(())
    })?;
    odist.set("tab", tab)?;

    let naming = shared.clone();
    let status = lua.create_function(move |_, view: Function| {
        naming.while_starting()?.status = Some(view);
        Ok(())
    })?;
    odist.set("status", status)?;

    let showing = shared.clone();
    let show_tab = lua.create_function(move |_, ()| {
        showing.while_acting()?.effects.push(Effect::ShowTab);
        Ok(())
    })?;
    odist.set("showTab", show_tab)?;

    let chapter = place(lua, shared, Scope::Chapter)?;
    let project = place(lua, shared, Scope::Project)?;
    let looking = shared.clone();
    let get = lua.create_function(move |_, (_, field): (Table, String)| {
        let is_open = looking.lock().facts.chapter.is_some();
        Ok(match field.as_str() {
            "chapter" if is_open => Value::Table(chapter.clone()),
            "project" => Value::Table(project.clone()),
            _ => Value::Nil,
        })
    })?;
    let access = lua.create_table()?;
    access.set("__index", get)?;
    access.set("__metatable", false)?;
    odist.set_metatable(Some(access))?;
    read_only(&odist);
    lua.globals().set("odist", odist)
}

use mlua::{Error, Function, Result, Table, Value};

pub const MOST_WIDGETS: usize = 200;
pub const MOST_NUMBER: f64 = 1_000_000_000.0;
const LARGEST_STEP: f64 = 1_000_000.0;
pub const LONGEST_TEXT: usize = 1_000;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WidgetId(String);

#[derive(Clone, Debug, PartialEq)]
pub enum Widget {
    Section(String),
    Text(String),
    Progress {
        part: f64,
        label: String,
    },
    Number {
        id: WidgetId,
        label: String,
        value: Option<f64>,
        step: f64,
    },
    Button {
        id: WidgetId,
        label: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Used {
    Pressed,
    Number(Option<f64>),
}

#[derive(Default)]
pub struct Drawn {
    pub widgets: Vec<Widget>,
    handlers: Vec<(WidgetId, Function)>,
}

pub fn short(text: &str) -> Result<String> {
    if text.chars().count() > LONGEST_TEXT {
        return Err(Error::runtime("a text is too long"));
    }
    Ok(text.replace(char::is_control, " "))
}

impl Drawn {
    pub fn of(rows: &Table) -> Result<Self> {
        let mut drawn = Self::default();
        let mut section = String::new();
        for index in 1..=rows.raw_len() {
            let row: Table = match rows.raw_get(index)? {
                Value::Nil | Value::Boolean(false) => continue,
                Value::Table(row) => row,
                _ => return Err(Error::runtime("a tab holds only what odist makes")),
            };
            if drawn.widgets.len() >= MOST_WIDGETS {
                return Err(Error::runtime("a tab holds too much"));
            }
            let text = |field: &str| short(&row.raw_get::<String>(field)?);
            let widget = match row.raw_get::<String>("kind")?.as_str() {
                "section" => {
                    section = text("text")?;
                    Widget::Section(section.clone())
                }
                "text" => Widget::Text(text("text")?),
                "progress" => Widget::Progress {
                    part: part_of_one(row.raw_get("part")?),
                    label: text("label")?,
                },
                "number" => {
                    let label = text("label")?;
                    let value = row.raw_get::<Option<f64>>("value")?;
                    Widget::Number {
                        id: drawn.handled(&section, &label, row.raw_get("run")?),
                        label,
                        value: value.and_then(whole),
                        step: whole(row.raw_get("step")?).unwrap_or(1.0).min(LARGEST_STEP),
                    }
                }
                "button" => {
                    let label = text("label")?;
                    Widget::Button {
                        id: drawn.handled(&section, &label, row.raw_get("run")?),
                        label,
                    }
                }
                _ => return Err(Error::runtime("a tab holds only what odist makes")),
            };
            drawn.widgets.push(widget);
        }
        Ok(drawn)
    }

    fn handled(&mut self, section: &str, label: &str, run: Function) -> WidgetId {
        let mut count = 0;
        let id = loop {
            let id = WidgetId(format!("{section}/{label}/{count}"));
            if self.handlers.iter().all(|(known, _)| *known != id) {
                break id;
            }
            count += 1;
        };
        self.handlers.push((id.clone(), run));
        id
    }

    pub fn handler(&self, wanted: &WidgetId) -> Option<Function> {
        let mut handlers = self.handlers.iter();
        handlers
            .find(|(id, _)| id == wanted)
            .map(|(_, run)| run.clone())
    }
}

fn whole(number: f64) -> Option<f64> {
    let number = number.floor().min(MOST_NUMBER);
    (number > 0.0).then_some(number)
}

fn part_of_one(part: f64) -> f64 {
    if part.is_nan() {
        0.0
    } else {
        part.clamp(0.0, 1.0)
    }
}

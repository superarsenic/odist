use super::parts::Parts;
use crate::office::moment;
use crate::office::tree::Element;
use odist_core::{Annotation, Id};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

const COMMENT: &str = odist_core::edit::COMMENT;
const AUTHOR_NAME: &str = "authorName";
const RESOLVED: &str = "resolved";
const LONGEST_THREAD: usize = 1000;

#[derive(Default)]
pub struct Authors(HashMap<String, Id>);

impl Authors {
    pub fn id(&mut self, name: &str) -> Id {
        *self.0.entry(name.to_owned()).or_insert_with(Id::generate)
    }

    pub fn record(&mut self, kind: &str, element: &Element) -> Annotation {
        let name = element.attribute("w:author").unwrap_or_default().trim();
        let date = element.attribute("w:date");
        let mut data = Map::new();
        data.insert(AUTHOR_NAME.to_owned(), name.into());
        Annotation {
            id: Id::generate(),
            kind: kind.into(),
            author: self.id(name),
            created_ms: date.and_then(moment::milliseconds_of).unwrap_or(0),
            parent: None,
            text: Arc::from(""),
            former_look: None,
            data: Value::Object(data),
        }
    }
}

pub struct Remark {
    pub record: Annotation,
    parent: Option<String>,
}

#[derive(Default)]
pub struct Remarks {
    pub all: HashMap<String, Remark>,
    order: Vec<String>,
}

impl Remarks {
    pub fn read(parts: &Parts, authors: &mut Authors) -> Self {
        let mut remarks = Self::default();
        let mut ids_by_mark: HashMap<&str, &str> = HashMap::new();
        let comments = parts.comments.iter();
        let comments = comments.flat_map(|comments| comments.all("w:comment"));
        for comment in comments {
            let Some(id) = comment.attribute("w:id") else {
                continue;
            };
            let lines: Vec<String> = comment.all("w:p").map(line_of).collect();
            let text = lines.join("\n").trim().to_owned();
            if text.is_empty() || remarks.all.contains_key(id) {
                continue;
            }
            for paragraph in comment.all("w:p") {
                if let Some(mark) = paragraph.attribute("w14:paraId") {
                    ids_by_mark.insert(mark, id);
                }
            }
            let mut record = authors.record(COMMENT, comment);
            record.text = text.into();
            let parent = None;
            remarks.all.insert(id.to_owned(), Remark { record, parent });
            remarks.order.push(id.to_owned());
        }
        let threads = parts.threads.iter().flat_map(Element::elements);
        for thread in threads {
            let id = |name| ids_by_mark.get(thread.attribute(name)?).copied();
            let Some(own) = id("w15:paraId") else {
                continue;
            };
            let parent = id("w15:paraIdParent").filter(|parent| *parent != own);
            let is_done = matches!(thread.attribute("w15:done"), Some("1" | "true"));
            if let Some(remark) = remarks.all.get_mut(own) {
                remark.parent = parent.map(str::to_owned);
                if let Some(data) = remark.record.data.as_object_mut()
                    && is_done
                    && parent.is_none()
                {
                    data.insert(RESOLVED.to_owned(), true.into());
                }
            }
        }
        remarks
    }

    fn root_of<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        let next = |id: &&'a str| self.all.get(*id)?.parent.as_deref();
        let mut chain = std::iter::successors(Some(id), next).take(LONGEST_THREAD);
        chain.find(|id| {
            self.all
                .get(*id)
                .is_some_and(|remark| remark.parent.is_none())
        })
    }

    pub fn thread(&self, id: &str) -> Option<Id> {
        let root = self.root_of(id).filter(|root| *root == id)?;
        self.all.get(root).map(|remark| remark.record.id)
    }

    pub fn placed(&self, is_placed: impl Fn(Id) -> bool) -> Vec<Annotation> {
        let of = |id: &String| {
            let remark = self.all.get(id)?;
            let root = self.all.get(self.root_of(id)?)?.record.id;
            let is_root = root == remark.record.id;
            is_placed(root).then(|| Annotation {
                parent: (!is_root).then_some(root),
                ..remark.record.clone()
            })
        };
        self.order.iter().filter_map(of).collect()
    }
}

fn line_of(paragraph: &Element) -> String {
    let mut line = String::new();
    add_line(paragraph, &mut line);
    line
}

fn add_line(around: &Element, line: &mut String) {
    for child in around.elements() {
        match &*child.name {
            "w:t" => line.push_str(&child.text()),
            "w:tab" => line.push('\t'),
            "w:br" | "w:cr" => line.push('\n'),
            "w:pPr" | "w:rPr" | "w:del" => {}
            _ => add_line(child, line),
        }
    }
}

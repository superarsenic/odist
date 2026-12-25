use crate::panes::{Branch, LARGEST_PANE_COUNT, Leaf, Node, Panes, SMALLEST_SHARE, SplitDirection};
use crate::{PaneId, ProjectPath};
use serde_json::{Value, json};

const RIGHT: &str = "right";
const DOWN: &str = "down";
const USUAL_SHARE: f64 = 0.5;

type Find<'a> = &'a mut dyn FnMut(ProjectPath) -> Option<ProjectPath>;

struct Reader<'a> {
    find: Find<'a>,
    count: usize,
    active: Option<usize>,
}

impl Reader<'_> {
    fn node(&mut self, value: &Value) -> Option<Node> {
        let Some(split) = value.get("split") else {
            return self.leaf(value).map(Node::Leaf);
        };
        let first = self.node(&value["first"]);
        let second = self.node(&value["second"]);
        let (first, second) = match (first, second) {
            (Some(first), Some(second)) => (first, second),
            (first, second) => return first.or(second),
        };
        let share = value["share"].as_f64().unwrap_or(USUAL_SHARE);
        Some(Node::Branch(Box::new(Branch {
            direction: match split.as_str() {
                Some(DOWN) => SplitDirection::Down,
                _ => SplitDirection::Right,
            },
            share: share.clamp(SMALLEST_SHARE, 1.0 - SMALLEST_SHARE),
            first,
            second,
        })))
    }

    fn leaf(&mut self, value: &Value) -> Option<Leaf> {
        if self.count == LARGEST_PANE_COUNT {
            return None;
        }
        let chapter = ProjectPath::new(value["chapter"].as_str()?)?;
        let chapter = (self.find)(chapter)?;
        if self.active.is_none() && value["active"].as_bool() == Some(true) {
            self.active = Some(self.count);
        }
        self.count += 1;
        Some(Leaf {
            id: PaneId::default(),
            chapter: Some(chapter),
        })
    }
}

impl Panes {
    pub fn to_json(&self) -> Value {
        self.described(&self.root)
    }

    fn described(&self, node: &Node) -> Value {
        match node {
            Node::Leaf(leaf) => {
                let chapter = leaf.chapter.as_ref().map_or("", ProjectPath::as_str);
                if leaf.id == self.active {
                    json!({"chapter": chapter, "active": true})
                } else {
                    json!({"chapter": chapter})
                }
            }
            Node::Branch(branch) => json!({
                "split": match branch.direction {
                    SplitDirection::Right => RIGHT,
                    SplitDirection::Down => DOWN,
                },
                "share": branch.share,
                "first": self.described(&branch.first),
                "second": self.described(&branch.second),
            }),
        }
    }

    pub fn from_json(value: &Value, find: Find<'_>) -> Self {
        let mut reader = Reader {
            find,
            count: 0,
            active: None,
        };
        match reader.node(value) {
            Some(root) => Self::with_root(root, reader.active),
            None => Self::default(),
        }
    }

    pub fn from_text(text: &str, find: Find<'_>) -> Self {
        let value = serde_json::from_str(text).unwrap_or(Value::Null);
        Self::from_json(&value, find)
    }
}

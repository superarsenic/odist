use super::budget::Budget;
use super::css::{Declaration, declarations, without_comments};
use super::tree::Element;
use crate::ImportError;
use std::collections::HashMap;

struct Rule {
    selector: Selector,
    strength: [usize; 3],
    declarations: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Selector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

#[derive(Default)]
pub struct Sheet {
    declarations: Vec<Vec<Declaration>>,
    rules: Vec<Rule>,
    by_name: HashMap<String, Vec<usize>>,
}

impl Sheet {
    pub fn add(&mut self, text: &str) {
        let text = without_comments(text)
            .replace("<!--", " ")
            .replace("-->", " ");
        let mut rest = text.as_str();
        while let Some((before, after)) = rest.split_once('{') {
            let selectors = before.rsplit([';', '}']).next().unwrap_or_default();
            let (block, after) = block_and_rest(after);
            rest = after;
            if !selectors.trim_start().starts_with('@') {
                self.add_rules(selectors, block);
            }
        }
    }

    pub fn of(&self, element: &Element, budget: &Budget) -> Result<Vec<&Declaration>, ImportError> {
        let classes = element.attribute("class").unwrap_or_default();
        let id = element.attribute("id").unwrap_or_default();
        let mut names = vec![element.name().to_owned(), format!("#{id}")];
        let classes = classes.split_ascii_whitespace();
        names.extend(classes.map(|class| format!(".{class}")));
        names.sort_unstable();
        names.dedup();
        let mut found = Vec::new();
        for name in names {
            for index in self.by_name.get(&name).map_or(&[][..], Vec::as_slice) {
                budget.step()?;
                let rule = self.rules.get(*index);
                if let Some(rule) = rule.filter(|rule| rule.selector.fits(element)) {
                    found.push((rule.strength, *index, rule.declarations));
                }
            }
        }
        found.sort_unstable();
        let blocks = found
            .iter()
            .filter_map(|(_, _, declarations)| self.declarations.get(*declarations));
        Ok(blocks.flatten().collect())
    }

    fn add_rules(&mut self, selectors: &str, block: &str) {
        let found: Vec<Selector> = selectors.split(',').filter_map(Selector::read).collect();
        let block = declarations(block);
        if found.is_empty() || block.is_empty() {
            return;
        }
        for selector in found {
            let names = self.by_name.entry(selector.name()).or_default();
            names.push(self.rules.len());
            self.rules.push(Rule {
                strength: selector.strength(),
                selector,
                declarations: self.declarations.len(),
            });
        }
        self.declarations.push(block);
    }
}

impl Selector {
    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let is_part =
            |letter: char| letter.is_alphanumeric() || matches!(letter, '-' | '_' | '.' | '#');
        if text.is_empty() || !text.chars().all(is_part) {
            return None;
        }
        let (tag, mut rest) = split_before_mark(text);
        let mut selector = Self {
            tag: (!tag.is_empty()).then(|| tag.to_ascii_lowercase()),
            ..Self::default()
        };
        while let Some(mark) = rest.chars().next() {
            let (name, after) = split_before_mark(rest.get(1..)?);
            match mark {
                _ if name.is_empty() => return None,
                '#' if selector.id.is_none() => selector.id = Some(name.to_owned()),
                '.' => selector.classes.push(name.to_owned()),
                _ => return None,
            }
            rest = after;
        }
        Some(selector)
    }

    fn name(&self) -> String {
        match (&self.id, self.classes.first(), &self.tag) {
            (Some(id), _, _) => format!("#{id}"),
            (None, Some(class), _) => format!(".{class}"),
            (None, None, tag) => tag.clone().unwrap_or_default(),
        }
    }

    fn strength(&self) -> [usize; 3] {
        [
            usize::from(self.id.is_some()),
            self.classes.len(),
            usize::from(self.tag.is_some()),
        ]
    }

    fn fits(&self, element: &Element) -> bool {
        let classes = element.attribute("class").unwrap_or_default();
        let has = |wanted: &String| {
            classes
                .split_ascii_whitespace()
                .any(|class| class == wanted)
        };
        let has_id = |id| element.attribute("id") == Some(id);
        self.tag.as_deref().is_none_or(|tag| tag == element.name())
            && self.id.as_deref().is_none_or(has_id)
            && self.classes.iter().all(has)
    }
}

fn split_before_mark(text: &str) -> (&str, &str) {
    text.split_at(text.find(['.', '#']).unwrap_or(text.len()))
}

fn block_and_rest(text: &str) -> (&str, &str) {
    let mut depth = 1_usize;
    let end = text.find(|letter: char| {
        match letter {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        depth == 0
    });
    let (block, rest) = text.split_at(end.unwrap_or(text.len()));
    (block, rest.strip_prefix('}').unwrap_or(rest))
}

#[cfg(test)]
mod tests {
    use super::{Selector, Sheet};
    use crate::html::budget::Budget;
    use crate::html::tree::Tree;

    fn colors_of(sheet: &str, html: &str) -> Vec<String> {
        let budget = Budget::usual();
        let tree = Tree::read(html, &budget).unwrap();
        let mut found = Sheet::default();
        found.add(sheet);
        let mut open = vec![Tree::root()];
        let mut paragraph = None;
        while let Some(index) = open.pop() {
            let element = tree.element(index);
            paragraph = paragraph.or(element.filter(|element| element.name() == "p"));
            open.extend(tree.children(index));
        }
        let rules = found.of(paragraph.unwrap(), &budget).unwrap();
        rules.iter().map(|rule| rule.value.clone()).collect()
    }

    #[test]
    fn the_more_exact_rule_comes_last() {
        let sheet = "<!-- @import 'x'; @page {size:a4} @media print { p { color:never } }\n\
                     #top {color:id} p.a.b {color:both} .a, .b {color:one} p {color:tag}\n\
                     p.c {color:other} td p {color:inner} p:hover {color:over} -->";
        assert_eq!(
            colors_of(sheet, "<p class='b a' id=top>x</p>"),
            ["tag", "one", "one", "both", "id"]
        );
        assert_eq!(colors_of(sheet, "<p>x</p>"), ["tag"]);
        assert!(colors_of("p {color", "<p>x</p>").is_empty());
        assert_eq!(colors_of("p {color:red", "<p>x</p>"), ["red"]);
    }

    #[test]
    fn only_simple_selectors_are_read() {
        let refused = [
            "",
            "a b",
            "a>b",
            "*",
            "a[b]",
            "a::before",
            ".",
            "a..b",
            "#a#b",
        ];
        assert!(refused.iter().all(|text| Selector::read(text).is_none()));
    }
}

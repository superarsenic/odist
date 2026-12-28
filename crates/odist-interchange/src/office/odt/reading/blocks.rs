use super::Translator;
use super::inline::{Line, plain_text};
use super::lists::{Item, continued};
use super::looks::length;
use crate::ImportError;
use crate::office::tree::Element;
use odist_core::{MAX_HEADING_LEVEL, MAX_TEXT_COLUMNS};

const USUAL_CONTENTS_LEVELS: u8 = 10;

#[derive(Clone, Copy)]
pub struct ListPlace<'a> {
    list: u32,
    style: Option<&'a str>,
    level: u8,
    item: Option<Item>,
}

pub fn outline_target(heading: &str) -> String {
    let is_number = |letter: char| letter.is_ascii_digit() || letter == '.' || letter == ' ';
    format!("{}|outline", heading.trim_start_matches(is_number).trim())
}

fn columns_in(properties: Option<&Element>) -> Option<u8> {
    let columns = properties?.child("style:columns")?;
    let count = columns.number::<u8>("fo:column-count")?;
    Some(count.clamp(1, MAX_TEXT_COLUMNS))
}

impl<'a> Translator<'a> {
    pub fn page_columns(&self) -> u8 {
        columns_in(self.styles.page).unwrap_or(1)
    }

    pub fn section(&self) -> Element {
        let mut section = Element::named("w:sectPr");
        section.add(Element::named("w:type").with("w:val", "continuous"));
        if let Some(page) = self.styles.page {
            let mut size = Element::named("w:pgSz");
            if let Some(width) = length(page, &["fo:page-width"]) {
                size = size.with("w:w", width);
            }
            let mut margins = Element::named("w:pgMar");
            for (name, names) in [
                ("w:left", ["fo:margin-left", "fo:margin"]),
                ("w:right", ["fo:margin-right", "fo:margin"]),
            ] {
                if let Some(margin) = length(page, &names) {
                    margins = margins.with(name, margin);
                }
            }
            section.add(size);
            section.add(margins);
        }
        let columns = Element::named("w:cols").with("w:num", self.columns.to_string());
        section.holding(columns.with("w:space", "24pt"))
    }

    fn change_columns(&mut self, columns: u8) {
        if columns == self.columns || self.depth > 0 {
            return;
        }
        if !self.out.is_empty() {
            let properties = Element::named("w:pPr").holding(self.section());
            self.out.push(Element::named("w:p").holding(properties));
        }
        self.columns = columns;
    }

    pub fn contents_of(&mut self, holder: &'a Element) -> Result<Vec<Element>, ImportError> {
        let out = std::mem::take(&mut self.out);
        let line = std::mem::take(&mut self.line);
        let breaks_page = std::mem::take(&mut self.breaks_page);
        self.depth += 1;
        self.read_blocks(holder, None)?;
        self.depth -= 1;
        self.breaks_page = breaks_page;
        self.line = line;
        Ok(std::mem::replace(&mut self.out, out))
    }

    pub fn read_blocks(
        &mut self,
        holder: &'a Element,
        mut place: Option<ListPlace<'a>>,
    ) -> Result<(), ImportError> {
        for child in holder.elements() {
            self.read_block(child, &mut place)?;
        }
        Ok(())
    }

    pub fn read_block(
        &mut self,
        block: &'a Element,
        place: &mut Option<ListPlace<'a>>,
    ) -> Result<(), ImportError> {
        self.budget.step()?;
        match &*block.name {
            "text:p" | "text:h" => self.read_paragraph(block, place)?,
            "text:list" => self.read_list(block, *place)?,
            "table:table" => self.read_table(block)?,
            "text:section" => self.read_section(block, place)?,
            "text:table-of-content" => self.read_contents(block)?,
            "text:tracked-changes"
            | "text:sequence-decls"
            | "text:variable-decls"
            | "text:user-field-decls"
            | "text:dde-connection-decls"
            | "text:soft-page-break"
            | "office:forms"
            | "office:annotation" => {}
            name if name.starts_with("draw:") => {
                self.line = Line::default();
                self.read_drawing(block, None)?;
                if !self.line.content.is_empty() {
                    self.finish_line();
                }
            }
            "text:change-start" | "text:change-end" | "text:change" => {
                self.line = Line::default();
                self.read_change(block)?;
                if !self.line.content.is_empty() {
                    self.finish_line();
                }
            }
            name if name.ends_with("-source") => {}
            _ => {
                for child in block.elements() {
                    self.read_block(child, place)?;
                }
            }
        }
        Ok(())
    }

    fn read_section(
        &mut self,
        section: &'a Element,
        place: &mut Option<ListPlace<'a>>,
    ) -> Result<(), ImportError> {
        if section.attribute("text:display") == Some("none") {
            return Ok(());
        }
        let style = section.attribute("text:style-name");
        let look = self
            .styles
            .property("section", style, "style:section-properties");
        let outer = self.columns;
        let columns = columns_in(look).filter(|columns| *columns > 1);
        self.change_columns(columns.unwrap_or(outer));
        for child in section.elements() {
            self.read_block(child, place)?;
        }
        self.change_columns(outer);
        Ok(())
    }

    fn read_list(
        &mut self,
        list: &'a Element,
        outer: Option<ListPlace<'a>>,
    ) -> Result<(), ImportError> {
        let own = list.attribute("text:style-name");
        let style = own.or(outer.and_then(|outer| outer.style));
        let level = outer.map_or(0, |outer| outer.level + 1);
        let level = level.min(odist_core::LIST_LEVEL_COUNT - 1);
        let known = outer.filter(|outer| outer.style == style);
        let id = match known {
            Some(outer) => outer.list,
            None => self.lists.begin(list, style, &self.styles),
        };
        for child in list.elements() {
            let is_item = &*child.name == "text:list-item";
            if !is_item && &*child.name != "text:list-header" {
                continue;
            }
            let mut item = Item { list: id, level };
            if let Some(start) = child.number("text:start-value").filter(|_| is_item) {
                item = self.lists.started_at(item, start);
            }
            let place = ListPlace {
                list: id,
                style,
                level,
                item: is_item.then_some(item),
            };
            self.read_blocks(child, Some(place))?;
        }
        Ok(())
    }

    fn read_contents(&mut self, contents: &'a Element) -> Result<(), ImportError> {
        let source = contents.child("text:table-of-content-source");
        let levels = source.and_then(|source| source.number::<u8>("text:outline-level"));
        let levels = levels.unwrap_or(USUAL_CONTENTS_LEVELS);
        let levels = levels.clamp(1, MAX_HEADING_LEVEL);
        let templates = || {
            let templates = source.into_iter().flat_map(Element::elements);
            templates.filter(|child| &*child.name == "text:table-of-content-entry-template")
        };
        let shows_pages = templates().next().is_none()
            || templates().any(|template| template.child("text:index-entry-page-number").is_some());
        let title = contents.within(&["text:index-body", "text:index-title"]);
        if let Some(title) = title {
            self.read_blocks(title, None)?;
        }
        let switch = if shows_pages { "" } else { " \\n" };
        let code = format!("TOC \\o \"1-{levels}\"{switch}");
        let field = Element::named("w:fldSimple").with("w:instr", code);
        self.out.push(Element::named("w:p").holding(field));
        Ok(())
    }

    fn read_paragraph(
        &mut self,
        paragraph: &'a Element,
        place: &mut Option<ListPlace<'a>>,
    ) -> Result<(), ImportError> {
        let style = paragraph.attribute("text:style-name");
        let mut shape = self.styles.paragraph(style);
        let known_level = self.styles.outline_level(style);
        let is_heading = &*paragraph.name == "text:h";
        let written = paragraph.number::<u8>("text:outline-level");
        let level = written.unwrap_or(1).max(1);
        let mut item = None;
        if let Some(place) = place {
            item = place.item.take();
            if item.is_none() {
                continued(&self.styles, place.style, place.level, &mut shape.paragraph);
            }
        } else if is_heading
            && let Some(list) = self.lists.outline
            && paragraph.attribute("text:is-list-header") != Some("true")
        {
            let level = (level - 1).min(odist_core::LIST_LEVEL_COUNT - 1);
            item = Some(Item { list, level });
        }
        let heading = (is_heading && known_level.is_none()).then_some(level);
        self.breaks_page |= shape.starts_page;
        let ends_page = shape.ends_page;
        self.line = Line {
            shape,
            item,
            heading,
            ..Line::default()
        };
        if is_heading {
            let name = outline_target(&plain_text(paragraph));
            self.add_bookmark(&name);
        }
        self.read_inline(paragraph, &super::inline::Around::default())?;
        self.finish_line();
        self.breaks_page |= ends_page;
        Ok(())
    }

    pub fn finish_line(&mut self) {
        let line = std::mem::take(&mut self.line);
        let mut look = line.shape.paragraph;
        if let Some(style) = line.shape.style {
            look.value("w:pStyle", style);
        }
        if let Some(level) = line.heading {
            look.value("w:outlineLvl", (level - 1).to_string());
        }
        if let Some(item) = line.item {
            let level = Element::named("w:ilvl").with("w:val", item.level.to_string());
            let list = Element::named("w:numId").with("w:val", item.list.to_string());
            look.add(Element::named("w:numPr").holding(level).holding(list));
        }
        if std::mem::take(&mut self.breaks_page) {
            look.value("w:pageBreakBefore", "1");
        }
        let mut mark = Element::named("w:rPr");
        if let Some((_, insertion)) = self.insertions.last() {
            mark.add(insertion.clone());
        }
        if let Some(deletion) = &self.deletion {
            mark.add(deletion.clone());
        }
        let mut paragraph = Element::named("w:p");
        paragraph.add(look.into_element("w:pPr").holding(mark));
        for part in line.content {
            paragraph.add(part);
        }
        self.out.push(paragraph);
    }

    pub fn read_change(&mut self, change: &'a Element) -> Result<(), ImportError> {
        let id = change.attribute("text:change-id").unwrap_or_default();
        if &*change.name == "text:change-end" {
            self.insertions.retain(|(known, _)| *known != id);
            self.formats.retain(|(known, _)| *known != id);
            return Ok(());
        }
        let kinds = self.regions.get(id).copied();
        let mut kinds = kinds.into_iter().flat_map(Element::elements);
        let Some(kind) = kinds.next() else {
            return Ok(());
        };
        let wrapper = |name| {
            let origin = kind.child("office:change-info");
            let text = |name| {
                origin
                    .and_then(|origin| origin.child(name))
                    .map(Element::text)
            };
            Element::named(name)
                .with("w:author", text("dc:creator").unwrap_or_default())
                .with("w:date", text("dc:date").unwrap_or_default())
        };
        match (&*kind.name, &*change.name) {
            ("text:insertion", "text:change-start") => {
                self.insertions.push((id, wrapper("w:ins")));
            }
            ("text:format-change", "text:change-start") => {
                self.formats.push((id, wrapper("w:rPrChange")));
            }
            ("text:deletion", _) if self.deletion.is_none() => {
                self.regions.remove(id);
                self.deletion = Some(wrapper("w:del"));
                self.read_deleted(kind)?;
                self.deletion = None;
            }
            _ => {}
        }
        Ok(())
    }

    fn read_deleted(&mut self, region: &'a Element) -> Result<(), ImportError> {
        let mut blocks = Vec::new();
        collect_deleted(region, &mut blocks);
        let around = super::inline::Around::default();
        let is_text = |block: &&Element| matches!(&*block.name, "text:p" | "text:h");
        let Some((first, rest)) = blocks.split_first() else {
            return Ok(());
        };
        let Some((last, middle)) = rest.split_last() else {
            if is_text(first) {
                return self.read_inline(first, &around);
            }
            return self.read_block(first, &mut None);
        };
        let own = self.line.shape.clone();
        let keeps_own = self.line.has_kept;
        let item = self.line.item;
        let shape_of = |reader: &Self, block: &'a Element| {
            reader.styles.paragraph(block.attribute("text:style-name"))
        };
        if is_text(first) {
            if !keeps_own {
                self.line.shape = shape_of(self, first);
                self.line.item = None;
            }
            self.read_inline(first, &around)?;
        }
        self.finish_line();
        if !is_text(first) {
            self.read_block(first, &mut None)?;
        }
        for block in middle {
            self.read_block(block, &mut None)?;
        }
        if !is_text(last) {
            self.read_block(last, &mut None)?;
        }
        self.line = Line::default();
        if keeps_own {
            self.line.shape = if is_text(last) {
                shape_of(self, last)
            } else {
                own
            };
        } else {
            self.line.shape = own;
            self.line.item = item;
        }
        if is_text(last) {
            self.read_inline(last, &around)?;
        }
        Ok(())
    }
}

fn collect_deleted<'a>(around: &'a Element, found: &mut Vec<&'a Element>) {
    for child in around.elements() {
        match &*child.name {
            "text:p" | "text:h" | "table:table" => found.push(child),
            "office:change-info" => {}
            _ => collect_deleted(child, found),
        }
    }
}

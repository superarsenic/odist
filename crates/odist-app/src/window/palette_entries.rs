use super::languages::LanguageOf;
use super::spelling::WordList;
use crate::files::title;
use crate::keys::OwnCommand;
use gpui::SharedString;
use odist_commands::{Category, Command, FuzzyMatch, PROJECT_MENU, ProjectEntry, best_matches};
use odist_core::style::BlockType;
use odist_core::style::BoxStyleRef;
use odist_core::{CharacterStyleRef, ColorChoice, Document, Id, Text};
use odist_interchange::{external, typed_address};
use odist_workspace::{ChapterOutline, ProjectPath, ProjectPlace};
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

pub const COMMANDS: &str = ">";
pub const HEADINGS: &str = "@";
pub const CHAPTERS: &str = "";
const PARAGRAPH: &str = ":";
const SHOWN_OF_PARAGRAPH: usize = 60;
const OPEN: &str = "open";
const RECENTLY_USED: &str = "Recently used";
const CURRENT: &str = "current";
const CREATE_PROJECT: &str = "workspace.createProject";

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    Command(&'static Command),
    OwnCommand(String),
    Place(Id),
    Chapter(ProjectPath),
    CharacterStyle(CharacterStyleRef),
    Box(BoxStyleRef),
    BoxColor(Option<ColorChoice>),
    Link { address: Arc<str>, title: String },
    RemoveLink,
    Listed(ProjectPlace),
    ExtensionBlock(BlockType),
    Language(LanguageOf, Option<String>),
    Correction(String),
    RemoveWord(WordList, String),
    UnknownWord(String),
    FindWord(String),
    AddWord(WordList, String),
    Version(Id),
    Project(PathBuf),
    NewProject(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub title: String,
    pub matched: Vec<Range<usize>>,
    pub detail: String,
    pub badge: String,
    pub indent: u8,
    pub state: Option<bool>,
    pub explanation: Option<&'static str>,
    pub choice: Option<Choice>,
}

#[derive(Clone)]
pub struct Heading {
    pub place: Id,
    pub level: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickSearch {
    #[default]
    Letters,
    WordsInAnyOrder,
}

#[derive(Clone)]
pub struct Pick {
    pub search: PickSearch,
    pub title: SharedString,
    pub nothing_found: &'static str,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Default)]
pub struct Links {
    pub current: Option<Arc<str>>,
    places: Vec<Entry>,
}

impl Links {
    pub fn from(current: Option<Arc<str>>) -> Self {
        Self {
            current,
            places: Vec::new(),
        }
    }

    pub fn add(&mut self, outlines: &[ChapterOutline]) {
        for outline in outlines {
            let chapter = outline.chapter.title();
            let address = outline.place(None).to_string();
            self.places.push(Entry {
                detail: "Chapter".to_owned(),
                ..self.entry(chapter, address)
            });
            for heading in &outline.headings {
                let address = outline.place(Some(heading)).to_string();
                self.places.push(Entry {
                    detail: chapter.to_owned(),
                    indent: heading.level,
                    ..self.entry(&heading.title, address)
                });
            }
        }
    }

    pub fn shown_address(&self) -> Option<Arc<str>> {
        external(self.current.as_deref()?)
    }

    fn entry(&self, title: &str, address: String) -> Entry {
        let address: Arc<str> = address.into();
        let is_current = self.current.as_ref() == Some(&address);
        let title = title.to_owned();
        Entry {
            badge: if is_current {
                CURRENT.into()
            } else {
                String::new()
            },
            ..Entry::new(title.clone(), Choice::Link { address, title })
        }
    }

    fn entries(&self, query: &str) -> Vec<Entry> {
        let query = query.trim();
        let typed = typed_address(query).map(|address| {
            let title = format!("Link to {address}");
            let choice = Choice::Link {
                address,
                title: query.to_owned(),
            };
            Entry::new(title, choice)
        });
        let is_unchanged = |current: &Arc<str>| query.is_empty() || **current == *query;
        let removal = self
            .current
            .as_ref()
            .filter(|current| is_unchanged(current));
        let removal = removal.map(|_| Entry::new("Remove link".to_owned(), Choice::RemoveLink));
        let places = filtered(query, self.places.clone());
        typed.into_iter().chain(removal).chain(places).collect()
    }
}

#[derive(Clone, Default)]
pub struct Projects {
    pub recent: Vec<PathBuf>,
    pub current: Option<PathBuf>,
}

impl Projects {
    fn entries(&self, query: &str) -> Vec<Entry> {
        let name = query.trim();
        let entries = PROJECT_MENU.iter().flat_map(|row| match row {
            ProjectEntry::RecentProjects => with_every_word(name, self.recent()),
            ProjectEntry::Entry(entry) if entry.command == CREATE_PROJECT && !name.is_empty() => {
                self.creation(name).into_iter().collect()
            }
            ProjectEntry::Entry(entry) => {
                let command = Command::find(entry.command);
                let entry = command
                    .map(|command| Entry::new(entry.label().to_owned(), Choice::Command(command)));
                entry.into_iter().collect()
            }
        });
        entries.collect()
    }

    fn recent(&self) -> Vec<Entry> {
        let entry = |folder: &PathBuf| {
            let is_current = self.current.as_ref() == Some(folder);
            Entry {
                detail: folder.display().to_string(),
                badge: if is_current {
                    CURRENT.into()
                } else {
                    String::new()
                },
                ..Entry::new(title(folder), Choice::Project(folder.clone()))
            }
        };
        self.recent.iter().map(entry).collect()
    }

    fn creation(&self, name: &str) -> Option<Entry> {
        let mut known = self.recent.iter().map(|folder| title(folder));
        let is_known = known.any(|known| known.to_lowercase() == name.to_lowercase());
        (!is_known).then(|| {
            Entry::new(
                format!("Create project “{name}”"),
                Choice::NewProject(name.to_owned()),
            )
        })
    }
}

#[derive(Clone, Default)]
pub struct Offered {
    pub projects: Option<Projects>,
    pub links: Option<Links>,
    pub pick: Option<Pick>,
    pub commands: Vec<(&'static Command, String)>,
    pub states: HashMap<&'static str, bool>,
    pub recent: Vec<String>,
    pub own: Vec<(OwnCommand, String)>,
    pub chapters: Vec<(ProjectPath, bool)>,
    pub document: Option<Document>,
    pub headings: Vec<Heading>,
}

impl Offered {
    pub fn picking(pick: Pick) -> Self {
        Self {
            pick: Some(pick),
            ..Self::default()
        }
    }

    pub fn linking(links: Links) -> Self {
        Self {
            links: Some(links),
            ..Self::default()
        }
    }

    pub fn projects(projects: Projects) -> Self {
        Self {
            projects: Some(projects),
            ..Self::default()
        }
    }

    pub fn title(&self) -> Option<SharedString> {
        if self.projects.is_some() {
            return Some("Find or create a project".into());
        }
        let linking = self
            .links
            .as_ref()
            .map(|_| "Link to an address, a heading or a chapter");
        linking
            .map(SharedString::from)
            .or_else(|| Some(self.pick.as_ref()?.title.clone()))
    }

    pub fn nothing_found(&self, query: &str) -> &'static str {
        if self.links.is_some() {
            return "No headings or chapters match";
        }
        match &self.pick {
            Some(pick) => pick.nothing_found,
            None => nothing_found(query),
        }
    }

    pub fn first_selected(&self) -> usize {
        let pick = self.pick.as_ref();
        let pick = pick.filter(|pick| pick.search == PickSearch::WordsInAnyOrder);
        let current = pick.and_then(|pick| {
            let mut entries = pick.entries.iter();
            entries.position(|entry| entry.detail == CURRENT)
        });
        current.unwrap_or_default()
    }

    pub fn entries(&self, query: &str) -> Vec<Entry> {
        if let Some(projects) = &self.projects {
            return projects.entries(query);
        }
        if let Some(links) = &self.links {
            return links.entries(query);
        }
        if let Some(pick) = &self.pick {
            return match pick.search {
                PickSearch::Letters => filtered(query, pick.entries.clone()),
                PickSearch::WordsInAnyOrder => with_every_word(query, pick.entries.clone()),
            };
        }
        if let Some(filter) = query.strip_prefix(COMMANDS) {
            let commands = self.commands();
            if filter.trim().is_empty() {
                self.recent_first(commands)
            } else {
                filtered(filter, commands)
            }
        } else if let Some(filter) = query.strip_prefix(HEADINGS) {
            filtered(filter, self.headings())
        } else if let Some(number) = query.strip_prefix(PARAGRAPH) {
            self.paragraph(number.trim()).into_iter().collect()
        } else {
            filtered(query, self.chapters())
        }
    }

    fn commands(&self) -> Vec<Entry> {
        let entry = |category: Category, title: &str, keys: &str, choice| Entry {
            detail: category.title().to_owned(),
            badge: keys.to_owned(),
            ..Entry::new(title.to_owned(), choice)
        };
        let known = self.commands.iter().map(|(command, keys)| {
            let choice = Choice::Command(command);
            Entry {
                state: self.states.get(command.id).copied(),
                explanation: command.explanation(),
                ..entry(command.category, command.title, keys, choice)
            }
        });
        let own = self.own.iter().map(|(own, keys)| {
            let choice = Choice::OwnCommand(own.id.clone());
            entry(own.category, &own.title, keys, choice)
        });
        let mut commands: Vec<Entry> = known.chain(own).collect();
        commands
            .sort_by(|one, other| (&one.detail, &one.title).cmp(&(&other.detail, &other.title)));
        commands
    }

    fn recent_first(&self, mut commands: Vec<Entry>) -> Vec<Entry> {
        let is = |entry: &Entry, id: &str| match &entry.choice {
            Some(Choice::Command(command)) => command.id == id,
            Some(Choice::OwnCommand(own)) => own == id,
            _ => false,
        };
        let mut sorted = Vec::with_capacity(commands.len());
        for id in &self.recent {
            if let Some(place) = commands.iter().position(|entry| is(entry, id)) {
                sorted.push(Entry {
                    detail: RECENTLY_USED.to_owned(),
                    ..commands.remove(place)
                });
            }
        }
        sorted.append(&mut commands);
        sorted
    }

    fn headings(&self) -> Vec<Entry> {
        let Some(document) = &self.document else {
            return Vec::new();
        };
        let entry = |heading: &Heading| {
            let node = document.node(heading.place)?;
            let title = node.text().map_or("", Text::as_str).trim();
            (!title.is_empty()).then(|| Entry {
                detail: node.style.name().to_string(),
                indent: heading.level,
                ..Entry::new(title.to_owned(), Choice::Place(heading.place))
            })
        };
        self.headings.iter().filter_map(entry).collect()
    }

    fn chapters(&self) -> Vec<Entry> {
        let is_open = |(_, is_open): &&(ProjectPath, bool)| *is_open;
        let open = self.chapters.iter().filter(is_open);
        let closed = self.chapters.iter().filter(|chapter| !is_open(chapter));
        let entry = |(path, is_open): &(ProjectPath, bool)| Entry {
            detail: path.folder().unwrap_or_default().to_owned(),
            badge: if *is_open { OPEN.into() } else { String::new() },
            ..Entry::new(path.title().to_owned(), Choice::Chapter(path.clone()))
        };
        open.chain(closed).map(entry).collect()
    }

    fn paragraph(&self, number: &str) -> Option<Entry> {
        let document = self.document.as_ref()?;
        let last = document.block_count();
        let Some(number) = number.parse::<usize>().ok().filter(|number| *number > 0) else {
            return Some(Entry {
                choice: None,
                ..Entry::titled(format!("Type a paragraph number between 1 and {last}"))
            });
        };
        let number = number.min(last);
        let block = document.block_at(number - 1)?;
        let text = block.text().map_or("", Text::as_str);
        Some(Entry {
            detail: text.chars().take(SHOWN_OF_PARAGRAPH).collect(),
            ..Entry::new(format!("Go to paragraph {number}"), Choice::Place(block.id))
        })
    }
}

impl Entry {
    pub fn described(&self) -> String {
        let state = match self.state {
            Some(true) => "On",
            Some(false) => "Off",
            None => "",
        };
        let explanation = self.explanation.unwrap_or_default();
        let parts = [state, &self.detail, &self.badge, explanation].into_iter();
        let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
        parts.join(" ")
    }

    fn titled(title: String) -> Self {
        Self {
            state: None,
            explanation: None,
            title,
            matched: Vec::new(),
            detail: String::new(),
            badge: String::new(),
            indent: 0,
            choice: None,
        }
    }

    pub fn new(title: String, choice: Choice) -> Self {
        Self {
            choice: Some(choice),
            ..Self::titled(title)
        }
    }

    pub fn option(title: String, choice: Choice, is_current: bool) -> Self {
        let detail = if is_current { CURRENT } else { "" };
        Self {
            detail: detail.to_owned(),
            ..Self::new(title, choice)
        }
    }

    fn with_match(mut self, found: &FuzzyMatch) -> Self {
        let mut bytes: Vec<usize> = self.title.char_indices().map(|(at, _)| at).collect();
        bytes.push(self.title.len());
        let runs = found.runs().into_iter();
        self.matched = runs.map(|run| bytes[run.start]..bytes[run.end]).collect();
        self
    }
}

fn nothing_found(query: &str) -> &'static str {
    if query.starts_with(COMMANDS) {
        "No commands match"
    } else if query.starts_with(HEADINGS) {
        "No headings match"
    } else if query.starts_with(PARAGRAPH) {
        "No chapter open"
    } else {
        "No chapters match"
    }
}

fn filtered(filter: &str, entries: Vec<Entry>) -> Vec<Entry> {
    let matches = best_matches(filter, entries, |entry| &entry.title);
    let matches = matches.into_iter();
    matches
        .map(|(entry, found)| entry.with_match(&found))
        .collect()
}

fn with_every_word(query: &str, entries: Vec<Entry>) -> Vec<Entry> {
    let first = query.split_whitespace().next();
    let first = first.unwrap_or_default().to_lowercase();
    let mut found = having_every_word(query, entries);
    found.sort_by_key(|entry| !entry.title.to_lowercase().starts_with(&first));
    found
}

fn having_every_word(query: &str, entries: Vec<Entry>) -> Vec<Entry> {
    let words: Vec<Vec<char>> = query.split_whitespace().map(folded).collect();
    let entries = entries.into_iter();
    entries
        .filter_map(|entry| {
            let title = folded(&entry.title);
            let places = words.iter().map(|word| {
                let mut parts = title.windows(word.len());
                parts
                    .position(|part| part == word)
                    .map(|start| start..start + word.len())
            });
            let mut positions: Vec<usize> = places
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                .flatten()
                .collect();
            positions.sort_unstable();
            positions.dedup();
            Some(entry.with_match(&FuzzyMatch {
                score: 0,
                positions,
            }))
        })
        .collect()
}

fn folded(text: &str) -> Vec<char> {
    let letters = text.chars();
    letters
        .map(|letter| letter.to_lowercase().next().unwrap_or(letter))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_core::{DocumentParts, Node, StyleRef};
    use odist_workspace::ListedHeading;

    fn titles(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.title.as_str()).collect()
    }

    fn offered() -> Offered {
        let texts = [
            "Intro",
            "body",
            "Chäpter one",
            "more body",
            "Chapter two",
            "end",
        ];
        let nodes: Vec<Node> = texts
            .iter()
            .map(|text| Node::paragraph(Text::plain(text)))
            .collect();
        let mut nodes = nodes;
        nodes[2].style = StyleRef::Heading(1);
        nodes[4].style = StyleRef::Heading(2);
        let headings = [(2, 1), (4, 2)].map(|(index, level)| Heading {
            place: nodes[index].id,
            level,
        });
        let document = Document::from_parts(DocumentParts::in_order(Id::generate(), nodes));
        let chapter = |path: &str, is_open| (ProjectPath::new(path).unwrap(), is_open);
        Offered {
            states: HashMap::new(),
            recent: Vec::new(),
            projects: None,
            links: None,
            pick: None,
            commands: ["editor.undo", "workspace.newChapter", "app.quit"]
                .map(|id| (Command::find(id).unwrap(), format!("keys of {id}")))
                .into(),
            own: Vec::new(),
            chapters: vec![chapter("One.odist", false), chapter("Part/Two.odist", true)],
            document: Some(document.unwrap()),
            headings: headings.into(),
        }
    }

    #[test]
    fn commands_are_sorted_by_category_and_show_their_keys() {
        let entries = offered().entries(">");
        assert_eq!(titles(&entries), ["Quit", "New chapter", "Undo"]);
        assert_eq!(entries[2].badge, "keys of editor.undo");
        assert_eq!(entries[2].detail, "Edit");
        assert_eq!(titles(&offered().entries("> newch")), ["New chapter"]);
        assert!(offered().entries(">zzz").is_empty());
    }

    #[test]
    fn commands_used_last_come_first_until_something_is_typed() {
        let offered = Offered {
            recent: ["editor.undo", "gone", "app.quit"]
                .map(str::to_owned)
                .into(),
            ..offered()
        };
        let entries = offered.entries(">");
        assert_eq!(titles(&entries), ["Undo", "Quit", "New chapter"]);
        assert_eq!(entries[0].detail, "Recently used");
        assert_eq!(entries[2].detail, "Chapters");
        assert_eq!(offered.entries(">undo")[0].detail, "Edit");
    }

    #[test]
    fn languages_are_found_by_words_in_any_order() {
        let entry = |title: &str, is_current| {
            Entry::option(
                title.into(),
                Choice::Language(LanguageOf::Project, Some(title.into())),
                is_current,
            )
        };
        let offered = Offered::picking(Pick {
            search: PickSearch::WordsInAnyOrder,
            title: "Language".into(),
            nothing_found: "",
            entries: vec![
                entry("English (United Kingdom)", false),
                entry("Māori", true),
                entry("Ukrainian", false),
            ],
        });
        assert_eq!(offered.first_selected(), 1);
        assert_eq!(offered.entries("").len(), 3);
        let found = offered.entries("KINGDOM engl");
        assert_eq!(titles(&found), ["English (United Kingdom)"]);
        let matched = found[0].matched.iter().cloned();
        let matched: Vec<&str> = matched.map(|range| &found[0].title[range]).collect();
        assert_eq!(matched, ["Engl", "Kingdom"]);
        assert_eq!(titles(&offered.entries("māori")), ["Māori"]);
        assert!(offered.entries("uknian").is_empty());
    }

    #[test]
    fn a_name_that_begins_with_the_word_comes_first() {
        let entry = |title: &str| Entry::new(title.into(), Choice::RemoveLink);
        let names = ["English (Germany)", "German", "German (Austria)"];
        let offered = Offered::picking(Pick {
            search: PickSearch::WordsInAnyOrder,
            title: "Language".into(),
            nothing_found: "",
            entries: names.map(entry).into(),
        });
        let found = offered.entries("german");
        assert_eq!(
            titles(&found),
            ["German", "German (Austria)", "English (Germany)"]
        );
        assert_eq!(titles(&offered.entries("")), names);
    }

    #[test]
    fn projects_are_found_by_name_and_others_can_be_created() {
        let folder = |name: &str| PathBuf::from("Documents").join(name);
        let offered = Offered::projects(Projects {
            recent: vec![folder("Novel"), folder("Old Diary")],
            current: Some(folder("Novel")),
        });
        let shown = |query| titles(&offered.entries(query)).join("|");
        assert_eq!(
            shown(""),
            "Novel|Old Diary|Create project…|Open project file…|Open folder…|New project from files…|Import Obsidian vault…"
        );
        assert_eq!(
            shown(" diary"),
            "Old Diary|Create project “diary”|Open project file…|Open folder…|New project from files…|Import Obsidian vault…"
        );
        assert_eq!(
            shown("nOVEL "),
            "Novel|Open project file…|Open folder…|New project from files…|Import Obsidian vault…"
        );
        assert_eq!(
            shown("Nvl"),
            "Create project “Nvl”|Open project file…|Open folder…|New project from files…|Import Obsidian vault…"
        );
        let entries = offered.entries("");
        assert_eq!(entries[0].badge, "current");
        assert_eq!(entries[1].badge, "");
        assert_eq!(entries[1].detail, folder("Old Diary").display().to_string());
        assert_eq!(
            entries[1].choice,
            Some(Choice::Project(folder("Old Diary")))
        );
        let created = offered.entries(" Two words ").remove(0).choice;
        assert_eq!(created, Some(Choice::NewProject("Two words".into())));
    }

    #[test]
    fn open_chapters_come_first() {
        let entries = offered().entries("");
        assert_eq!(titles(&entries), ["Two", "One"]);
        assert_eq!((&*entries[0].badge, &*entries[0].detail), ("open", "Part"));
        assert_eq!((&*entries[1].badge, &*entries[1].detail), ("", ""));
    }

    #[test]
    fn headings_are_found_and_matched_letters_are_marked_in_bytes() {
        let entries = offered().entries("@");
        assert_eq!(titles(&entries), ["Chäpter one", "Chapter two"]);
        assert_eq!((entries[0].indent, entries[1].indent), (1, 2));
        assert_eq!(entries[1].detail, "Heading 2");
        let entries = offered().entries("@one");
        let found = &entries[0].title[entries[0].matched[0].clone()];
        assert_eq!(found, "one");
    }

    #[test]
    fn links_offer_what_was_typed_and_the_places_of_the_project() {
        let document = offered().document.unwrap();
        let outline = ChapterOutline {
            chapter: ProjectPath::new("Harbour.odist").unwrap(),
            document: document.id(),
            headings: vec![ListedHeading {
                paragraph: Id::generate(),
                level: 2,
                title: "The pier".into(),
            }],
        };
        let mut links = Links::from(Some("https://a.org".into()));
        links.add(&[outline]);
        assert_eq!(links.shown_address().as_deref(), Some("https://a.org"));
        let offered = Offered::linking(links);
        let shown = |query| titles(&offered.entries(query)).join("|");
        assert_eq!(shown(""), "Remove link|Harbour|The pier");
        assert_eq!(shown("https://a.org"), "Link to https://a.org|Remove link");
        assert_eq!(shown("b.org/x"), "Link to https://b.org/x");
        assert_eq!(shown("pier"), "The pier");
        let entries = offered.entries("pier");
        assert_eq!((&*entries[0].detail, entries[0].indent), ("Harbour", 2));
        assert!(offered.entries("nothing at all").is_empty());
    }

    #[test]
    fn a_number_goes_to_a_paragraph_and_stops_at_the_last() {
        let offered = offered();
        let place = |index| {
            Some(Choice::Place(
                offered.document.as_ref()?.block_at(index)?.id,
            ))
        };
        let entry = |query| offered.entries(query).remove(0);
        assert_eq!(entry(":4").title, "Go to paragraph 4");
        assert_eq!(entry(":4").detail, "more body");
        assert_eq!(entry(":4").choice, place(3));
        assert_eq!(entry(":99").choice, place(5));
        for wrong in [":", ":0", ":x"] {
            let hint = "Type a paragraph number between 1 and 6";
            assert_eq!((&*entry(wrong).title, entry(wrong).choice), (hint, None));
        }
        assert!(Offered::default().entries(":1").is_empty());
    }

    #[test]
    fn a_switch_is_described_by_its_state_and_its_explanation() {
        let command = Command::find("view.whitePages.toggle").unwrap();
        let offered = Offered {
            commands: vec![(command, "Ctrl+P".to_owned())],
            states: HashMap::from([(command.id, true)]),
            ..offered()
        };
        let entries = offered.entries(">Dark pages");
        assert_eq!(
            entries[0].described(),
            format!("On View Ctrl+P {}", command.explanation().unwrap())
        );
    }
}

use crate::folder::Folder;
use image::{DynamicImage, ImageFormat};
use odist_core::{BlockPicture, Document, StyleRef, StyleSheet, given_tags};
use odist_interchange::assets_used_by;
use odist_store::{DocumentStore, StoreError};
use odist_workspace::{
    Cancel, ChapterContents, FileExport, Format, ImportedVault, ProjectPath, ProjectPlace,
    VaultProblem, VaultStep, chapters_in, import_vault, write_files,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

struct Place {
    folder: Folder,
}

impl Place {
    fn with(files: &[(&str, &[u8])]) -> Self {
        let place = Self {
            folder: Folder::new(),
        };
        for (name, content) in files {
            let file = place.vault().join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        place
    }

    fn vault(&self) -> PathBuf {
        self.folder.path().join("vault")
    }

    fn projects(&self) -> PathBuf {
        self.folder.path().join("projects")
    }

    fn project(&self) -> PathBuf {
        self.projects().join("World")
    }

    fn export(&self) -> Self {
        let other = Self {
            folder: Folder::new(),
        };
        let exports: Vec<_> = chapters_in(&self.project())
            .unwrap()
            .into_iter()
            .filter(|chapter| chapter.title() != "Import report")
            .map(|chapter| {
                let name = chapter.as_str().strip_suffix(".odist").unwrap();
                FileExport {
                    format: Format::Markdown,
                    file: other.vault().join(format!("{name}.md")),
                    image_folder: Some(format!("{}-images", chapter.title())),
                    with_tags: true,
                    for_obsidian: true,
                    root: other.vault(),
                    may_replace: false,
                    chapter,
                }
            })
            .collect();
        write_files(&exports, &StyleSheet::default(), |chapter| {
            let store = DocumentStore::open(&chapter.inside(&self.project())).unwrap();
            let document = store.document().clone();
            let assets = assets_used_by(&document)
                .into_iter()
                .map(|id| (id.to_owned(), store.asset(id).unwrap().unwrap()))
                .collect();
            store.close().unwrap();
            Ok(ChapterContents::new(document, assets))
        })
        .unwrap();
        other
    }

    fn import(&self) -> Result<ImportedVault, VaultProblem> {
        import_vault(
            &self.vault(),
            &self.project(),
            DocumentStore::create,
            &Cancel::default(),
            &|_| {},
        )
    }

    fn chapter(&self, name: &str) -> Document {
        let file = self.project().join(format!("{name}.odist"));
        let store = DocumentStore::open(&file).unwrap();
        let document = store.document().clone();
        for asset in assets_used_by(&document) {
            assert!(store.asset(asset).unwrap().is_some());
        }
        store.close().unwrap();
        document
    }

    fn chapters(&self) -> Vec<String> {
        let chapters = chapters_in(&self.project()).unwrap();
        let mut names: Vec<_> = chapters.iter().map(ProjectPath::to_string).collect();
        names.sort();
        names
    }
}

fn picture(width: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let picture = DynamicImage::new_rgb8(width, 10);
    picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn everything_in(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![folder.to_owned()];
    while let Some(folder) = open.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.insert(path.clone(), Vec::new());
                open.push(path);
            } else {
                found.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }
    found
}

fn text_of(document: &Document) -> String {
    let texts = document.blocks().filter_map(|block| block.text());
    let texts: Vec<_> = texts.map(|text| text.as_str().to_owned()).collect();
    texts.join("\n")
}

fn places(document: &Document) -> Vec<Option<ProjectPlace>> {
    let texts = document.blocks().filter_map(|block| block.text());
    let runs = texts.flat_map(|text| text.runs());
    runs.filter_map(|run| run.marks.link.as_deref().map(ProjectPlace::of_link))
        .collect()
}

#[test]
fn a_vault_becomes_a_project_and_stays_as_it_is() {
    let (map, sea) = (picture(10), picture(20));
    let place = Place::with(&[
        (
            "Start.md",
            b"---\ntags: [plot, world/city]\nstatus: draft\n---\n\
              See [[Port]], [[Port#The Docks|docks]], [[#End]], [[port#^crane]] and [[Lost]].\n\n\
              ![[map.png|350]]\n\n# End\n",
        ),
        (
            "Places/Port.md",
            b"# The *Docks*\n\nA crane ^crane\n\n![](../files/sea.png)\n\n[[Start]] %%later%%\n",
        ),
        ("Places/Old/Port.md", b"ruins [[./Tower]]\n"),
        ("Places/Old/Tower.md", b"tower\n"),
        ("files/deep/map.png", &map),
        ("files/sea.png", &sea),
        ("files/song.mp3", b"la"),
        ("Board.canvas", b"{}"),
        (".obsidian/app.json", b"{}"),
        (".trash/Gone.md", b"gone"),
    ]);
    let before = everything_in(&place.vault());
    let imported = place.import().unwrap();
    assert_eq!(everything_in(&place.vault()), before);
    assert_eq!(imported.chapters, 4);
    assert_eq!(
        place.chapters(),
        [
            "Import report.odist",
            "Places/Old/Port.odist",
            "Places/Old/Tower.odist",
            "Places/Port.odist",
            "Start.odist"
        ]
    );
    let (start, port) = (place.chapter("Start"), place.chapter("Places/Port"));
    let to = |document: &Document, block: Option<usize>| {
        Some(ProjectPlace {
            document: document.id(),
            paragraph: block.map(|block| document.block_at(block).unwrap().id),
        })
    };
    let end = start
        .blocks()
        .position(|block| block.style == StyleRef::Heading(1));
    assert_eq!(
        places(&start),
        [
            to(&port, None),
            to(&port, Some(0)),
            to(&start, end),
            to(&port, Some(1))
        ]
    );
    assert_eq!(places(&port), [to(&start, None)]);
    let tower = place.chapter("Places/Old/Tower");
    assert_eq!(
        places(&place.chapter("Places/Old/Port")),
        [to(&tower, None)]
    );
    assert_eq!(given_tags(start.details()), ["plot", "world/city"]);
    let widths = |document: &Document| -> Vec<_> {
        let pictures = document
            .blocks()
            .filter_map(|block| BlockPicture::of(block));
        pictures
            .map(|block| (block.picture.pixel_width, block.width_percent))
            .collect()
    };
    assert_eq!(widths(&start), [(10, Some(50))]);
    assert_eq!(widths(&port), [(20, None)]);
    let report = place.chapter("Import report");
    assert_eq!(imported.report, ProjectPath::new("Import report.odist"));
    assert_eq!(
        text_of(&report),
        "Import report\n\
         The import left out or changed these things. The vault itself was not changed.\n\
         Files that were not imported\nBoard.canvas\nfiles/song.mp3\n\
         Places/Port\nComments left out: 1\n\
         Start\nProperties left out: status\nLinks whose goal does not exist: Lost"
    );
    assert_eq!(places(&report), [to(&port, None), to(&start, None)]);
    assert_eq!(everything_in(&place.projects()).len(), 8);
}

#[test]
fn a_vault_without_losses_has_no_report() {
    let place = Place::with(&[("One.md", b"text"), ("Two.MD", b"")]);
    let imported = place.import().unwrap();
    assert_eq!((imported.chapters, imported.report), (2, None));
    assert_eq!(place.chapters(), ["One.odist", "Two.odist"]);
}

#[test]
fn notes_that_cannot_be_read_are_named() {
    let place = Place::with(&[
        ("Bad.md", b"\xff\xfe\x00"),
        ("Good.md", b"[[Bad]] [[#Away]]"),
    ]);
    assert_eq!(place.import().unwrap().chapters, 1);
    assert_eq!(places(&place.chapter("Good")).len(), 1);
    let report = text_of(&place.chapter("Import report"));
    assert!(report.contains("Notes that were not imported\nBad.md: "));
    assert!(
        report.contains("Good\nLinks whose goal does not exist: Bad, Good#Away"),
        "{report}"
    );
}

#[test]
fn line_breaks_follow_the_setting_of_the_vault() {
    let strict = br#"{"strictLineBreaks": true}"#;
    for (settings, blocks) in [
        (&b"{}"[..], "a\u{2028}b"),
        (strict, "a b"),
        (b"broken", "a\u{2028}b"),
    ] {
        let place = Place::with(&[(".obsidian/app.json", settings), ("One.md", b"a\nb")]);
        place.import().unwrap();
        assert_eq!(text_of(&place.chapter("One")), blocks);
    }
}

#[test]
fn a_stopped_or_failed_import_leaves_nothing() {
    let place = Place::with(&[("One.md", b"1"), ("Two.md", b"2"), ("Three.md", b"3")]);
    let steps = RefCell::new(Vec::new());
    for last in 0..6 {
        let cancel = Cancel::default();
        steps.borrow_mut().clear();
        let tell = |step: VaultStep| {
            steps.borrow_mut().push(step);
            if steps.borrow().len() > last {
                cancel.cancel();
            }
        };
        let (vault, project) = (place.vault(), place.project());
        let stopped = import_vault(&vault, &project, DocumentStore::create, &cancel, &tell);
        assert!(matches!(stopped, Err(VaultProblem::Stopped)), "{last}");
        assert!(
            everything_in(&{
                fs::create_dir_all(place.projects()).unwrap();
                place.projects()
            })
            .is_empty(),
            "{last}"
        );
    }
    let calls = Cell::new(0);
    let full = |path: &Path, document: &Document, assets: &[_]| {
        calls.set(calls.get() + 1);
        if calls.get() == 2 {
            return Err(StoreError::Missing);
        }
        DocumentStore::create(path, document, assets)
    };
    let failed = import_vault(
        &place.vault(),
        &place.project(),
        full,
        &Cancel::default(),
        &|_| {},
    );
    assert!(matches!(failed, Err(VaultProblem::NotSaved { .. })));
    assert!(everything_in(&place.projects()).is_empty());
}

#[test]
fn unsuitable_folders_are_refused() {
    let place = Place::with(&[(".obsidian/app.json", b"{}"), ("a.png", b"")]);
    assert!(matches!(place.import(), Err(VaultProblem::NoNotes)));
    let place = Place::with(&[("One.md", b"1")]);
    fs::create_dir_all(place.project()).unwrap();
    assert!(matches!(place.import(), Err(VaultProblem::Exists)));
    let inside = import_vault(
        &place.vault(),
        &place.vault().join("new/World"),
        DocumentStore::create,
        &Cancel::default(),
        &|_| {},
    );
    assert!(matches!(inside, Err(VaultProblem::HoldsTheProject)));
    assert_eq!(everything_in(&place.vault()).len(), 1);
}

fn shown_in(place: &Place, name: &str) -> String {
    let document = place.chapter(name);
    let mut shown = format!("tags {:?}\n", given_tags(document.details()));
    let titles: BTreeMap<_, _> = place
        .chapters()
        .iter()
        .map(|file| file.strip_suffix(".odist").unwrap().to_owned())
        .map(|name| (place.chapter(&name).id(), name))
        .collect();
    for block in document.blocks() {
        if let Some(picture) = BlockPicture::of(block) {
            let picture = picture.picture;
            shown += &format!("picture {} {}\n", picture.asset, picture.description);
        }
        let Some(text) = block.text() else {
            continue;
        };
        let parent = block.parent.and_then(|parent| document.node(parent));
        let parent = parent.map(|parent| (parent.kind.clone(), parent.attributes.clone()));
        shown += &format!("{:?} {:?} {parent:?}\n", block.style, block.list());
        let mut letters = text.as_str().chars();
        for run in text.runs() {
            let part: String = letters.by_ref().take(run.length as usize).collect();
            let goal = run.marks.link.as_deref().map(|link| {
                ProjectPlace::of_link(link).map_or(link.to_owned(), |goal| {
                    let name = &titles[&goal.document];
                    let heading = goal.paragraph.map(|heading| {
                        let chapter = place.chapter(name);
                        chapter
                            .node(heading)
                            .unwrap()
                            .text()
                            .unwrap()
                            .as_str()
                            .to_owned()
                    });
                    format!("{name} {heading:?}")
                })
            });
            shown += &format!(
                "  {part:?} {:?} {:?} {:?} {goal:?}\n",
                run.marks.look, run.marks.style, run.marks.highlight
            );
        }
    }
    shown
}

#[test]
fn a_vault_survives_the_way_out_and_back() {
    let map = picture(10);
    let place = Place::with(&[
        (
            "Start.md",
            "---\ntags: [plot, world/city]\n---\n\
             See [[Port]], [[The Hill|a *steep* hill]], **[[The Hill|bold]]** and [[Port#The Docks: a|b_c]]. #sea/deep\n\n\
             Text ==marked **twice** here== and a \\== b \\== c, 5 $ and 6 $, \\[\\[no\\]\\] 50 \\%\\% x \\%\\%\n\n\
             ![[map.png|a map]]\n\n\
             | [[Port\\|cell]] | [[#End]] |\n|---|---|\n| x | [web](https://example.org) |\n\n\
             > [!warning] Take *care*\n> of [[Port]]\n\n\
             - [[The Hill]]\n- [ ] todo\n\n# End\n\nlast\n"
                .as_bytes(),
        ),
        ("Places/Port.md", b"# The Docks: a\n\n[[Start#End]] [[Port]]\n"),
        ("Old/Port.md", b"ruins of [[Places/Port|the port]]\n"),
        ("Places/The Hill.md", b"high\nand steep\n"),
        ("map.png", &map),
    ]);
    place.import().unwrap();
    let back = place.export();
    let imported = back.import().unwrap();
    assert_eq!(imported.chapters, 4);
    for name in ["Start", "Places/Port", "Old/Port", "Places/The Hill"] {
        let file = back.vault().join(format!("{name}.md"));
        let written = fs::read_to_string(file).unwrap();
        pretty_assert(&shown_in(&place, name), &shown_in(&back, name), &written);
    }
    assert_eq!(imported.report, None);
}

fn pretty_assert(before: &str, after: &str, written: &str) {
    let lines = before.lines().zip(after.lines());
    let other: Vec<_> = lines.filter(|(before, after)| before != after).collect();
    assert!(before == after, "{other:#?}\n{written}");
}

use crate::budget::{Budget, Cancel};
use crate::html::from_html_within;
use crate::json::from_json_within;
use crate::{
    Assets, ImportError, assets_used_by, has_own_look, to_plain_text, without_look_of_styles,
    without_own_look,
};
use scribe_core::edit::{insert_text, paste_fragment, table_from_tabs};
use scribe_core::{Document, Selection, StyleSheet, Transaction, UndoGrouping};

pub const MAX_PASTED_TEXT_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, Default)]
pub struct ClipboardContents {
    pub own: Option<Vec<u8>>,
    pub html: Option<String>,
    pub text: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct PasteTarget<'a> {
    pub document: &'a Document,
    pub selection: Selection,
    pub sheet: &'a StyleSheet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteLook {
    Mine,
    Original,
    Plain,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PasteContent {
    Fragment(Document),
    Text(String),
}

#[derive(Clone, Debug)]
pub struct Paste {
    pub mine: PasteContent,
    pub original: PasteContent,
    pub plain: String,
    pub usual: PasteLook,
    pub offers_looks: bool,
    pub assets: Assets,
    pub pictures_left_out: usize,
    pub refused: Option<ImportError>,
}

impl Paste {
    pub fn transaction(
        &self,
        look: PasteLook,
        document: &Document,
        selection: Selection,
    ) -> Option<Transaction> {
        let content = match look {
            PasteLook::Mine => &self.mine,
            PasteLook::Original => &self.original,
            PasteLook::Plain => return inserted(document, selection, &self.plain),
        };
        match content {
            PasteContent::Fragment(fragment) => Some(paste_fragment(document, selection, fragment)),
            PasteContent::Text(text) => inserted(document, selection, text),
        }
    }

    fn of_text(text: String, target: &PasteTarget) -> Self {
        let table = target.document.table_at(target.selection.caret.node);
        let cells = table.and_then(|_| table_from_tabs(&text));
        let content =
            cells.map_or_else(|| PasteContent::Text(text.clone()), PasteContent::Fragment);
        Self::with_one_look(content, text)
    }

    fn with_one_look(content: PasteContent, plain: String) -> Self {
        Self {
            mine: content.clone(),
            original: content,
            plain,
            usual: PasteLook::Mine,
            offers_looks: false,
            assets: Assets::new(),
            pictures_left_out: 0,
            refused: None,
        }
    }
}

fn inserted(document: &Document, selection: Selection, text: &str) -> Option<Transaction> {
    let is_empty = text.is_empty();
    (!is_empty).then(|| Transaction {
        grouping: UndoGrouping::Separate,
        ..insert_text(document, selection, text)
    })
}

pub fn read_paste(
    contents: &ClipboardContents,
    target: &PasteTarget,
    keeps_look: bool,
    cancel: &Cancel,
) -> Result<Option<Paste>, ImportError> {
    let mut refused = Refused::default();
    let text = refused.unless_read(plain_text(contents))?.flatten();
    let own = contents.own.as_deref().filter(|own| !own.is_empty());
    let own = own.map(|own| read_own(own, text.as_deref(), cancel));
    let mut paste = refused.unless_read(own.transpose())?.flatten();
    if paste.is_none() {
        let html = contents.html.as_deref();
        let html = html.map(|html| read_html(html, text.as_deref(), target, cancel));
        paste = refused.unless_read(html.transpose())?.flatten();
    }
    let paste = paste.or_else(|| Some(Paste::of_text(text?, target)));
    if cancel.is_asked() {
        return Err(ImportError::Cancelled);
    }
    let usual = if keeps_look {
        PasteLook::Original
    } else {
        PasteLook::Mine
    };
    match (paste, refused.0) {
        (Some(paste), refused) => Ok(Some(Paste {
            usual,
            refused,
            ..paste
        })),
        (None, Some(problem)) => Err(problem),
        (None, None) => Ok(None),
    }
}

#[derive(Default)]
struct Refused(Option<ImportError>);

impl Refused {
    fn unless_read<T>(&mut self, read: Result<T, ImportError>) -> Result<Option<T>, ImportError> {
        match read {
            Ok(read) => Ok(Some(read)),
            Err(ImportError::Cancelled) => Err(ImportError::Cancelled),
            Err(ImportError::NoContent) => Ok(None),
            Err(problem) => {
                self.0.get_or_insert(problem);
                Ok(None)
            }
        }
    }
}

fn plain_text(contents: &ClipboardContents) -> Result<Option<String>, ImportError> {
    let Some(text) = contents.text.as_deref().filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if text.len() > MAX_PASTED_TEXT_BYTES {
        return Err(ImportError::TooLarge);
    }
    Ok(Some(text.replace("\r\n", "\n").replace('\r', "\n")))
}

fn read_own(own: &[u8], text: Option<&str>, cancel: &Cancel) -> Result<Paste, ImportError> {
    let read = from_json_within(own, &Budget::without_end().until(cancel))?;
    let mut assets = read.assets;
    let used = assets_used_by(&read.document);
    assets.retain(|asset, _| used.contains(asset.as_str()));
    let plain = text.map_or_else(|| text_of(&read.document), str::to_owned);
    Ok(Paste {
        assets,
        ..Paste::with_one_look(PasteContent::Fragment(read.document), plain)
    })
}

fn read_html(
    html: &str,
    text: Option<&str>,
    target: &PasteTarget,
    cancel: &Cancel,
) -> Result<Paste, ImportError> {
    let budget = Budget::usual().until(cancel);
    let source = from_html_within(html, &budget)?;
    let PasteTarget {
        document,
        selection,
        sheet,
    } = *target;
    let mine = without_own_look(&source.document);
    budget.check()?;
    let original = without_look_of_styles(&source.document, sheet, document, selection);
    budget.check()?;
    let plain = text.map_or_else(|| text_of(&mine), str::to_owned);
    let offers_looks = has_own_look(&original);
    let original = if offers_looks { original } else { mine.clone() };
    Ok(Paste {
        original: PasteContent::Fragment(original),
        offers_looks,
        pictures_left_out: source.pictures_left_out,
        ..Paste::with_one_look(PasteContent::Fragment(mine), plain)
    })
}

fn text_of(fragment: &Document) -> String {
    let mut text = to_plain_text(fragment);
    text.pop();
    text
}

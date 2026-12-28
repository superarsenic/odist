use odist_core::PageSetup;
use odist_core::style::Styles;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use thiserror::Error;

pub const TEMPLATE_ENDING: &str = "odist-template";

const FORMAT: &str = "odist-template";
const VERSION: u64 = 1;
const STYLES: &str = "styles";
const PAGE_SETUP: &str = "pageSetup";
const MOST_BYTES: u64 = 16 << 20;

#[derive(Debug, Error)]
pub enum TemplateError {
    #[error("This file is not a template of Odist.")]
    NotATemplate,
    #[error("A newer version of Odist made this template.")]
    Newer,
    #[error("The file is too large for a template.")]
    TooLarge,
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectTemplate {
    pub styles: Styles,
    pub setup: PageSetup,
}

impl ProjectTemplate {
    pub fn read(file: &Path) -> Result<Self, TemplateError> {
        let mut bytes = Vec::new();
        File::open(file)?
            .take(MOST_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MOST_BYTES {
            return Err(TemplateError::TooLarge);
        }
        let refused = || TemplateError::NotATemplate;
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| refused())?;
        if value["format"] != FORMAT {
            return Err(refused());
        }
        match value["version"].as_u64() {
            Some(VERSION) => {}
            Some(version) if version > VERSION => return Err(TemplateError::Newer),
            _ => return Err(refused()),
        }
        if !value[STYLES].is_object() || !value[PAGE_SETUP].is_object() {
            return Err(refused());
        }
        Ok(Self {
            styles: Styles::from_json(&value[STYLES]),
            setup: PageSetup::from_json(&value[PAGE_SETUP]),
        })
    }

    pub fn write(&self, file: &Path) -> io::Result<()> {
        let content = json!({
            "format": FORMAT,
            "version": VERSION,
            STYLES: self.styles.to_json(),
            PAGE_SETUP: self.setup.to_json(),
        });
        let text = format!("{content:#}\n");
        odist_pdf::replace(file, text.as_bytes(), || false).map(|_| ())
    }
}

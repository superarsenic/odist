use sanat_core::Id;
use std::fmt;

const SCHEME: &str = "sanat:";
const FORMER_SCHEME: &str = "scribe:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProjectPlace {
    pub document: Id,
    pub paragraph: Option<Id>,
}

impl ProjectPlace {
    pub fn of_link(address: &str) -> Option<Self> {
        let place = address.strip_prefix(SCHEME);
        let place = place.or_else(|| address.strip_prefix(FORMER_SCHEME))?;
        let (document, paragraph) = match place.split_once('#') {
            Some((document, paragraph)) => (document, Some(Id::parse(paragraph)?)),
            None => (place, None),
        };
        Some(Self {
            document: Id::parse(document)?,
            paragraph,
        })
    }
}

impl fmt::Display for ProjectPlace {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{SCHEME}{}", self.document)?;
        match self.paragraph {
            Some(paragraph) => write!(formatter, "#{paragraph}"),
            None => Ok(()),
        }
    }
}

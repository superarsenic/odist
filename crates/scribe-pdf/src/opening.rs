const ENTRY_LENGTH: usize = 20;
const OFFSET_LENGTH: usize = 10;
const TAIL_LENGTH: usize = 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Opening {
    pub(crate) shows_outline: bool,
    pub(crate) shows_title: bool,
}

pub(crate) fn open_with(opening: Opening, pdf: &mut Vec<u8>) {
    if opening == Opening::default() {
        return;
    }
    if let Some(update) = update_of_catalog(opening, pdf) {
        pdf.extend(update);
    }
}

fn update_of_catalog(opening: Opening, pdf: &[u8]) -> Option<Vec<u8>> {
    let tail = &pdf[pdf.len().saturating_sub(TAIL_LENGTH)..];
    let trailer = after(tail, b"trailer\n<<")?;
    let end = place_of(trailer, b">>\nstartxref\n")?;
    let (entries, rest) = trailer.split_at(end);
    let table = number(after(rest, b"startxref\n")?)?;
    let catalog = number(after(entries, b"/Root ")?)?;
    let count = number(after(entries, b"/Size ")?)?;
    let content = catalog_content(pdf, table, count, catalog)?;

    let mut added = b"\n".to_vec();
    let start = pdf.len() + added.len();
    added.extend(format!("{catalog} 0 obj\n").bytes());
    added.extend(content);
    if opening.shows_outline {
        added.extend(b"/PageMode/UseOutlines");
    }
    if opening.shows_title {
        added.extend(b"/ViewerPreferences<</DisplayDocTitle true>>");
    }
    added.extend(b">>\nendobj\n");
    let new_table = pdf.len() + added.len();
    added.extend(format!("xref\n{catalog} 1\n{start:010} 00000 n\r\ntrailer\n<<").bytes());
    added.extend(entries);
    added.extend(format!("/Prev {table}>>\nstartxref\n{new_table}\n%%EOF").bytes());
    Some(added)
}

fn catalog_content(pdf: &[u8], table: usize, count: usize, catalog: usize) -> Option<&[u8]> {
    let entries = pdf
        .get(table..)?
        .strip_prefix(format!("xref\n0 {count}\n").as_bytes())?;
    let first = catalog.checked_mul(ENTRY_LENGTH)?;
    let entry = entries.get(first..first.checked_add(OFFSET_LENGTH)?)?;
    let content = pdf
        .get(number(entry)?..table)?
        .strip_prefix(format!("{catalog} 0 obj\n").as_bytes())?
        .trim_ascii_end()
        .strip_suffix(b">>\nendobj")?;
    let is_plain = content.starts_with(b"<</Type/Catalog")
        && place_of(content, b"/PageMode").is_none()
        && place_of(content, b"/ViewerPreferences").is_none();
    is_plain.then_some(content)
}

fn place_of(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes
        .windows(wanted.len())
        .position(|window| window == wanted)
}

fn after<'a>(bytes: &'a [u8], wanted: &[u8]) -> Option<&'a [u8]> {
    bytes.get(place_of(bytes, wanted)? + wanted.len()..)
}

fn number(bytes: &[u8]) -> Option<usize> {
    let digits = bytes.iter().take_while(|byte| byte.is_ascii_digit());
    let digits: Vec<u8> = digits.copied().collect();
    std::str::from_utf8(&digits).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{Opening, open_with};

    const BOTH: Opening = Opening {
        shows_outline: true,
        shows_title: true,
    };

    #[test]
    fn bytes_of_another_shape_stay_as_they_are() {
        let table = "xref\n0 2\n0000000000 65535 f\r\n0000000000 00000 n\r\n";
        let file = |start: &str, table: &str| {
            let place = start.len();
            format!("{start}{table}trailer\n<</Size 2/Root 1 0 R>>\nstartxref\n{place}\n%%EOF")
        };
        let whole = file("1 0 obj\n<</Type/Catalog>>\nendobj\n\n", table);
        let mut changed = whole.clone().into_bytes();
        open_with(BOTH, &mut changed);
        assert!(changed.len() > whole.len());
        for strange in [
            String::new(),
            whole[..whole.len() - 12].to_owned(),
            whole.replace("/Root 1", "/Root 9"),
            whole.replace("/Root 1", "/Root 99999999999999999999"),
            whole.replace("0 2\n", "0 3\n"),
            file("1 0 obj\n<</Type/Pages>>\nendobj\n\n", table),
            file("1 0 obj\n<</Type/Catalog/PageMode/X>>\nendobj\n\n", table),
            file("1 0 obj\n<</Type/Catalog>>\nendobj\n\n2 0 obj\n", table),
        ] {
            let mut bytes = strange.clone().into_bytes();
            open_with(BOTH, &mut bytes);
            assert_eq!(bytes, strange.into_bytes());
        }
    }
}

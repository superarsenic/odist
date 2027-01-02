use crate::documents::{build, documents, paragraph};
use crate::export::{PICTURE, with};
use crate::word_export::{holds, keep_sample, parts_of, sample, written};
use odist_core::style::{ParagraphChanges, TabStops};
use odist_core::{
    Document, Id, ListItem, ListKind, Look, Marks, NodeKind, PageSetup, Picture, StyleRef,
    StyleSheet, attribute,
};
use odist_interchange::{ImportError, OfficeImport, from_word};
use proptest::prelude::*;
use serde_json::{Value, json};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;

pub fn kept(bytes: &[u8]) -> Option<Picture> {
    bytes.starts_with(b"\x89PNG").then(|| Picture {
        asset: PICTURE.to_owned(),
        description: String::new(),
        pixel_width: 40,
        pixel_height: 20,
    })
}

pub fn link_to(document: Id, paragraph: Id) -> String {
    format!("place:{document}#{paragraph}")
}

fn read(file: &[u8], sheet: &StyleSheet) -> Result<OfficeImport, ImportError> {
    from_word(file, sheet, &mut kept, link_to)
}

fn shown_marks(marks: &Marks) -> String {
    let mut shown = Vec::new();
    let mut add = |name: &str, value: Option<String>| {
        shown.extend(value.map(|value| format!("{name}={value}")));
    };
    let is_plain = marks.look == Look::default();
    add("look", (!is_plain).then(|| format!("{:?}", marks.look)));
    add("font", marks.font.as_ref().map(ToString::to_string));
    add("size", marks.size_tenths.map(|size| size.to_string()));
    add("color", marks.color.map(|color| format!("{color:?}")));
    add(
        "highlight",
        marks.highlight.map(|color| format!("{color:?}")),
    );
    add("style", marks.style.map(|style| format!("{style:?}")));
    let link = marks
        .link
        .as_ref()
        .map(|link| match link.strip_prefix("place:") {
            Some(_) => "a place".to_owned(),
            None => link.to_string(),
        });
    add("link", link);
    add("language", marks.language.as_ref().map(ToString::to_string));
    let roles: Vec<_> = marks.annotations.iter().map(|mark| mark.role).collect();
    add("roles", (!roles.is_empty()).then(|| format!("{roles:?}")));
    shown.join(" ")
}

pub fn outline(document: &Document) -> String {
    let mut lines = Vec::new();
    let mut open: Vec<_> = document.roots().iter().rev().map(|id| (*id, 0)).collect();
    while let Some((id, depth)) = open.pop() {
        let node = document.node(id).unwrap();
        open.extend(node.children().iter().rev().map(|id| (*id, depth + 1)));
        let indent = "  ".repeat(depth);
        let roles: Vec<_> = node.annotations.iter().map(|mark| mark.role).collect();
        let attributes = format!("{:?}", node.attributes);
        let (kind, style) = (&node.kind, node.style);
        lines.push(format!("{indent}{kind:?} {style:?} {attributes} {roles:?}"));
        let Some(text) = node.text() else {
            continue;
        };
        let mut letters = text.as_str().chars();
        for run in text.runs() {
            let piece: String = letters.by_ref().take(run.length as usize).collect();
            lines.push(format!("{indent}    {piece:?} {}", shown_marks(&run.marks)));
        }
    }
    lines.join("\n")
}

fn differences(before: &str, after: &str) -> String {
    let lines = |text: &str| text.lines().map(str::to_owned).collect::<Vec<_>>();
    let (before, after) = (lines(before), lines(after));
    let mut shown = String::new();
    let (mut left, mut right) = (0, 0);
    while left < before.len() || right < after.len() {
        if before.get(left) == after.get(right) {
            left += 1;
            right += 1;
            continue;
        }
        let ahead = |lines: &[String], from: usize, wanted: Option<&String>| {
            let wanted = wanted?;
            lines
                .iter()
                .skip(from)
                .take(8)
                .position(|line| line == wanted)
        };
        if let Some(count) = ahead(&after, right, before.get(left)) {
            for line in &after[right..right + count] {
                shown += &format!("+ {line}\n");
            }
            right += count;
        } else {
            if let Some(line) = before.get(left) {
                shown += &format!("- {line}\n");
                left += 1;
            } else if let Some(line) = after.get(right) {
                shown += &format!("+ {line}\n");
                right += 1;
            }
        }
    }
    shown
}

fn check_round_trip(document: Document, sheet: &StyleSheet, setup: PageSetup, expected: &str) {
    let file = written(vec![document.clone()], sheet, setup);
    let import = read(&file, sheet).unwrap();
    check_same(&document, &import.document, expected);
}

pub fn check_same(document: &Document, imported: &Document, expected: &str) {
    let found = differences(&outline(document), &outline(imported));
    let sorted = |text: &str| {
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        lines.sort();
        lines
    };
    assert_eq!(sorted(&found), sorted(expected), "\n{found}");
}

const NAMESPACES: &str = concat!(
    "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" ",
    "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ",
    "xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\" ",
    "xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" ",
    "xmlns:v=\"urn:schemas-microsoft-com:vml\" ",
    "xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\" ",
    "xmlns:w15=\"http://schemas.microsoft.com/office/word/2012/wordml\"",
);
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub fn zipped(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        let options = SimpleFileOptions::default();
        archive.start_file(name.as_str(), options).unwrap();
        archive.write_all(bytes).unwrap();
    }
    archive.finish().unwrap().into_inner()
}

pub fn unzipped(file: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    let mut parts = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        parts.push((name, bytes));
    }
    parts
}

fn relations(targets: &[(&str, &str, &str)]) -> Vec<u8> {
    let entries: String = targets
        .iter()
        .map(|(id, kind, target)| {
            let is_outside = target.contains("://");
            let mode = if is_outside {
                " TargetMode=\"External\""
            } else {
                ""
            };
            format!(
                "<Relationship Id=\"{id}\" Type=\"{RELATIONS}/{kind}\" Target=\"{target}\"{mode}/>"
            )
        })
        .collect();
    let space = "http://schemas.openxmlformats.org/package/2006/relationships";
    format!("<Relationships xmlns=\"{space}\">{entries}</Relationships>").into_bytes()
}

fn file_of(body: &str, others: &[(&str, &str)]) -> Vec<u8> {
    let mut targets = vec![("web", "hyperlink", "https://example.org/")];
    let names: Vec<String> = others
        .iter()
        .map(|(name, _)| format!("{name}.xml"))
        .collect();
    for ((name, _), file) in others.iter().zip(&names) {
        targets.push((name, name, file));
    }
    let main = [("main", "officeDocument", "word/document.xml")];
    let document = format!("<w:document {NAMESPACES}><w:body>{body}</w:body></w:document>");
    let mut parts = vec![
        ("_rels/.rels".to_owned(), relations(&main)),
        ("word/document.xml".to_owned(), document.into_bytes()),
        (
            "word/_rels/document.xml.rels".to_owned(),
            relations(&targets),
        ),
    ];
    for ((name, content), file) in others.iter().zip(&names) {
        let root = match *name {
            "commentsExtended" => "w15:commentsEx",
            _ => &format!("w:{name}"),
        };
        let content = format!("<{root} {NAMESPACES}>{content}</{root}>");
        parts.push((format!("word/{file}"), content.into_bytes()));
    }
    zipped(&parts)
}

fn import(body: &str, others: &[(&str, &str)]) -> Document {
    let import = read(&file_of(body, others), &StyleSheet::default()).unwrap();
    assert_eq!(import.document.validate(), Ok(()));
    import.document
}

fn check(body: &str, others: &[(&str, &str)], expected: &[&str]) {
    let found = outline(&import(body, others));
    let found: Vec<&str> = found.lines().map(str::trim_end).collect();
    assert_eq!(found, expected, "\n{}", found.join("\n"));
}

fn p(text: &str) -> String {
    format!("<w:p>{}</w:p>", r(text))
}

fn r(text: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>")
}

pub fn expected_of_sample() -> String {
    let bare = "\"border-bottom\": String(\"none\"), \"border-left\": String(\"none\"), \
         \"border-right\": String(\"none\"), \"border-top\": String(\"none\")";
    let mut expected = vec![
        "- Contents Body Attributes({\"contentsOfProject\": Bool(true)}) []".to_owned(),
        "+ Contents Body Attributes({\"contentsLevels\": Number(2)}) []".to_owned(),
        "-     \", a \" ".to_owned(),
        "-     \"place in the book\" link=a place".to_owned(),
        "-     \", \" ".to_owned(),
        "+     \", a place in the book, \" ".to_owned(),
        "- Table Body Attributes({\"style\": String(\"plain\")}) []".to_owned(),
        "+ Table Body Attributes({}) []".to_owned(),
    ];
    let cells = [
        ("", Some("Name")),
        ("", Some("Cost")),
        ("", Some("Weight")),
        ("\"rowspan\": Number(2)", None),
        ("", None),
        ("", None),
        (
            "\"colspan\": Number(2), \"shading\": String(\"green\")",
            None,
        ),
    ];
    for (own, bold) in cells {
        let comma = if own.is_empty() { "" } else { ", " };
        expected.push(format!("-     Cell Body Attributes({{{own}}}) []"));
        expected.push(format!(
            "+     Cell Body Attributes({{{bare}{comma}{own}}}) []"
        ));
        if let Some(text) = bold {
            expected.push(format!("-           \"{text}\" "));
            expected.push(format!("+           \"{text}\" look=Look(1)"));
        }
    }
    expected.push("-     Paragraph Body Attributes({}) []".to_owned());
    expected.push("+     Paragraph Footnote Attributes({}) []".to_owned());
    expected.join("\n")
}

#[test]
fn a_book_with_everything_comes_back() {
    let (chapters, sheet) = sample();
    let [first, second] = chapters.try_into().unwrap();
    check_round_trip(first, &sheet, PageSetup::default(), &expected_of_sample());
    check_round_trip(second, &sheet, PageSetup::default(), "");
}

#[test]
fn links_inside_a_book_lead_to_the_same_places() {
    let (chapters, sheet) = sample();
    let file = written(chapters, &sheet, PageSetup::default());
    let document = read(&file, &sheet).unwrap().document;
    let runs = document.blocks().filter_map(|node| node.text());
    let mut runs = runs.flat_map(|text| text.runs());
    let link = runs.find_map(|run| run.marks.link.as_deref()?.strip_prefix("place:"));
    let (own, paragraph) = link.unwrap().split_once('#').unwrap();
    assert_eq!(own, document.id().to_string());
    let target = document.node(Id::parse(paragraph).unwrap()).unwrap();
    assert_eq!(target.text().unwrap().as_str(), "Later heading");
}

const STYLES: &str = concat!(
    "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\"/><w:sz w:val=\"22\"/>",
    "<w:lang w:val=\"de-DE\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>",
    "<w:spacing w:after=\"160\" w:line=\"259\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault>",
    "</w:docDefaults>",
    "<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Standard\">",
    "<w:name w:val=\"Normal\"/></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"berschrift1\"><w:name w:val=\"heading 1\"/>",
    "<w:basedOn w:val=\"Standard\"/><w:rPr><w:b/><w:sz w:val=\"40\"/></w:rPr></w:style>",
    "<w:style w:type=\"paragraph\" w:styleId=\"Own\"><w:name w:val=\"Letter\"/>",
    "<w:basedOn w:val=\"Standard\"/><w:rPr><w:i/></w:rPr></w:style>",
    "<w:style w:type=\"character\" w:styleId=\"Fett\"><w:name w:val=\"Strong\"/>",
    "<w:rPr><w:b/></w:rPr></w:style>",
);

#[test]
fn the_usual_look_of_a_file_becomes_the_look_of_the_project() {
    let body = [
        "<w:p><w:pPr><w:pStyle w:val=\"berschrift1\"/></w:pPr><w:r><w:t>Kapitel</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>Viel gewöhnlicher Text </w:t></w:r>",
        "<w:r><w:rPr><w:b/></w:rPr><w:t>fett</w:t></w:r>",
        "<w:r><w:rPr><w:rStyle w:val=\"Fett\"/></w:rPr><w:t>stark</w:t></w:r>",
        "<w:r><w:rPr><w:sz w:val=\"60\"/><w:lang w:val=\"en-GB\"/></w:rPr><w:t>big</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:pStyle w:val=\"Own\"/><w:jc w:val=\"center\"/></w:pPr>",
        "<w:r><w:t>Brief</w:t></w:r></w:p>",
    ]
    .concat();
    check(
        &body,
        &[("styles", STYLES)],
        &[
            "Paragraph Heading(1) Attributes({}) []",
            "    \"Kapitel\"",
            "Paragraph Body Attributes({}) []",
            "    \"Viel gewöhnlicher Text\"",
            "    \"fett\" look=Look(1)",
            "    \"stark\" style=Strong",
            "    \"big\" size=300 language=en-GB",
            "Paragraph Body Attributes({\"alignment\": String(\"center\")}) []",
            "    \"Brief\" look=Look(2)",
        ],
    );
}

#[test]
fn a_quote_is_known_by_the_name_libreoffice_gives_it() {
    let styles = "<w:style w:type=\"paragraph\" w:styleId=\"Quotations\">\
                  <w:name w:val=\"Quotations\"/></w:style>";
    let body = "<w:p><w:pPr><w:pStyle w:val=\"Quotations\"/></w:pPr>\
                <w:r><w:t>said</w:t></w:r></w:p>";
    let expected = ["Paragraph Quote Attributes({}) []", "    \"said\""];
    check(body, &[("styles", styles)], &expected);
}

#[test]
fn pieces_of_a_paragraph_are_read() {
    let body = [
        "<w:p><w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/><w:noBreakHyphen/><w:softHyphen/>",
        "<w:sym w:font=\"Wingdings\" w:char=\"F04A\"/><w:t xml:space=\"preserve\"> c</w:t></w:r>",
        "<w:r><w:rPr><w:vanish/></w:rPr><w:t>hidden</w:t></w:r>",
        "<m:oMath><m:r><m:t>x+y</m:t></m:r></m:oMath></w:p>",
        "<w:p><w:hyperlink r:id=\"web\" w:anchor=\"top\"><w:r><w:rPr><w:u w:val=\"single\"/></w:rPr>",
        "<w:t>one</w:t></w:r></w:hyperlink>",
        "<w:r><w:fldChar w:fldCharType=\"begin\"/><w:instrText> HYPERLINK \"mailto:a@b.c\" ",
        "</w:instrText><w:fldChar w:fldCharType=\"separate\"/><w:t>two</w:t>",
        "<w:fldChar w:fldCharType=\"end\"/></w:r>",
        "<w:hyperlink w:anchor=\"none\"><w:r><w:t>three</w:t></w:r></w:hyperlink></w:p>",
        "<w:p><w:r><mc:AlternateContent><mc:Choice><w:drawing><w:txbxContent>",
        "<w:p><w:r><w:t>boxed</w:t></w:r></w:p></w:txbxContent></w:drawing></mc:Choice>",
        "<mc:Fallback><w:pict/></mc:Fallback></mc:AlternateContent><w:t>beside</w:t></w:r></w:p>",
    ]
    .concat();
    check(
        &body,
        &[],
        &[
            "Paragraph Body Attributes({}) []",
            "    \"a\\tb\\u{2028}\u{2011}\\u{ad}\"",
            "    \"\\u{f04a}\" font=Wingdings",
            "    \" cx+y\"",
            "Paragraph Body Attributes({}) []",
            "    \"one\" link=https://example.org/#top",
            "    \"two\" link=mailto:a@b.c",
            "    \"three\"",
            "Paragraph Body Attributes({}) []",
            "    \"beside\"",
            "Paragraph Body Attributes({}) []",
            "    \"boxed\"",
        ],
    );
}

#[test]
fn page_breaks_split_paragraphs() {
    let body = [
        "<w:p><w:r><w:t>one</w:t><w:br w:type=\"page\"/><w:t>two</w:t></w:r></w:p>",
        "<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>",
        "<w:p><w:r><w:t>three</w:t></w:r></w:p>",
        "<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>four</w:t></w:r></w:p>",
    ]
    .concat();
    let page = "Paragraph Body Attributes({\"break\": String(\"page\")}) []";
    check(
        &body,
        &[],
        &[
            "Paragraph Body Attributes({}) []",
            "    \"one\"",
            page,
            "    \"two\"",
            page,
            "    \"three\"",
            page,
            "    \"four\"",
        ],
    );
}

const NUMBERING: &str = concat!(
    "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"3\"/>",
    "<w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl>",
    "<w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/>",
    "<w:lvlText w:val=\"•\"/></w:lvl></w:abstractNum>",
    "<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>",
    "<w:num w:numId=\"2\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\">",
    "<w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>",
);

#[test]
fn lists_keep_their_numbers() {
    let item = |list: u8, level: u8, text: &str| {
        format!(
            "<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>\
             </w:pPr>{}</w:p>",
            r(text)
        )
    };
    let body = [
        item(1, 0, "three"),
        item(1, 1, "dot"),
        item(1, 0, "four"),
        p("between"),
        item(1, 0, "five"),
        item(2, 0, "one"),
    ]
    .concat();
    let document = import(&body, &[("numbering", NUMBERING)]);
    let items = document.blocks().map(|node| {
        let list = node.attributes.get("list");
        let value = |name| list.and_then(|list| Some(list.get(name)?.to_string()));
        [value("kind"), value("level"), value("start")].map(Option::unwrap_or_default)
    });
    let items: Vec<String> = items.map(|item| item.join(" ")).collect();
    assert_eq!(
        items,
        [
            "\"number\"  3",
            "\"bullet\" 1 ",
            "\"number\"  ",
            "  ",
            "\"number\"  5",
            "\"number\"  1",
        ]
    );
}

#[test]
fn a_numbered_heading_keeps_its_number_as_text() {
    let body = [
        "<w:p><w:pPr><w:pStyle w:val=\"berschrift1\"/><w:numPr><w:numId w:val=\"1\"/></w:numPr>",
        "</w:pPr><w:r><w:t>Dawn</w:t></w:r></w:p>",
    ]
    .concat();
    let document = import(&body, &[("numbering", NUMBERING), ("styles", STYLES)]);
    let heading = document.blocks().next().unwrap();
    assert_eq!(heading.text().unwrap().as_str(), "3. Dawn");
}

#[test]
fn tables_keep_merged_cells_and_the_borders_of_their_style() {
    let cell = |properties: &str, text: &str| {
        format!("<w:tc><w:tcPr>{properties}</w:tcPr>{}</w:tc>", p(text))
    };
    let styles = concat!(
        "<w:style w:type=\"table\" w:styleId=\"Grid\"><w:name w:val=\"Table Grid\"/><w:tblPr>",
        "<w:tblBorders><w:top w:val=\"single\" w:sz=\"4\"/><w:left w:val=\"single\" w:sz=\"4\"/>",
        "<w:bottom w:val=\"single\" w:sz=\"4\"/><w:right w:val=\"single\" w:sz=\"4\"/>",
        "<w:insideH w:val=\"single\" w:sz=\"4\"/><w:insideV w:val=\"single\" w:sz=\"4\"/>",
        "</w:tblBorders></w:tblPr><w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/></w:rPr><w:tcPr>",
        "<w:shd w:val=\"clear\" w:fill=\"102030\"/></w:tcPr></w:tblStylePr></w:style>",
    );
    let body = [
        "<w:tbl><w:tblPr><w:tblStyle w:val=\"Grid\"/><w:tblW w:w=\"5000\" w:type=\"pct\"/></w:tblPr>",
        "<w:tblGrid><w:gridCol w:w=\"1000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid>",
        "<w:tr><w:trPr><w:tblHeader/><w:cantSplit/></w:trPr>",
        &cell("<w:gridSpan w:val=\"2\"/>", "wide"),
        "</w:tr><w:tr>",
        &cell("<w:vMerge w:val=\"restart\"/>", "tall"),
        &cell("", "x"),
        "</w:tr><w:tr>",
        &cell("<w:vMerge/><w:tcBorders><w:bottom w:val=\"nil\"/></w:tcBorders>", ""),
        &cell("", "y"),
        "</w:tr></w:tbl>",
    ]
    .concat();
    check(
        &body,
        &[("styles", styles)],
        &[
            "Table Body Attributes({\"widths\": String(\"2500,7500\")}) []",
            "  Row Body Attributes({\"header\": String(\"true\")}) []",
            "    Cell Body Attributes({\"colspan\": Number(2), \"shading\": String(\"#102030\")}) []",
            "      Paragraph Body Attributes({}) []",
            "          \"wide\" look=Look(1)",
            "  Row Body Attributes({\"breaks\": String(\"true\")}) []",
            "    Cell Body Attributes({\"border-bottom\": String(\"none\"), \"rowspan\": Number(2)}) []",
            "      Paragraph Body Attributes({}) []",
            "          \"tall\"",
            "    Cell Body Attributes({}) []",
            "      Paragraph Body Attributes({}) []",
            "          \"x\"",
            "  Row Body Attributes({\"breaks\": String(\"true\")}) []",
            "    Cell Body Attributes({}) []",
            "      Paragraph Body Attributes({}) []",
            "          \"y\"",
        ],
    );
}

#[test]
fn a_box_is_known_by_its_label_when_its_table_style_is_lost() {
    let styles =
        "<w:style w:type=\"paragraph\" w:styleId=\"L\"><w:name w:val=\"Box Label\"/></w:style>";
    let boxed = |label: &str| {
        format!(
            "<w:tbl><w:tr><w:tc><w:p><w:pPr><w:pStyle w:val=\"L\"/></w:pPr>{}</w:p>{}</w:tc></w:tr></w:tbl>",
            r(label),
            p("text")
        )
    };
    let spacer = "<w:p><w:pPr><w:rPr><w:sz w:val=\"2\"/></w:rPr></w:pPr><w:r/></w:p>";
    let body = [&boxed("Warning"), spacer, &boxed("Mine")].concat();
    check(
        &body,
        &[("styles", styles)],
        &[
            "Callout Body Attributes({\"kind\": String(\"warning\")}) []",
            "  Paragraph Body Attributes({}) []",
            "      \"text\"",
            "Callout Body Attributes({\"kind\": String(\"note\"), \"title\": String(\"Mine\")}) []",
            "  Paragraph Body Attributes({}) []",
            "      \"text\"",
        ],
    );
}

#[test]
fn changes_and_threads_of_comments_are_read() {
    let by = "w:id=\"9\" w:author=\"Ann\" w:date=\"2025-12-23T00:00:00Z\"";
    let body = format!(
        "<w:p><w:pPr><w:rPr><w:ins {by}/></w:rPr></w:pPr>{}</w:p>\
         <w:p><w:commentRangeStart w:id=\"0\"/>{}<w:commentRangeEnd w:id=\"0\"/>\
         <w:r><w:commentReference w:id=\"0\"/></w:r><w:r><w:commentReference w:id=\"1\"/></w:r>\
         <w:ins {by}>{}</w:ins><w:del {by}><w:r><w:delText>cut</w:delText></w:r></w:del>\
         <w:r><w:rPr><w:b/><w:rPrChange {by}><w:rPr/></w:rPrChange></w:rPr><w:t>look</w:t></w:r>\
         </w:p>",
        r("first"),
        r("said"),
        r("new")
    );
    let comment = |id: u8, text: &str| {
        format!(
            "<w:comment w:id=\"{id}\" w:author=\"Bo\"><w:p w14:paraId=\"0000000{id}\">{}</w:p>\
             </w:comment>",
            r(text)
        )
    };
    let comments = [comment(0, "why?"), comment(1, "because")].concat();
    let threads = "<w15:commentEx w15:paraId=\"00000000\" w15:done=\"1\"/>\
         <w15:commentEx w15:paraId=\"00000001\" w15:paraIdParent=\"00000000\" w15:done=\"1\"/>";
    let others = [
        ("comments", comments.as_str()),
        ("commentsExtended", threads),
    ];
    check(
        &body,
        &others,
        &[
            "Paragraph Body Attributes({}) []",
            "    \"first\"",
            "Paragraph Body Attributes({}) [Insertion]",
            "    \"said\" roles=[Range]",
            "    \"new\" roles=[Insertion]",
            "    \"cut\" roles=[Deletion]",
            "    \"look\" look=Look(1) roles=[Formatting]",
        ],
    );
    let document = import(&body, &others);
    let comments: Vec<_> = document
        .annotations()
        .filter(|record| &*record.kind == "comment")
        .collect();
    let root = comments
        .iter()
        .find(|record| &*record.text == "why?")
        .unwrap();
    let reply = comments.iter().find(|record| &*record.text == "because");
    assert_eq!(comments.len(), 2);
    assert_eq!(root.data["resolved"], true);
    assert_eq!(reply.unwrap().parent, Some(root.id));
}

#[test]
fn a_table_of_contents_and_notes_are_read() {
    let body = [
        "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/><w:instrText>TOC \\o \"1-2\" \\n",
        "</w:instrText><w:fldChar w:fldCharType=\"separate\"/><w:t>One</w:t></w:r></w:p>",
        "<w:p><w:r><w:t>Two</w:t><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
        "<w:p><w:r><w:t>text</w:t><w:footnoteReference w:id=\"2\"/>",
        "<w:endnoteReference w:id=\"7\"/></w:r></w:p>",
    ]
    .concat();
    let note = |kind: &str, id: u8, text: &str| {
        format!(
            "<w:{kind} w:id=\"{id}\"><w:p><w:r><w:{kind}Ref/></w:r>{}</w:p></w:{kind}>",
            r(text)
        )
    };
    let (foot, end) = (note("footnote", 2, " foot"), note("endnote", 7, " end"));
    check(
        &body,
        &[("footnotes", &foot), ("endnotes", &end)],
        &[
            "Contents Body Attributes({\"contentsLevels\": Number(2), \"contentsPageNumbers\": Bool(false)}) []",
            "Paragraph Body Attributes({}) []",
            "    \"text\"",
            "    \"\u{FFFC}\"",
            "    \"\u{FFFC}\"",
            "Notes Body Attributes({}) []",
            "  Footnote Body Attributes({}) []",
            "    Paragraph Footnote Attributes({}) []",
            "        \"foot\"",
            "  Footnote Body Attributes({}) []",
            "    Paragraph Footnote Attributes({}) []",
            "        \"end\"",
        ],
    );
}

#[test]
fn other_files_are_refused() {
    let sheet = StyleSheet::default();
    let of = |bytes: &[u8]| read(bytes, &sheet).err();
    for bytes in [
        &b""[..],
        b"Hello",
        b"PK\x03\x04",
        b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1",
    ] {
        assert!(matches!(of(bytes), Some(ImportError::NotAnOfficeFile)));
    }
    let empty = zipped(&[("a.txt".to_owned(), b"a".to_vec())]);
    assert!(matches!(of(&empty), Some(ImportError::NotAnOfficeFile)));
    assert!(matches!(
        of(&file_of("", &[])),
        Some(ImportError::NoContent)
    ));
    let entities = "<!DOCTYPE a [<!ENTITY b \"c\">]><a>&b;</a>";
    let mut parts = unzipped(&file_of(&p("a"), &[]));
    parts[1].1 = entities.as_bytes().to_vec();
    assert!(of(&zipped(&parts)).is_some());
}

pub fn letters(document: &Document) -> String {
    let is_in_notes = |id: Option<Id>| {
        let mut parents = std::iter::successors(id, |id| document.node(*id)?.parent);
        parents.any(|id| document.node(id).unwrap().kind == NodeKind::Notes)
    };
    let shown = document.blocks().filter(|node| !is_in_notes(node.parent));
    let texts = shown.filter_map(|node| node.text());
    let all: String = texts.map(|text| text.as_str().to_owned()).collect();
    all.chars()
        .filter(|letter| "abé中😀".contains(*letter))
        .collect()
}

type Damage = (prop::sample::Index, prop::sample::Index, u8);

pub fn damage(bytes: &mut Vec<u8>, changes: Vec<Damage>) {
    let text = String::from_utf8_lossy(bytes).into_owned();
    let mut pieces: Vec<String> = text.split_inclusive('>').map(str::to_owned).collect();
    let values = ["-1", "", "4294967296", "NaN", "restart", "1"];
    for (at, other, kind) in changes {
        if pieces.is_empty() {
            break;
        }
        let (at, other) = (at.index(pieces.len()), other.index(pieces.len()));
        let is_closed = |at: usize| pieces[at].contains("/>") && !pieces[at].contains("?>");
        match kind {
            0 if is_closed(at) => {
                pieces.remove(at);
            }
            1 if is_closed(at) => pieces.insert(other.max(2), pieces[at].clone()),
            2 if is_closed(at) && is_closed(other) => pieces.swap(at, other),
            _ => {
                let quotes: Vec<usize> = pieces[at].match_indices('"').map(|(at, _)| at).collect();
                if let [.., start, end] = quotes[..] {
                    pieces[at].replace_range(start + 1..end, values[other % values.len()]);
                }
            }
        }
    }
    *bytes = pieces.concat().into_bytes();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn every_written_document_can_be_read(document in documents()) {
        let sheet = StyleSheet::default();
        let file = written(vec![document.clone()], &sheet, PageSetup::default());
        match read(&file, &sheet) {
            Ok(import) => {
                prop_assert_eq!(import.document.validate(), Ok(()));
                prop_assert_eq!(letters(&import.document), letters(&document));
            }
            Err(ImportError::NoContent) => prop_assert_eq!(letters(&document), ""),
            Err(error) => prop_assert!(false, "{}", error),
        }
    }

    #[test]
    fn damaged_parts_do_no_harm(
        part in any::<prop::sample::Index>(),
        changes in prop::collection::vec(
            (any::<prop::sample::Index>(), any::<prop::sample::Index>(), 0..4_u8),
            1..12,
        ),
    ) {
        let (chapters, sheet) = sample();
        let mut parts = unzipped(&written(chapters, &sheet, PageSetup::default()));
        let part = part.index(parts.len() * 2);
        let index = if part < parts.len() {
            part
        } else {
            parts.iter().position(|(name, _)| name == "word/document.xml").unwrap()
        };
        damage(&mut parts[index].1, changes);
        if let Ok(import) = read(&zipped(&parts), &sheet) {
            prop_assert_eq!(import.document.validate(), Ok(()));
        }
    }

    #[test]
    fn damaged_files_do_no_harm(
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..6),
        kept in any::<prop::sample::Index>(),
        is_cut in any::<bool>(),
    ) {
        let mut file = file_of(&p("text"), &[("styles", STYLES), ("numbering", NUMBERING)]);
        for (at, byte) in changes {
            let at = at.index(file.len());
            file[at] = byte;
        }
        if is_cut {
            file.truncate(kept.index(file.len()));
        }
        if let Ok(import) = read(&file, &StyleSheet::default()) {
            prop_assert_eq!(import.document.validate(), Ok(()));
        }
    }
}

pub fn with_tab_stops() -> (Document, StyleSheet) {
    let stops = |stops: Value| (attribute::TAB_STOPS, stops);
    let tabbed = |text, attributes: Vec<(&str, Value)>| {
        let node = paragraph(text);
        attributes
            .into_iter()
            .fold(node, |node, (name, value)| with(node, name, value))
    };
    let item = ListItem::new(ListKind::Bullet, 1).to_attribute();
    let several = json!([
        {"at": 30.5}, {"at": 100, "kind": "center"},
        {"at": 200, "kind": "decimal"}, {"at": 400, "kind": "end"},
    ]);
    let document = build(vec![
        tabbed("a\tb", vec![stops(several)]),
        tabbed(
            "moved\tc",
            vec![
                stops(json!([{"at": 30}, {"at": 90}])),
                (attribute::INDENT_START, json!(60.0)),
            ],
        ),
        tabbed(
            "item\td",
            vec![stops(json!([{"at": 300}])), (attribute::LIST, item)],
        ),
        paragraph("as in the style\te"),
        tabbed("one more\tf", vec![stops(json!([{"at": 72}, {"at": 300}]))]),
        tabbed("another\tg", vec![stops(json!([{"at": 300}]))]),
    ]);
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| {
        let changes = ParagraphChanges {
            tab_stops: TabStops::from_value(&json!([{"at": 72}])),
            ..ParagraphChanges::default()
        };
        styles.paragraphs.set_changes(StyleRef::Body, changes);
    });
    (document, sheet)
}

#[test]
fn tab_stops_go_to_word_and_come_back() {
    let (document, sheet) = with_tab_stops();
    let file = written(vec![document.clone()], &sheet, PageSetup::default());
    keep_sample("tabs.docx", &file);
    let text = parts_of(file).remove("word/document.xml").unwrap();
    holds(
        &text,
        &[
            "<w:tab w:val=\"clear\" w:pos=\"1440\"/><w:tab w:val=\"left\" w:pos=\"610\"/>\
             <w:tab w:val=\"center\" w:pos=\"2000\"/><w:tab w:val=\"decimal\" w:pos=\"4000\"/>\
             <w:tab w:val=\"right\" w:pos=\"8000\"/></w:tabs>",
            "<w:tabs><w:tab w:val=\"left\" w:pos=\"6000\"/></w:tabs>",
        ],
    );
    check_round_trip(document, &sheet, PageSetup::default(), "");
}

#[test]
fn tab_stops_of_a_paragraph_add_to_those_of_its_style() {
    let styles = "<w:style w:type=\"paragraph\" w:styleId=\"Header\"><w:name w:val=\"header\"/>\
        <w:pPr><w:tabs><w:tab w:val=\"center\" w:pos=\"4680\"/>\
        <w:tab w:val=\"right\" w:pos=\"9360\"/></w:tabs></w:pPr></w:style>";
    let body = "<w:p><w:pPr><w:pStyle w:val=\"Header\"/><w:tabs>\
        <w:tab w:val=\"clear\" w:pos=\"4680\"/><w:tab w:val=\"bar\" w:pos=\"50\"/>\
        <w:tab w:val=\"left\" w:pos=\"720\"/></w:tabs></w:pPr>\
        <w:r><w:t>a</w:t><w:tab/><w:t>b</w:t></w:r></w:p>";
    let document = import(body, &[("styles", styles)]);
    let own = document.paragraphs().next().unwrap();
    let stops = own.attributes.get(attribute::TAB_STOPS);
    let expected = json!([{"at": 36}, {"at": 468, "kind": "end"}]);
    assert_eq!(stops, Some(&expected));
}

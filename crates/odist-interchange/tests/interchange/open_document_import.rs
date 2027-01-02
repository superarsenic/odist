use crate::documents::documents;
use crate::open_document_export::written;
use crate::word_export::{keep_sample, sample};
use crate::word_import::{
    check_same, damage, expected_of_sample, kept, letters, link_to, outline, unzipped,
    with_tab_stops, zipped,
};
use odist_core::{Document, PageSetup, StyleSheet, attribute};
use odist_interchange::{ImportError, OfficeImport, from_open_document};
use proptest::prelude::*;
use serde_json::json;

const NAMESPACES: &str = concat!(
    "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" ",
    "xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" ",
    "xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" ",
    "xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" ",
    "xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" ",
    "xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" ",
    "xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" ",
    "xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" ",
    "xmlns:xlink=\"http://www.w3.org/1999/xlink\" ",
    "xmlns:dc=\"http://purl.org/dc/elements/1.1/\" ",
    "xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\"",
);

fn read(file: &[u8], sheet: &StyleSheet) -> Result<OfficeImport, ImportError> {
    from_open_document(file, sheet, &mut kept, link_to)
}

fn file_of(automatic: &str, body: &str, styles: &str) -> Vec<u8> {
    let part = |root: &str, inside: String| {
        format!("<office:{root} {NAMESPACES}>{inside}</office:{root}>").into_bytes()
    };
    let content = format!(
        "<office:automatic-styles>{automatic}</office:automatic-styles>\
         <office:body><office:text>{body}</office:text></office:body>"
    );
    zipped(&[
        ("content.xml".to_owned(), part("document-content", content)),
        (
            "styles.xml".to_owned(),
            part(
                "document-styles",
                format!("<office:styles>{styles}</office:styles>"),
            ),
        ),
        ("Pictures/a.png".to_owned(), b"\x89PNG".to_vec()),
    ])
}

fn check(automatic: &str, body: &str, styles: &str, expected: &[&str]) {
    let file = file_of(automatic, body, styles);
    let import = read(&file, &StyleSheet::default()).unwrap();
    let found = outline(&import.document);
    let lines: Vec<&str> = found.lines().map(str::trim_end).collect();
    assert_eq!(lines, expected, "\n{found}");
}

fn check_round_trip(document: &Document, sheet: &StyleSheet, expected: &str) {
    let file = written(vec![document.clone()], sheet, PageSetup::default());
    check_same(document, &read(&file, sheet).unwrap().document, expected);
}

#[test]
fn a_book_with_everything_comes_back() {
    let (chapters, sheet) = sample();
    let [first, second] = chapters.try_into().unwrap();
    check_round_trip(&second, &sheet, "");
    check_round_trip(&first, &sheet, &expected_of_sample());
}

#[test]
fn spaces_are_read_as_the_format_describes_them() {
    let body = "<text:p>  one\n   two<text:s/><text:s text:c=\"2\"/>three<text:tab/>\
                <text:span> four </text:span> five<text:line-break/>six\
                <text:soft-page-break/></text:p>";
    let expected = [
        "Paragraph Body Attributes({}) []",
        "    \"one two   three\\t four five\\u{2028}six\"",
    ];
    check("", body, "", &expected);
}

#[test]
fn styles_are_known_by_name_and_other_looks_become_formatting() {
    let styles = "<style:default-style style:family=\"paragraph\"><style:text-properties \
         fo:font-size=\"12pt\" style:font-name=\"Serif\"/></style:default-style>\
         <style:style style:name=\"Standard\" style:family=\"paragraph\"/>\
         <style:style style:name=\"Text_20_body\" style:display-name=\"Text body\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\"/>\
         <style:style style:name=\"Heading_20_2\" style:display-name=\"Heading 2\" \
         style:family=\"paragraph\" style:default-outline-level=\"2\"><style:text-properties \
         fo:font-size=\"130%\" fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"Letter\" style:family=\"paragraph\" \
         style:parent-style-name=\"Standard\"><style:text-properties fo:font-style=\"italic\"/>\
         </style:style>\
         <style:style style:name=\"Strong_20_Emphasis\" \
         style:display-name=\"Strong Emphasis\" style:family=\"text\"/>\
         <style:style style:name=\"Loud\" style:family=\"text\"><style:text-properties \
         fo:font-weight=\"bold\"/></style:style>";
    let automatic = "<style:style style:name=\"P1\" style:family=\"paragraph\" \
         style:parent-style-name=\"Text_20_body\"><style:paragraph-properties \
         fo:text-align=\"center\" fo:margin-left=\"1in\"/><style:text-properties \
         fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"T1\" style:family=\"text\"><style:text-properties \
         fo:color=\"#c00000\" fo:font-size=\"20pt\" style:text-position=\"super 58%\" \
         fo:language=\"de\" fo:country=\"DE\"/></style:style>";
    let body = "<text:p text:style-name=\"Text_20_body\">Much usual text \
         <text:span text:style-name=\"Strong_20_Emphasis\">strong</text:span> \
         <text:span text:style-name=\"T1\">big</text:span></text:p>\
         <text:h text:style-name=\"Heading_20_2\" text:outline-level=\"2\">Head</text:h>\
         <text:h text:outline-level=\"3\">Bare</text:h>\
         <text:p text:style-name=\"P1\">Bold <text:span text:style-name=\"Loud\">loud</text:span>\
         </text:p><text:p text:style-name=\"Letter\">Dear</text:p>";
    let expected = [
        "Paragraph Body Attributes({}) []",
        "    \"Much usual text \"",
        "    \"strong\" style=Strong",
        "    \" \"",
        "    \"big\" look=Look(64) size=200 color=Exact(Rgb { red: 192, green: 0, blue: 0 }) language=de-DE",
        "Paragraph Heading(2) Attributes({}) []",
        "    \"Head\"",
        "Paragraph Heading(3) Attributes({}) []",
        "    \"Bare\"",
        "Paragraph Body Attributes({\"alignment\": String(\"center\"), \"indentStart\": Number(72.0)}) []",
        "    \"Bold loud\" look=Look(1)",
        "Paragraph Body Attributes({}) []",
        "    \"Dear\" look=Look(2)",
    ];
    check(automatic, body, styles, &expected);
}

#[test]
fn lists_keep_their_numbers_and_levels() {
    let level = |index: u8, kind: &str| {
        format!(
            "<text:list-level-style-{kind} text:level=\"{index}\" style:num-format=\"1\" \
             style:num-suffix=\".\" text:bullet-char=\"•\"><style:list-level-properties \
             text:list-level-position-and-space-mode=\"label-alignment\">\
             <style:list-level-label-alignment fo:margin-left=\"{index}cm\" \
             fo:text-indent=\"-1cm\"/></style:list-level-properties>\
             </text:list-level-style-{kind}>"
        )
    };
    let automatic = format!(
        "<text:list-style style:name=\"L1\">{}{}</text:list-style>",
        level(1, "number"),
        level(2, "bullet")
    );
    let p = |text: &str| format!("<text:p>{text}</text:p>");
    let body = format!(
        "<text:list xml:id=\"a\" text:style-name=\"L1\"><text:list-item text:start-value=\"3\">{}\
         <text:list><text:list-item>{}</text:list-item></text:list></text:list-item>\
         <text:list-item>{}{}</text:list-item></text:list>{}\
         <text:list text:continue-list=\"a\" text:style-name=\"L1\"><text:list-item>{}\
         </text:list-item></text:list><text:list text:style-name=\"L1\"><text:list-item>{}\
         </text:list-item></text:list>",
        p("three"),
        p("dot"),
        p("four"),
        p("more of four"),
        p("between"),
        p("five"),
        p("one"),
    );
    let import = read(&file_of(&automatic, &body, ""), &StyleSheet::default()).unwrap();
    let items = import.document.blocks().map(|node| {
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
            "\"continuation\"  ",
            "  ",
            "\"number\"  5",
            "\"number\"  1",
        ]
    );
}

#[test]
fn numbered_headings_keep_their_numbers_as_text() {
    let styles = "<text:outline-style style:name=\"Outline\"><text:outline-level-style \
         text:level=\"1\" style:num-format=\"1\" style:num-suffix=\".\"/>\
         <text:outline-level-style text:level=\"2\" style:num-format=\"1\" \
         text:display-levels=\"2\"/></text:outline-style>";
    let body = "<text:h text:outline-level=\"1\">One</text:h>\
         <text:h text:outline-level=\"2\">Deep</text:h>\
         <text:p>See <text:a xlink:href=\"#1.1 Deep|outline\">there</text:a></text:p>";
    let expected = [
        "Paragraph Heading(1) Attributes({}) []",
        "    \"1. One\"",
        "Paragraph Heading(2) Attributes({}) []",
        "    \"1.1 Deep\"",
        "Paragraph Body Attributes({}) []",
        "    \"See \"",
        "    \"there\" link=a place",
    ];
    check("", body, styles, &expected);
}

#[test]
fn changes_and_comments_of_libreoffice_are_read() {
    let info = "<office:change-info><dc:creator>Ann</dc:creator>\
         <dc:date>2025-12-23T00:00:00.123456789</dc:date></office:change-info>";
    let body = format!(
        "<text:tracked-changes text:track-changes=\"false\">\
         <text:changed-region xml:id=\"c1\" text:id=\"c1\"><text:insertion>{info}</text:insertion>\
         </text:changed-region><text:changed-region xml:id=\"c2\" text:id=\"c2\"><text:deletion>\
         {info}<text:p>end</text:p><text:p>whole</text:p><text:p>start</text:p></text:deletion>\
         </text:changed-region></text:tracked-changes>\
         <text:p>a <text:change-start text:change-id=\"c1\"/>new</text:p>\
         <text:p>split<text:change-end text:change-id=\"c1\"/> rest</text:p>\
         <text:p>left <text:change text:change-id=\"c2\"/> right</text:p>\
         <text:p>x<office:annotation office:name=\"1\"><dc:creator>Ann</dc:creator>\
         <dc:date>2025-12-23T00:00:00</dc:date><text:p>why?</text:p></office:annotation>words\
         <office:annotation office:name=\"2\" loext:parent-name=\"1\"><dc:creator>Bo</dc:creator>\
         <text:p>because</text:p></office:annotation>\
         <office:annotation-end office:name=\"1\"/>.</text:p>"
    );
    let file = file_of("", &body, "");
    let import = read(&file, &StyleSheet::default()).unwrap();
    let found = outline(&import.document);
    let lines: Vec<&str> = found.lines().map(str::trim_end).collect();
    let expected = [
        "Paragraph Body Attributes({}) []",
        "    \"a \"",
        "    \"new\" roles=[Insertion]",
        "Paragraph Body Attributes({}) [Insertion]",
        "    \"split\" roles=[Insertion]",
        "    \" rest\"",
        "Paragraph Body Attributes({}) []",
        "    \"left \"",
        "    \"end\" roles=[Deletion]",
        "Paragraph Body Attributes({}) [Deletion]",
        "    \"whole\" roles=[Deletion]",
        "Paragraph Body Attributes({}) [Deletion]",
        "    \"start\" roles=[Deletion]",
        "    \" right\"",
        "Paragraph Body Attributes({}) []",
        "    \"x\"",
        "    \"words\" roles=[Range]",
        "    \".\"",
    ];
    assert_eq!(lines, expected, "\n{found}");
    let mut comments: Vec<_> = import
        .document
        .annotations()
        .filter(|note| &*note.kind == "comment")
        .map(|note| {
            (
                note.text.to_string(),
                note.parent.is_some(),
                note.created_ms,
            )
        })
        .collect();
    comments.sort();
    assert_eq!(
        comments,
        [
            ("because".to_owned(), true, 0),
            ("why?".to_owned(), false, 1_766_448_000_000),
        ]
    );
}

#[test]
fn tables_pictures_columns_and_breaks_are_read() {
    let automatic = "<style:style style:name=\"C\" style:family=\"table-cell\">\
         <style:table-cell-properties fo:border=\"none\" fo:background-color=\"#d9efd9\"/>\
         </style:style><style:style style:name=\"S\" style:family=\"section\">\
         <style:section-properties><style:columns fo:column-count=\"2\"/>\
         </style:section-properties></style:style>\
         <style:style style:name=\"B\" style:family=\"paragraph\"><style:paragraph-properties \
         fo:break-before=\"page\"/></style:style>";
    let body = "<text:p>before</text:p><table:table table:name=\"Table1\">\
         <table:table-column table:number-columns-repeated=\"2\"/><table:table-row>\
         <table:table-cell table:style-name=\"C\" table:number-rows-spanned=\"2\">\
         <text:p>tall</text:p></table:table-cell><table:table-cell table:style-name=\"C\">\
         <text:p>b</text:p></table:table-cell></table:table-row><table:table-row>\
         <table:covered-table-cell/><table:table-cell table:style-name=\"C\"><text:p>d</text:p>\
         </table:table-cell></table:table-row></table:table>\
         <text:p><draw:frame draw:name=\"Map\" text:anchor-type=\"as-char\" \
         svg:width=\"30pt\" svg:height=\"15pt\"><draw:image xlink:href=\"Pictures/a.png\"/>\
         <svg:desc>A map</svg:desc></draw:frame></text:p>\
         <text:section text:style-name=\"S\"><text:p>narrow</text:p></text:section>\
         <text:p text:style-name=\"B\">next page</text:p>";
    let bare = "\"border-bottom\": String(\"none\"), \"border-left\": String(\"none\"), \
         \"border-right\": String(\"none\"), \"border-top\": String(\"none\")";
    let file = file_of(automatic, body, "");
    let import = read(&file, &StyleSheet::default()).unwrap();
    let found = outline(&import.document);
    for part in [
        "\"rowspan\": Number(2)",
        bare,
        "\"shading\"",
        "\"columns\": Number(2)",
        "\"break\": String(\"page\")",
        "Image",
    ] {
        assert!(found.contains(part), "{part} is missing in\n{found}");
    }
    assert!(import.missing_pictures.is_empty());
}

#[test]
fn other_files_are_refused() {
    let of = |file: &[u8]| read(file, &StyleSheet::default()).err();
    let not_text = zipped(&[(
        "content.xml".to_owned(),
        format!(
            "<office:document-content {NAMESPACES}><office:body><office:spreadsheet/>\
             </office:body></office:document-content>"
        )
        .into_bytes(),
    )]);
    let mut locked = unzipped(&file_of("", "<text:p>a</text:p>", ""));
    let manifest = b"<manifest:encryption-data/>".to_vec();
    locked.push(("META-INF/manifest.xml".to_owned(), manifest));
    for file in [b"no zip".to_vec(), not_text, zipped(&locked)] {
        assert!(matches!(of(&file), Some(ImportError::NotAnOfficeFile)));
    }
    let empty = file_of("", "<text:p/>", "");
    assert!(matches!(of(&empty), Some(ImportError::NoContent)));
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
            parts.iter().position(|(name, _)| name == "content.xml").unwrap()
        };
        damage(&mut parts[index].1, changes);
        if let Ok(import) = read(&zipped(&parts), &sheet) {
            prop_assert_eq!(import.document.validate(), Ok(()));
        }
    }
}

#[test]
fn tab_stops_go_to_libreoffice_and_come_back() {
    let (document, sheet) = with_tab_stops();
    let file = written(vec![document.clone()], &sheet, PageSetup::default());
    keep_sample("tabs.odt", &file);
    check_round_trip(&document, &sheet, "");
}

#[test]
fn tab_stops_count_from_the_indent_unless_the_file_says_otherwise() {
    let automatic = "<style:style style:name=\"P1\" style:family=\"paragraph\">\
        <style:paragraph-properties fo:margin-left=\"1in\"><style:tab-stops>\
        <style:tab-stop style:position=\"0.5in\"/>\
        <style:tab-stop style:position=\"2in\" style:type=\"char\" style:char=\",\"/>\
        </style:tab-stops></style:paragraph-properties></style:style>";
    let body = "<text:p text:style-name=\"P1\">a<text:tab/>b</text:p>";
    let file = file_of(automatic, body, "");
    let found = |file: &[u8]| {
        let import = read(file, &StyleSheet::default()).unwrap();
        let own = import.document.paragraphs().next().unwrap().clone();
        own.attributes.get(attribute::TAB_STOPS).cloned()
    };
    let expected = |first: f64, second: f64| {
        Some(json!([{"at": first as i64}, {"at": second as i64, "kind": "decimal"}]))
    };
    assert_eq!(found(&file), expected(108.0, 216.0));
    let settings = "<office:document-settings \
        xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
        xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\"><office:settings>\
        <config:config-item-set config:name=\"ooo:configuration-settings\">\
        <config:config-item config:name=\"TabsRelativeToIndent\" config:type=\"boolean\">false\
        </config:config-item></config:config-item-set></office:settings></office:document-settings>";
    let mut parts = unzipped(&file);
    parts.push(("settings.xml".to_owned(), settings.as_bytes().to_vec()));
    assert_eq!(found(&zipped(&parts)), expected(36.0, 144.0));
}

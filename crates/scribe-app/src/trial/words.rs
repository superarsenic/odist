use scribe_core::{
    Document, DocumentParts, Id, Node, NodeKind, StructureError, StyleRef, Text, attribute,
};

const TITLE: &str = "The Bridge of Salt";

const PARAGRAPHS: [(StyleRef, &str); 13] = [
    (
        StyleRef::Body,
        "Long ago the river ran straight through the city, and the bridge keepers were paid in \
         salt. “Efficient office staff,” they said, “ought to fly.” Nobody remembers why the \
         flood came: only that it came at night, quietly, and that 1,234 lanterns went out — one \
         after another.",
    ),
    (StyleRef::Heading(1), "Других берегов нет"),
    (
        StyleRef::Body,
        "Съешь же ещё этих мягких французских булок, да выпей чаю. Река шла прямо через город, и \
         никто уже не помнил, кто первым перешёл её по льду.",
    ),
    (
        StyleRef::Body,
        "Ξεσκεπάζω την ψυχοφθόρα βδελυγμία. Příliš žluťoučký kůň úpěl ďábelské ódy. Zażółć gęślą \
         jaźń. İstanbul’da ılık bir gün. Tiếng Việt có nhiều dấu.",
    ),
    (StyleRef::Heading(1), "من اليمين إلى اليسار"),
    (
        StyleRef::Body,
        "كان النهر يجري عبر المدينة، وكان حراس الجسر يتقاضون أجورهم ملحًا. لا أحد يتذكر لماذا جاء \
         الفيضان، سوى أنه جاء ليلًا وبهدوء، وأن 1234 مصباحًا انطفأت واحدًا بعد آخر.",
    ),
    (
        StyleRef::Body,
        "הנהר זרם ישר דרך העיר, ושומרי הגשר קיבלו את שכרם במלח. The word “bridge” stands here in English.",
    ),
    (StyleRef::Heading(1), "川と橋"),
    (
        StyleRef::Body,
        "川は町の真ん中をまっすぐに流れ、橋の番人は塩で給料をもらっていた。なぜ洪水が来たのか、\
         もう誰も覚えていない。",
    ),
    (
        StyleRef::Body,
        "河水笔直地穿过城市，守桥人的工钱是盐。강은 도시를 곧게 가로질러 흘렀다.",
    ),
    (
        StyleRef::Body,
        "नदी शहर के बीच से सीधी बहती थी। แม่น้ำไหลตรงผ่านเมือง",
    ),
    (StyleRef::Heading(1), "Emoji 🐉"),
    (
        StyleRef::Body,
        "😀 🎲 🗡️ 🏰 👩‍🚀 👨‍👩‍👧‍👦 🇫🇮 🏴‍☠️ ❤️ 👍🏽 and words after them.",
    ),
];

const TABLE_NAME: &str = "Salt in the storehouse";
const HEADER: [&str; 3] = ["Keeper", "Nights", "Salt, kg"];
const KEEPERS: [[&str; 3]; 20] = [
    ["Aino", "12", "30"],
    [
        "Bo, who also counts the lanterns on the far bank",
        "9",
        "22.5",
    ],
    ["سلمى", "4", "10"],
    ["Дарья", "11", "27.5"],
    ["Eino", "3", "7.5"],
    ["Φωτεινή", "8", "20"],
    ["Gunnel", "5", "12.5"],
    ["הדס", "6", "15"],
    ["石田", "2", "5"],
    ["Jarmo", "10", "25"],
    ["김하늘", "7", "17.5"],
    ["李桥", "1", "2.5"],
    ["Mirjam", "13", "32.5"],
    ["Nils 🧂", "14", "35"],
    ["Ólafur", "15", "37.5"],
    ["Pelageja", "16", "40"],
    ["Quirin", "17", "42.5"],
    ["Zoë", "18", "45"],
    ["Đặng Thu", "19", "47.5"],
    ["Åke", "20", "50"],
];
const SHADED_ROW: usize = 1;
const TOGETHER: &str = "Together";
const SUM: &str = "525";
const BETWEEN: &str = "Between the box and the table.";
const BOXED: [&str; 2] = [
    "Whoever crosses the bridge at night leaves a pinch of salt on the railing.",
    "Nobody checks. Everybody does it.",
];
const LEDGER_NAME: &str = "The long ledger";
const NIGHTS_IN_LEDGER: usize = 400;
pub const LAST_SENTENCE: &str = "The last lantern is lit, and the ledger ends here.";

fn set(mut node: Node, name: &str, value: &str) -> Node {
    node.attributes = node.attributes.with(name, Some(value.into()));
    node
}

fn body(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

fn heading(text: &str) -> Node {
    body(text).styled(StyleRef::Heading(1))
}

fn cell(text: &str) -> [Node; 2] {
    let cell = Node::container(NodeKind::Cell);
    let paragraph = body(text).inside(cell.id);
    [cell, paragraph]
}

fn table() -> Vec<Node> {
    let mut rows: Vec<Vec<[Node; 2]>> = std::iter::once(&HEADER)
        .chain(&KEEPERS)
        .map(|row| row.iter().map(|text| cell(text)).collect())
        .collect();
    let [shaded, _] = &mut rows[1 + SHADED_ROW][2];
    *shaded = set(shaded.clone(), attribute::SHADING, "yellow");
    let [name, name_text] = cell(TOGETHER);
    let [sum, sum_text] = cell(SUM);
    rows.push(vec![
        [set(name, attribute::COLUMN_SPAN, "2"), name_text],
        [set(sum, attribute::FORMULA, "SUM(ABOVE)"), sum_text],
    ]);
    let table = Node::container(NodeKind::Table);
    let table_id = table.id;
    let mut nodes = vec![table];
    for (number, cells) in rows.into_iter().enumerate() {
        let mut row = Node::container(NodeKind::Row).inside(table_id);
        if number == 0 {
            row = set(row, attribute::HEADER, "true");
        }
        let row_id = row.id;
        nodes.push(row);
        for [cell, paragraph] in cells {
            nodes.extend([cell.inside(row_id), paragraph]);
        }
    }
    nodes
}

fn text_box() -> Vec<Node> {
    let outside = set(
        Node::container(NodeKind::Callout),
        attribute::CALLOUT_KIND,
        "note",
    );
    let inside = BOXED.map(|text| body(text).inside(outside.id));
    std::iter::once(outside).chain(inside).collect()
}

fn ledger() -> impl Iterator<Item = Node> {
    let nights = (1..=NIGHTS_IN_LEDGER).map(|night| {
        body(&format!(
            "Night {night}. The bridge was quiet and the salt was dry."
        ))
    });
    std::iter::once(heading(LEDGER_NAME))
        .chain(nights)
        .chain([body(LAST_SENTENCE)])
}

pub fn sample_chapter() -> Result<Document, StructureError> {
    let title = Node::paragraph(Text::plain(TITLE)).styled(StyleRef::Title);
    let paragraphs = PARAGRAPHS
        .iter()
        .map(|(style, text)| Node::paragraph(Text::plain(text)).styled(*style));
    let nodes = std::iter::once(title)
        .chain(paragraphs)
        .chain(text_box())
        .chain([body(BETWEEN), heading(TABLE_NAME)])
        .chain(table())
        .chain(ledger())
        .collect();
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))
}

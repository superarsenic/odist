use scribe_core::{Document, DocumentParts, Id, Node, StructureError, StyleRef, Text};

const TITLE: &str = "The Bridge of Salt";

const PARAGRAPHS: [(StyleRef, &str); 14] = [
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
    (StyleRef::Body, ""),
];

pub fn sample_chapter() -> Result<Document, StructureError> {
    let title = Node::paragraph(Text::plain(TITLE)).styled(StyleRef::Title);
    let paragraphs = PARAGRAPHS
        .iter()
        .map(|(style, text)| Node::paragraph(Text::plain(text)).styled(*style));
    let nodes = std::iter::once(title).chain(paragraphs).collect();
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))
}

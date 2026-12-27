const WORDS: [&str; 86] = [
    "the",
    "of",
    "and",
    "a",
    "to",
    "in",
    "was",
    "he",
    "she",
    "it",
    "that",
    "with",
    "for",
    "his",
    "her",
    "on",
    "as",
    "at",
    "by",
    "from",
    "they",
    "were",
    "had",
    "not",
    "but",
    "all",
    "there",
    "when",
    "into",
    "over",
    "after",
    "before",
    "through",
    "against",
    "lantern",
    "harbour",
    "whisper",
    "cathedral",
    "ember",
    "silver",
    "mountain",
    "river",
    "thunder",
    "journey",
    "stranger",
    "kingdom",
    "shadow",
    "forgotten",
    "office",
    "afflicted",
    "wolves",
    "orchard",
    "beneath",
    "ancient",
    "midnight",
    "captain",
    "village",
    "spell",
    "dragon",
    "merchant",
    "ruins",
    "crossroads",
    "tavern",
    "warden",
    "library",
    "compass",
    "storm",
    "fortress",
    "pilgrim",
    "chronicle",
    "lighthouse",
    "labyrinth",
    "oath",
    "crown",
    "saltwater",
    "quietly",
    "suddenly",
    "remembered",
    "wandered",
    "answered",
    "carried",
    "listened",
    "followed",
    "vanished",
    "glimmering",
    "impossible",
];

struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % bound as u64).unwrap_or(0)
    }
}

pub fn synthetic_novel(word_count: usize, seed: u64) -> Vec<String> {
    let mut random = SplitMix(seed);
    let mut paragraphs = Vec::new();
    let mut written = 0;
    while written < word_count {
        let mut paragraph = String::new();
        for _ in 0..3 + random.below(6) {
            if written == word_count {
                break;
            }
            if !paragraph.is_empty() {
                paragraph.push(' ');
            }
            let words = (6 + random.below(15)).min(word_count - written);
            push_sentence(&mut paragraph, words, &mut random);
            written += words;
        }
        paragraphs.push(paragraph);
    }
    paragraphs
}

fn push_sentence(paragraph: &mut String, words: usize, random: &mut SplitMix) {
    for index in 0..words {
        let word = WORDS[random.below(WORDS.len())];
        if index == 0 {
            paragraph.push_str(&word[..1].to_uppercase());
            paragraph.push_str(&word[1..]);
        } else {
            paragraph.push(' ');
            paragraph.push_str(word);
        }
        if index + 1 < words && random.below(9) == 0 {
            paragraph.push(',');
        }
    }
    paragraph.push(if random.below(7) == 0 { '?' } else { '.' });
}

pub fn mixed_script_sample() -> [&'static str; 7] {
    [
        "Writer's Multitool: an efficient office for fifty affluent ffiddlers.",
        "مرحبا بالعالم، هذا نص تجريبي.",
        "Hebrew: שלום עולם, זהו טקסט לדוגמה.",
        "Mixed direction: the word שלום means peace and مرحبا means hello.",
        "Emoji: family 👩‍👩‍👧‍👦 thumbs 👍🏽 flag 🇫🇮 keycap 1️⃣ heart ❤️",
        "Combining: e\u{301} a\u{308} Z\u{335}\u{326} — Ǆ ﬁ ligature.",
        "A very long unbreakable word: Supercalifragilisticexpialidociousandthensomemoretoforceanemergencybreakinsidethewordbecauseitdoesnotfit.",
    ]
}

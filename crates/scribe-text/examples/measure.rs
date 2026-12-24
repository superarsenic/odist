use scribe_core::CharOffset;
use scribe_text::{LayoutStyle, ParagraphLayout, TextAlignment, Typesetter, synthetic_novel};
use std::error::Error;
use std::hint::black_box;
use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const COLUMN: f32 = 620.0;
const NOVEL_WORDS: usize = 200_000;
const SEED: u64 = 42;
const LONG_PARAGRAPH: usize = 100_000;
const WALKED_PARAGRAPH: usize = 10_000;
const LONG_GAP: &str = "                                        ";
const ROUNDS: usize = 200;

fn main() -> Result<(), Box<dyn Error>> {
    let mut typesetter = Typesetter::with_bundled_fonts();
    let prose = synthetic_novel(2_000, SEED).join(" ");
    for length in [223, 4_460] {
        let text: String = prose.chars().take(length).collect();
        let median = median_time(&mut typesetter, &text)?;
        println!("{length} characters: {median:?}");
    }
    let gapped = text_with_long_gaps(LONG_PARAGRAPH);
    let plain: String = synthetic_novel(LONG_PARAGRAPH / 4, SEED)
        .join(" ")
        .chars()
        .take(LONG_PARAGRAPH)
        .collect();
    for (name, text) in [("prose", plain), ("long gaps", gapped)] {
        let started = Instant::now();
        let layout = typesetter.lay_out(&text, &style(), &[], Some(COLUMN));
        println!(
            "{LONG_PARAGRAPH} characters of {name}: {:?}",
            started.elapsed()
        );
        require_complete(&layout, &text)?;
    }
    let text: String = prose.chars().take(WALKED_PARAGRAPH).collect();
    let layout = typesetter.lay_out(&text, &style(), &[], Some(COLUMN));
    let started = Instant::now();
    let count = layout.word_starts().count();
    println!("{count} word starts: {:?}", started.elapsed());
    let started = Instant::now();
    let mut offset = CharOffset(0);
    while offset < layout.len() {
        offset = black_box(layout.next_word(offset));
    }
    println!("next word through all of them: {:?}", started.elapsed());
    let novel = synthetic_novel(NOVEL_WORDS, SEED);
    let threads = std::thread::available_parallelism().map_or(1, NonZero::get);
    for threads in [1, threads] {
        let started = Instant::now();
        lay_out_novel(&typesetter, &novel, threads)?;
        println!(
            "{NOVEL_WORDS} words on {threads} threads: {:?}",
            started.elapsed()
        );
    }
    Ok(())
}

fn text_with_long_gaps(length: usize) -> String {
    let words = synthetic_novel(length / 4, SEED).join(" ");
    let mut text = String::with_capacity(length);
    for (index, word) in words.split(' ').cycle().enumerate() {
        text.push_str(word);
        text.push_str(if index % 8 == 7 { LONG_GAP } else { " " });
        if text.len() >= length {
            break;
        }
    }
    text.chars().take(length).collect()
}

fn style() -> LayoutStyle {
    LayoutStyle {
        alignment: TextAlignment::Justify,
        ..LayoutStyle::default()
    }
}

fn median_time(typesetter: &mut Typesetter, text: &str) -> Result<Duration, Box<dyn Error>> {
    let mut times = Vec::with_capacity(ROUNDS);
    for _ in 0..ROUNDS {
        let started = Instant::now();
        let layout = typesetter.lay_out(black_box(text), &style(), &[], Some(COLUMN));
        times.push(started.elapsed());
        require_complete(&layout, text)?;
    }
    times.sort();
    Ok(times[ROUNDS / 2])
}

fn lay_out_novel(
    typesetter: &Typesetter,
    novel: &[String],
    threads: usize,
) -> Result<(), Box<dyn Error>> {
    let next = AtomicUsize::new(0);
    let work = || -> Result<usize, String> {
        let mut own = typesetter.clone();
        let mut finished = Vec::new();
        while let Some(text) = novel.get(next.fetch_add(1, Ordering::Relaxed)) {
            let layout = own.lay_out(text, &style(), &[], Some(COLUMN));
            require_complete(&layout, text)?;
            finished.push(layout);
        }
        Ok(finished.len())
    };
    let counts: Vec<Result<usize, String>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|_| Err("a worker panicked".into()))
            })
            .collect()
    });
    let mut paragraphs = 0;
    for count in counts {
        paragraphs += count?;
    }
    if paragraphs != novel.len() {
        return Err(format!("laid out {paragraphs} of {} paragraphs", novel.len()).into());
    }
    Ok(())
}

fn require_complete(layout: &ParagraphLayout, text: &str) -> Result<(), String> {
    let glyphs: usize = layout
        .lines()
        .iter()
        .flat_map(|line| &line.runs)
        .map(|run| run.glyphs.len())
        .sum();
    let characters = text.chars().count();
    let expected_lines = characters / 150;
    if glyphs * 10 < characters * 9 || layout.lines().len() <= expected_lines {
        return Err(format!(
            "{characters} characters became {glyphs} glyphs on {} lines",
            layout.lines().len()
        ));
    }
    Ok(())
}

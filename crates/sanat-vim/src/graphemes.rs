use icu_segmenter::GraphemeClusterSegmenter;

pub fn next(text: &str, offset: u32) -> u32 {
    let mut furthest = 0;
    boundaries(text)
        .inspect(|boundary| furthest = *boundary)
        .find(|boundary| *boundary > offset)
        .unwrap_or(furthest)
}

pub fn split(text: &str) -> impl Iterator<Item = &str> {
    let ends = GraphemeClusterSegmenter::new().segment_str(text);
    let mut start = 0;
    ends.filter_map(move |end| {
        let part = text.get(start..end);
        start = end;
        part.filter(|part| !part.is_empty())
    })
}

pub fn previous(text: &str, offset: u32) -> u32 {
    boundaries(text)
        .take_while(|boundary| *boundary < offset)
        .last()
        .unwrap_or(0)
}

fn boundaries(text: &str) -> impl Iterator<Item = u32> {
    let mut start = 0;
    let mut count = 0;
    GraphemeClusterSegmenter::new()
        .segment_str(text)
        .map(move |end| {
            count += text.get(start..end).map_or(0, |part| part.chars().count());
            start = end;
            u32::try_from(count).unwrap_or(u32::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::{next, previous, split};

    const FAMILY: &str = "a\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}e\u{301}";

    #[test]
    fn a_text_is_split_into_whole_characters() {
        let parts: Vec<&str> = split(FAMILY).collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[2], "e\u{301}");
        assert_eq!(split("").count(), 0);
    }

    #[test]
    fn a_character_of_several_code_points_is_passed_as_a_whole() {
        assert_eq!(next(FAMILY, 0), 1);
        assert_eq!(next(FAMILY, 1), 6);
        assert_eq!(next(FAMILY, 6), 8);
        assert_eq!(previous(FAMILY, 8), 6);
        assert_eq!(previous(FAMILY, 6), 1);
    }

    #[test]
    fn the_edges_of_the_text_are_never_passed() {
        assert_eq!(next(FAMILY, 8), 8);
        assert_eq!(previous(FAMILY, 0), 0);
        assert_eq!(next("", 0), 0);
    }
}

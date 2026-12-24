mod support;

use scribe_text::{BUNDLED_FIXED_WIDTH, BUNDLED_SERIF, FontSources, Fonts};
use support::emoji_font::FAMILY_NAME;
use support::fonts_with_emoji;

#[test]
fn an_emoji_font_joins_the_bundled_ones() {
    let mut fonts = fonts_with_emoji();
    assert!(fonts.has_family(FAMILY_NAME));
    assert!(fonts.has_family(BUNDLED_SERIF));
}

#[test]
fn every_family_can_be_read_ahead() {
    assert_eq!(Fonts::new(FontSources::Bundled).read_every_family(), 4);
    assert_eq!(fonts_with_emoji().read_every_family(), 5);
}

#[test]
fn only_bundled_fonts_are_listed_unless_system_fonts_are_wanted() {
    let mut fonts = Fonts::new(FontSources::Bundled);
    assert_eq!(
        fonts.families(),
        [
            BUNDLED_FIXED_WIDTH,
            "Noto Naskh Arabic",
            BUNDLED_SERIF,
            "Noto Serif Hebrew",
        ]
    );
    assert!(fonts.has_family("noto serif"));
    assert!(!fonts.has_family("Arial"));
}

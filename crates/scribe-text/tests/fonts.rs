use scribe_text::{BUNDLED_FIXED_WIDTH, BUNDLED_SERIF, FontSources, Fonts};

#[test]
fn only_bundled_fonts_are_listed_unless_system_fonts_are_wanted() {
    let mut fonts = Fonts::new(FontSources::Bundled);
    assert_eq!(
        fonts.families(),
        [
            BUNDLED_FIXED_WIDTH,
            "Noto Color Emoji",
            "Noto Naskh Arabic",
            BUNDLED_SERIF,
            "Noto Serif Hebrew",
        ]
    );
    assert!(fonts.has_family("noto serif"));
    assert!(!fonts.has_family("Arial"));
}

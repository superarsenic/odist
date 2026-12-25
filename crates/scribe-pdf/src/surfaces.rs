use krilla::page::{Page, PageSettings};
use krilla::surface::Surface;
use std::mem::ManuallyDrop;

#[allow(clippy::disallowed_methods)]
pub(crate) fn draw_on_page(
    pdf: &mut krilla::Document,
    settings: PageSettings,
    draw: impl FnOnce(&mut Surface<'_>),
    add_links: impl FnOnce(&mut Page<'_>),
) {
    let mut page = ManuallyDrop::new(pdf.start_page_with(settings));
    let mut surface = ManuallyDrop::new(page.surface());
    draw(&mut surface);
    ManuallyDrop::into_inner(surface).finish();
    add_links(&mut page);
    ManuallyDrop::into_inner(page).finish();
}

#[allow(clippy::disallowed_methods)]
pub(crate) fn draw_unseen(surface: &mut Surface<'_>, draw: impl FnOnce(&mut Surface<'_>)) {
    let mut unused = surface.stream_builder();
    let mut elsewhere = ManuallyDrop::new(unused.surface());
    draw(&mut elsewhere);
    ManuallyDrop::into_inner(elsewhere).finish();
    unused.finish();
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{draw_on_page, draw_unseen};
    use crate::panics::unless_it_panics;
    use krilla::geom::Transform;
    use krilla::page::PageSettings;
    use krilla::surface::Surface;

    fn panic_while_moved(surface: &mut Surface<'_>) {
        surface.push_transform(&Transform::from_translate(1.0, 1.0));
        panic!("as a damaged font does");
    }

    #[test]
    fn a_panic_on_a_moved_page_is_caught() {
        let mut pdf = krilla::Document::new();
        let settings = PageSettings::default();
        let work = || draw_on_page(&mut pdf, settings, panic_while_moved, |_| {});
        assert_eq!(unless_it_panics(work), None);
    }

    #[test]
    fn a_panic_on_a_moved_surface_beside_a_page_is_caught() {
        let mut pdf = krilla::Document::new();
        let draw = |surface: &mut Surface<'_>| draw_unseen(surface, panic_while_moved);
        let work = || draw_on_page(&mut pdf, PageSettings::default(), draw, |_| {});
        assert_eq!(unless_it_panics(work), None);
    }

    #[test]
    fn a_panic_after_the_drawing_is_caught() {
        let mut pdf = krilla::Document::new();
        let fail = |_: &mut krilla::page::Page<'_>| panic!("as a damaged link does");
        let work = || draw_on_page(&mut pdf, PageSettings::default(), |_| {}, fail);
        assert_eq!(unless_it_panics(work), None);
    }
}

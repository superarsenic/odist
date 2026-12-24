use crate::fonts::Typefaces;
use crate::page::{Page, Photo, Sheet};
use crate::pattern::pieces_of;
use crate::pictures::Pictures;
use crate::text::write_run;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;
use scribe_scene::{Color, Picture, Rectangle, Turn};

#[derive(Default)]
pub(crate) struct Store {
    pub(crate) typefaces: Typefaces,
    pub(crate) pictures: Pictures,
}

pub(crate) fn draw(surface: &mut Surface<'_>, page: &Page<'_>, store: &mut Store) {
    let sheet = page.sheet();
    let layers = page.frame.layers();
    for (_, content) in layers.filter(|(layer, _)| layer.belongs_to_document()) {
        for fill in &content.fills {
            draw_rectangles(surface, &sheet, [fill.area], fill.color);
        }
        for line in &content.lines {
            draw_rectangles(surface, &sheet, pieces_of(line), line.color);
        }
        for picture in &content.pictures {
            show(surface, &sheet, picture, page.photos, &mut store.pictures);
        }
        for run in &content.glyphs {
            write_run(surface, &sheet, run, &mut store.typefaces);
        }
    }
    store.pictures.forget_unused();
}

pub(crate) fn fill_of(color: Color) -> Fill {
    let channel = |share: f32| (share.clamp(0.0, 1.0) * 255.0).round() as u8;
    Fill {
        paint: rgb::Color::new(
            channel(color.red),
            channel(color.green),
            channel(color.blue),
        )
        .into(),
        opacity: NormalizedF32::new(color.alpha.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }
}

fn draw_rectangles(
    surface: &mut Surface<'_>,
    sheet: &Sheet,
    areas: impl IntoIterator<Item = Rectangle>,
    color: Color,
) {
    let mut path = PathBuilder::new();
    for area in areas {
        if let Some(area) = sheet.rectangle(area) {
            path.push_rect(area);
        }
    }
    if let Some(path) = path.finish() {
        surface.set_stroke(None);
        surface.set_fill(Some(fill_of(color)));
        surface.draw_path(&path);
    }
}

fn show(
    surface: &mut Surface<'_>,
    sheet: &Sheet,
    picture: &Picture,
    photos: &[Photo],
    pictures: &mut Pictures,
) {
    let Some(area) = sheet.rectangle(picture.area) else {
        return;
    };
    let Some(image) = pictures.get(&picture.bitmap, photos) else {
        return;
    };
    let (placement, across, down) = match picture.turn {
        Turn::None => (
            Transform::from_translate(area.left(), area.top()),
            area.width(),
            area.height(),
        ),
        Turn::Up => (
            Transform::from_row(0.0, -1.0, 1.0, 0.0, area.left(), area.bottom()),
            area.height(),
            area.width(),
        ),
        Turn::Down => (
            Transform::from_row(0.0, 1.0, -1.0, 0.0, area.right(), area.top()),
            area.height(),
            area.width(),
        ),
    };
    if let Some(size) = Size::from_wh(across, down) {
        surface.push_transform(&placement);
        surface.draw_image(image, size);
        surface.pop();
    }
}

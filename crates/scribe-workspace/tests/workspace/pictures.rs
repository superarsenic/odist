use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use scribe_interchange::Asset;
use scribe_workspace::{decoded, imported_picture};
use std::io::Cursor;

const EXIF_TURNED: [u8; 36] =
    *b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";

fn written(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let picture = RgbaImage::from_pixel(width, height, Rgba([10, 200, 30, 255]));
    let mut bytes = Cursor::new(Vec::new());
    let picture = DynamicImage::from(picture);
    let picture = match format {
        ImageFormat::Jpeg => DynamicImage::from(picture.into_rgb8()),
        _ => picture,
    };
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

fn size_of(bytes: &[u8]) -> Option<(u32, u32)> {
    let asset = Asset {
        media_type: "image/png".into(),
        bytes: bytes.into(),
    };
    let bitmap = decoded(&asset)?;
    assert_eq!(bitmap.rgba.len() as u32, bitmap.width * bitmap.height * 4);
    Some((bitmap.width, bitmap.height))
}

#[test]
fn the_kinds_scribe_keeps_are_decoded() {
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::Gif,
        ImageFormat::WebP,
    ] {
        assert_eq!(size_of(&written(6, 4, format)), Some((6, 4)), "{format:?}");
    }
    assert_eq!(size_of(&written(6, 4, ImageFormat::Bmp)), None);
}

#[test]
fn damaged_pictures_are_none() {
    let whole = written(60, 40, ImageFormat::Png);
    assert_eq!(size_of(&whole[..40]), None);
    assert_eq!(size_of(b""), None);
    assert_eq!(size_of(b"text"), None);
}

#[test]
fn large_pictures_are_made_smaller() {
    let large = written(5120, 10, ImageFormat::Png);
    assert_eq!(size_of(&large), Some((2560, 5)));
}

#[test]
fn photos_are_turned_as_the_camera_says() {
    let photo = written(30, 20, ImageFormat::Jpeg);
    let turned = [&photo[..2], &EXIF_TURNED, &photo[2..]].concat();
    assert_eq!(size_of(&turned), Some((20, 30)));
}

#[test]
fn a_picture_keeps_its_bytes_or_becomes_a_png() {
    for (format, media_type) in [
        (ImageFormat::Png, "image/png"),
        (ImageFormat::Jpeg, "image/jpeg"),
        (ImageFormat::Gif, "image/gif"),
        (ImageFormat::WebP, "image/webp"),
    ] {
        let bytes = written(6, 4, format);
        let imported = imported_picture(&bytes).unwrap();
        assert_eq!(imported.asset.media_type, media_type);
        assert_eq!(imported.asset.bytes[..], bytes);
        assert_eq!(imported.picture.asset, imported.asset.id());
        let size = (imported.picture.pixel_width, imported.picture.pixel_height);
        assert_eq!(size, (6, 4));
    }
    for format in [ImageFormat::Bmp, ImageFormat::Ico, ImageFormat::Tiff] {
        let imported = imported_picture(&written(6, 4, format)).unwrap();
        assert_eq!(imported.asset.media_type, "image/png", "{format:?}");
        let shown = decoded(&imported.asset).unwrap();
        assert_eq!((shown.width, shown.height), (6, 4));
        assert_eq!(shown.rgba[..4], [10, 200, 30, 255]);
    }
}

#[test]
fn a_picture_has_the_size_it_is_shown_with() {
    let mut photo = written(30, 20, ImageFormat::Jpeg);
    photo.splice(2..2, EXIF_TURNED);
    let picture = imported_picture(&photo).unwrap().picture;
    assert_eq!((picture.pixel_width, picture.pixel_height), (20, 30));
    let large = imported_picture(&written(5120, 10, ImageFormat::Png)).unwrap();
    assert_eq!(large.picture.pixel_width, 5120);
}

#[test]
fn damaged_and_unknown_pictures_are_refused() {
    let whole = written(60, 40, ImageFormat::Png);
    for bytes in [&whole[..40], b"", b"text", b"<svg/>"] {
        assert_eq!(imported_picture(bytes), None);
    }
    assert_eq!(imported_picture(&written(6, 4, ImageFormat::Qoi)), None);
}

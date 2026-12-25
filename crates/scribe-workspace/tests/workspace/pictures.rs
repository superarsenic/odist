use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use scribe_interchange::Asset;
use scribe_workspace::decoded;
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

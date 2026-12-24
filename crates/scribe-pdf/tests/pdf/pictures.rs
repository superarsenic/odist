use crate::reader::Reader;
use crate::support::{finished, page, read_frame};
use image::{DynamicImage, ImageFormat, RgbImage, RgbaImage};
use scribe_pdf::{Page, Photo};
use scribe_scene::{Bitmap, Frame, Layer, Picture, Rectangle, Turn};
use std::io::Cursor;
use std::sync::Arc;

const AREA: Rectangle = Rectangle::new(120.0, 70.0, 40.0, 20.0);
const EXIF_TURNED: [u8; 36] =
    *b"\xFF\xE1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";

fn bitmap(alpha: u8) -> Arc<Bitmap> {
    Arc::new(Bitmap {
        width: 1,
        height: 1,
        rgba: vec![100, 50, 0, alpha],
    })
}

fn frame_with(bitmap: &Arc<Bitmap>, turns: &[Turn]) -> Frame {
    let mut frame = Frame::new(12.5);
    frame.layer_mut(Layer::Text).pictures = turns
        .iter()
        .map(|&turn| Picture {
            bitmap: bitmap.clone(),
            area: AREA,
            turn,
        })
        .collect();
    frame
}

fn jpeg() -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    DynamicImage::from(RgbImage::new(30, 20))
        .write_to(&mut bytes, ImageFormat::Jpeg)
        .unwrap();
    bytes.into_inner()
}

fn with_photo(jpeg: Vec<u8>) -> Reader {
    let bitmap = bitmap(255);
    let frame = frame_with(&bitmap, &[Turn::None]);
    let photos = [Photo {
        bitmap,
        jpeg: Arc::new(jpeg),
    }];
    let page = Page {
        photos: &photos,
        ..page(&frame)
    };
    Reader::new(&finished(&page).bytes)
}

#[test]
fn an_image_is_stored_once_with_its_transparency_apart() {
    let pdf = read_frame(&frame_with(
        &bitmap(200),
        &[Turn::None, Turn::Up, Turn::Down],
    ));
    assert_eq!(pdf.with("/ColorSpace/DeviceRGB").len(), 1);
    assert_eq!(pdf.with("/SMask ").len(), 1);
    let operators = pdf.operators(0);
    assert_eq!(operators.matches(" Do").count(), 3);
    assert!(operators.contains("30 0 0 15 15 420 cm"), "{operators}");
    assert!(operators.contains("0 15 -30 0 45 420 cm"), "{operators}");
    assert!(operators.contains("0 -15 30 0 15 435 cm"), "{operators}");
}

#[test]
fn an_opaque_image_has_no_mask() {
    let pdf = read_frame(&frame_with(&bitmap(255), &[Turn::None]));
    assert_eq!(pdf.with("/Subtype/Image").len(), 1);
    assert!(pdf.with("/SMask ").is_empty());
}

#[test]
fn a_photo_keeps_its_jpeg_data() {
    let bytes = jpeg();
    let pdf = with_photo(bytes.clone());
    let image = pdf.with("/Subtype/Image").pop().unwrap();
    assert!(image.contains("/Width 30") && image.contains("/Height 20"));
    assert!(image.contains("/DCTDecode"), "{image}");
    let id = (1..100).find(|&id| pdf.object(id) == image).unwrap();
    assert_eq!(pdf.stream(id), bytes);
}

#[test]
fn a_photo_that_the_camera_marked_as_turned_is_written_as_shown() {
    let bytes = jpeg();
    let turned = [&bytes[..2], &EXIF_TURNED, &bytes[2..]].concat();
    for unusable in [turned, b"no photo".to_vec(), Vec::new()] {
        let image = with_photo(unusable).with("/Subtype/Image").pop().unwrap();
        assert!(image.contains("/Width 1/"), "{image}");
        assert!(!image.contains("/DCTDecode"));
    }
}

#[test]
fn a_damaged_picture_is_left_out() {
    let damaged = Arc::new(Bitmap {
        width: 5,
        height: 5,
        rgba: RgbaImage::new(2, 2).into_raw(),
    });
    let empty = Arc::new(Bitmap {
        width: 0,
        height: 5,
        rgba: Vec::new(),
    });
    for bitmap in [damaged, empty] {
        let pdf = read_frame(&frame_with(&bitmap, &[Turn::None]));
        assert!(pdf.with("/Subtype/Image").is_empty());
    }
}

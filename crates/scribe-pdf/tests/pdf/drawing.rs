use crate::support::{INK, read_frame};
use scribe_scene::{Color, Fill, Frame, Layer, LinePattern, PatternedLine, Rectangle};

const AREA: Rectangle = Rectangle::new(120.0, 70.0, 40.0, 20.0);

#[test]
fn a_pdf_leaves_out_what_only_helps_with_editing() {
    let mut frame = Frame::new(12.5);
    for (index, layer) in Layer::ALL.into_iter().enumerate() {
        frame.layer_mut(layer).fills.push(Fill {
            area: AREA,
            color: Color::rgb(index as u8, 0, 0),
        });
    }
    let operators = read_frame(&frame).operators(0);
    let printed = Layer::ALL
        .iter()
        .filter(|layer| layer.belongs_to_document());
    assert_eq!(operators.matches(" f ").count(), printed.count());
    assert!(
        operators.contains("15 15 m 45 15 l 45 30 l 15 30 l h"),
        "{operators}"
    );
}

#[test]
fn see_through_colours_keep_their_opacity() {
    let mut frame = Frame::new(12.5);
    frame.layer_mut(Layer::Highlights).fills.push(Fill {
        area: AREA,
        color: INK.with_alpha(0.2),
    });
    let states = read_frame(&frame).with("/ExtGState");
    assert!(
        states.iter().any(|state| state.contains("/ca 0.2")),
        "{states:?}"
    );
}

#[test]
fn a_dashed_line_is_drawn_in_pieces_of_one_shape() {
    let mut frame = Frame::new(12.5);
    frame.layer_mut(Layer::Borders).lines.push(PatternedLine {
        area: Rectangle::new(120.0, 70.0, 100.0, 2.0),
        color: INK,
        pattern: LinePattern::Dashed,
    });
    let operators = read_frame(&frame).operators(0);
    assert_eq!(operators.matches(" h ").count(), 10);
    assert_eq!(operators.matches(" f ").count(), 1);
}

#[test]
fn shapes_beside_the_sheet_or_without_size_are_not_drawn() {
    let mut frame = Frame::new(12.5);
    for area in [
        Rectangle::new(520.0, 70.0, 40.0, 20.0),
        Rectangle::new(120.0, 660.0, 40.0, 20.0),
        Rectangle::new(120.0, 20.0, 40.0, 20.0),
        Rectangle::new(120.0, 70.0, 0.0, 20.0),
        Rectangle::new(f32::NAN, 70.0, 40.0, 20.0),
        Rectangle::new(120.0, 70.0, 40.0, f32::INFINITY),
    ] {
        frame
            .layer_mut(Layer::Shading)
            .fills
            .push(Fill { area, color: INK });
    }
    assert!(!read_frame(&frame).operators(0).contains(" f "));
}

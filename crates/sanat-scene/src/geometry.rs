#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rectangle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rectangle {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.x && point.x < self.right() && point.y >= self.y && point.y < self.bottom()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

impl Color {
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red: red as f32 / 255.0,
            green: green as f32 / 255.0,
            blue: blue as f32 / 255.0,
            alpha: 1.0,
        }
    }

    #[must_use]
    pub const fn with_alpha(self, alpha: f32) -> Self {
        Self { alpha, ..self }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Turn {
    #[default]
    None,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnedBox {
    pub turn: Turn,
    pub line_length: f32,
    pub height: f32,
}

impl TurnedBox {
    pub fn place(&self, area: Rectangle) -> Rectangle {
        match self.turn {
            Turn::None => area,
            Turn::Up => Rectangle::new(
                area.y,
                self.line_length - area.right(),
                area.height,
                area.width,
            ),
            Turn::Down => {
                Rectangle::new(self.height - area.bottom(), area.x, area.height, area.width)
            }
        }
    }

    pub fn locate(&self, placed: Point) -> Point {
        match self.turn {
            Turn::None => placed,
            Turn::Up => Point {
                x: self.line_length - placed.y,
                y: placed.x,
            },
            Turn::Down => Point {
                x: placed.y,
                y: self.height - placed.x,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Point, Rectangle, Turn, TurnedBox};

    #[test]
    fn a_point_in_turned_text_is_found_where_it_was_drawn() {
        for turn in [Turn::None, Turn::Up, Turn::Down] {
            let text = TurnedBox {
                turn,
                line_length: 100.0,
                height: 40.0,
            };
            let letter = Rectangle::new(10.0, 5.0, 2.0, 4.0);
            let placed = text.place(letter);
            let middle = Point {
                x: placed.x + placed.width / 2.0,
                y: placed.y + placed.height / 2.0,
            };
            assert_eq!(text.locate(middle), Point { x: 11.0, y: 7.0 });
        }
    }

    #[test]
    fn text_turned_up_starts_at_the_bottom() {
        let text = TurnedBox {
            turn: Turn::Up,
            line_length: 100.0,
            height: 40.0,
        };
        assert_eq!(
            text.place(Rectangle::new(0.0, 0.0, 10.0, 40.0)),
            Rectangle::new(0.0, 90.0, 40.0, 10.0)
        );
    }
}

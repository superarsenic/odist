use crate::error::PdfError;
use krilla::action::{Action, LinkAction};
use krilla::annotation::Target;
use krilla::destination::XyzDestination;
use krilla::geom::{Point, Rect};
use krilla::page::PageSettings;
use scribe_scene::{Bitmap, Frame, Rectangle};
use std::sync::Arc;

const LARGEST_SIDE: f64 = 14_400.0;
const ADDRESSES: [&str; 3] = ["https://", "http://", "mailto:"];
const NOT_ALLOWED_IN_ADDRESSES: &[u8] = b"\"<>\\^`{|}";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width: f64,
    pub height: f64,
}

#[derive(Clone)]
pub struct Photo {
    pub bitmap: Arc<Bitmap>,
    pub jpeg: Arc<dyn AsRef<[u8]> + Send + Sync>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub page: usize,
    pub points_from_top: f32,
}

impl Place {
    pub(crate) fn destination(self) -> XyzDestination {
        let from_top = if self.points_from_top.is_finite() {
            self.points_from_top.max(0.0)
        } else {
            0.0
        };
        XyzDestination::new(self.page, Point::from_xy(0.0, from_top))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkTarget {
    Address(String),
    Place(Place),
}

impl LinkTarget {
    pub(crate) fn target(&self) -> Option<Target> {
        match self {
            Self::Place(place) => Some(Target::Destination(place.destination().into())),
            Self::Address(address) => {
                let address = written_address(address)?;
                Some(Target::Action(Action::Link(LinkAction::new(address))))
            }
        }
    }
}

fn written_address(address: &str) -> Option<String> {
    let address = address.trim();
    let is_known = ADDRESSES.iter().any(|scheme| {
        address
            .get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    });
    is_known.then(|| {
        address
            .bytes()
            .map(|byte| {
                if byte.is_ascii_graphic() && !NOT_ALLOWED_IN_ADDRESSES.contains(&byte) {
                    char::from(byte).to_string()
                } else {
                    format!("%{byte:02X}")
                }
            })
            .collect()
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub areas: Vec<Rectangle>,
    pub target: LinkTarget,
}

#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub frame: &'a Frame,
    pub area: Rectangle,
    pub size: PageSize,
    pub photos: &'a [Photo],
    pub links: &'a [Link],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Sheet {
    area: Rectangle,
    points_per_unit: f32,
}

impl Page<'_> {
    pub(crate) fn settings(&self) -> Result<PageSettings, PdfError> {
        let PageSize { width, height } = self.size;
        let is_possible = |side: f64| side > 0.0 && side <= LARGEST_SIDE;
        let settings = PageSettings::from_wh(width as f32, height as f32);
        settings
            .filter(|_| is_possible(width) && is_possible(height) && self.area.width > 0.0)
            .ok_or_else(|| PdfError::PageSize {
                width: width.to_string(),
                height: height.to_string(),
            })
    }

    pub(crate) fn sheet(&self) -> Sheet {
        Sheet {
            area: self.area,
            points_per_unit: (self.size.width / f64::from(self.area.width)) as f32,
        }
    }
}

impl Sheet {
    pub(crate) fn length(&self, length: f32) -> f32 {
        length * self.points_per_unit
    }

    pub(crate) fn place(&self, point: scribe_scene::Point) -> Point {
        Point::from_xy(
            self.length(point.x - self.area.x),
            self.length(point.y - self.area.y),
        )
    }

    pub(crate) fn holds(&self, point: scribe_scene::Point) -> bool {
        (self.area.x..=self.area.right()).contains(&point.x)
            && (self.area.y..=self.area.bottom()).contains(&point.y)
    }

    pub(crate) fn rectangle(&self, area: Rectangle) -> Option<Rect> {
        let is_on_sheet = area.width > 0.0
            && area.height > 0.0
            && area.x < self.area.right()
            && area.right() > self.area.x
            && area.y < self.area.bottom()
            && area.bottom() > self.area.y;
        if !is_on_sheet {
            return None;
        }
        let corner = self.place(scribe_scene::Point {
            x: area.x,
            y: area.y,
        });
        let (width, height) = (self.length(area.width), self.length(area.height));
        Rect::from_xywh(corner.x, corner.y, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::written_address;

    #[test]
    fn only_addresses_of_the_web_and_of_mail_become_links() {
        for refused in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "a.html",
            "http",
            "",
        ] {
            assert_eq!(written_address(refused), None, "{refused}");
        }
        assert_eq!(
            written_address(" HTTPS://a.b/?q=1&r=%20#x ").as_deref(),
            Some("HTTPS://a.b/?q=1&r=%20#x")
        );
        assert_eq!(
            written_address("https://a.b/ä (1)\\").as_deref(),
            Some("https://a.b/%C3%A4%20(1)%5C")
        );
    }
}

use super::look::length;
use super::masters::{HEAD_STYLES, SEVERAL_PLACES, layout_name};
use super::{MIME_TYPE, Writer};
use crate::office::xml::{Attribute, Xml};
use crate::office::{WriteError, moment};
use odist_core::edit::{ChapterDetails, is_tracked};
use odist_core::{PageNumberFormat, StyleRef};

const VERSION: &str = "1.3";
const SHARE_OF_MARGIN: f64 = 0.5;
const LINE: f64 = 1.3;

fn part(tag: &str, content: impl FnOnce(&mut Xml)) -> Xml {
    let base = "urn:oasis:names:tc:opendocument:xmlns:";
    let of = |name: &str| format!("{base}{name}:1.0");
    let spaces = [
        ("xmlns:office", of("office")),
        ("xmlns:style", of("style")),
        ("xmlns:text", of("text")),
        ("xmlns:table", of("table")),
        ("xmlns:draw", of("drawing")),
        ("xmlns:fo", of("xsl-fo-compatible")),
        ("xmlns:svg", of("svg-compatible")),
        ("xmlns:meta", of("meta")),
        ("xmlns:xlink", "http://www.w3.org/1999/xlink".to_owned()),
        ("xmlns:dc", "http://purl.org/dc/elements/1.1/".to_owned()),
        (
            "xmlns:loext",
            "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0".to_owned(),
        ),
        ("office:version", VERSION.to_owned()),
    ];
    let spaces: Vec<Attribute> = spaces
        .iter()
        .map(|(name, value)| (*name, value as &dyn std::fmt::Display))
        .collect();
    Xml::document(tag, &spaces, content)
}

impl Writer<'_, '_> {
    fn write_page_layout(&self, xml: &mut Xml, name: &str, [has_header, has_footer]: [bool; 2]) {
        let setup = &self.book.setup;
        let geometry = &self.geometry;
        let margins = geometry.margins;
        let left_for = |margin: f64, is_here: bool| {
            if is_here {
                margin * SHARE_OF_MARGIN
            } else {
                margin
            }
        };
        let [width, height, left, right] =
            [geometry.width, geometry.height, margins.left, margins.right].map(length);
        let top = length(left_for(margins.top, has_header));
        let bottom = length(left_for(margins.bottom, has_footer));
        let format = match setup.page_number_format {
            PageNumberFormat::Arabic => "1",
            PageNumberFormat::LowerRoman => "i",
            PageNumberFormat::UpperRoman => "I",
        };
        let orientation = if setup.landscape {
            "landscape"
        } else {
            "portrait"
        };
        xml.within("style:page-layout", &[("style:name", &name)], |xml| {
            xml.leaf(
                "style:page-layout-properties",
                &[
                    ("fo:page-width", &width),
                    ("fo:page-height", &height),
                    ("style:print-orientation", &orientation),
                    ("fo:margin-top", &top),
                    ("fo:margin-right", &right),
                    ("fo:margin-bottom", &bottom),
                    ("fo:margin-left", &left),
                    ("style:num-format", &format),
                ],
            );
            let kinds = [
                (
                    has_header,
                    "style:header-style",
                    margins.top,
                    "fo:margin-bottom",
                ),
                (
                    has_footer,
                    "style:footer-style",
                    margins.bottom,
                    "fo:margin-top",
                ),
            ];
            for (is_here, tag, margin, space) in kinds {
                if !is_here {
                    continue;
                }
                let room = margin * SHARE_OF_MARGIN;
                let line = (self.body_size * LINE).min(room);
                xml.within(tag, &[], |xml| {
                    xml.leaf(
                        "style:header-footer-properties",
                        &[
                            ("fo:min-height", &length(line)),
                            (space, &length(room - line)),
                        ],
                    );
                });
            }
        });
    }

    fn write_head_styles(&self, xml: &mut Xml) {
        let parent = self.names.paragraph(StyleRef::Body).unwrap_or_default();
        for (name, side) in HEAD_STYLES {
            let attributes: [Attribute; 3] = [
                ("style:name", &name),
                ("style:family", &"paragraph"),
                ("style:parent-style-name", &parent),
            ];
            xml.within("style:style", &attributes, |xml| {
                let properties: [Attribute; 3] = [
                    ("fo:margin-top", &"0pt"),
                    ("fo:margin-bottom", &"0pt"),
                    ("fo:text-align", &side),
                ];
                xml.within("style:paragraph-properties", &properties, |xml| {
                    if name != SEVERAL_PLACES {
                        return;
                    }
                    let margins = self.geometry.margins;
                    let width = self.geometry.width - margins.left - margins.right;
                    xml.within("style:tab-stops", &[], |xml| {
                        for (kind, share) in [("center", 0.5), ("right", 1.0)] {
                            let place = length(width * share);
                            let attributes: [Attribute; 2] =
                                [("style:position", &place), ("style:type", &kind)];
                            xml.leaf("style:tab-stop", &attributes);
                        }
                    });
                });
            });
        }
    }

    fn styles_xml(&self) -> Xml {
        part("office:document-styles", |xml| {
            xml.within("office:styles", &[], |xml| self.write_styles(xml));
            xml.within("office:automatic-styles", &[], |xml| {
                for heads in self.masters.layouts() {
                    self.write_page_layout(xml, &layout_name(heads), heads);
                }
                self.write_head_styles(xml);
            });
            xml.within("office:master-styles", &[], |xml| self.masters.write(xml));
        })
    }

    fn meta_xml(&self) -> Xml {
        part("office:document-meta", |xml| {
            xml.within("office:meta", &[], |xml| {
                xml.within("dc:title", &[], |xml| xml.text(&self.book.shown_title()));
                let authors = self.book.authors();
                if !authors.is_empty() {
                    for tag in ["meta:initial-creator", "dc:creator"] {
                        xml.within(tag, &[], |xml| xml.text(&authors));
                    }
                }
                if let Some(created) = self.book.created_ms {
                    for tag in ["meta:creation-date", "dc:date"] {
                        xml.within(tag, &[], |xml| xml.text(&moment::text_of(created)));
                    }
                }
                if let Some(language) = self.book.language {
                    xml.within("dc:language", &[], |xml| xml.text(language));
                }
                let [only] = self.book.chapters else {
                    return;
                };
                for field in ChapterDetails::of(&only.document).own {
                    let attributes: [Attribute; 2] =
                        [("meta:name", &field.name), ("meta:value-type", &"string")];
                    xml.within("meta:user-defined", &attributes, |xml| {
                        xml.text(&field.value);
                    });
                }
            });
        })
    }

    pub fn finish(mut self, body: &Xml) -> Result<Vec<u8>, WriteError> {
        let mut chapters = self.book.chapters.iter();
        let tracks = chapters.any(|chapter| is_tracked(&chapter.document));
        let content = part("office:document-content", |xml| {
            xml.within("office:automatic-styles", &[], |xml| {
                xml.add(&self.automatic.styles);
            });
            xml.within("office:body", &[], |xml| {
                xml.within("office:text", &[], |xml| {
                    if tracks || !self.changes.is_empty() {
                        let attributes: [Attribute; 1] = [("text:track-changes", &tracks)];
                        xml.within("text:tracked-changes", &attributes, |xml| {
                            xml.add(&self.changes);
                        });
                    }
                    xml.add(body);
                    if body.is_empty() {
                        xml.leaf("text:p", &[]);
                    }
                });
            });
        });
        let space = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0";
        let manifest = Xml::document(
            "manifest:manifest",
            &[("xmlns:manifest", &space), ("manifest:version", &VERSION)],
            |xml| {
                let mut add = |path: &str, kind: &str| {
                    let attributes: [Attribute; 2] = [
                        ("manifest:full-path", &path),
                        ("manifest:media-type", &kind),
                    ];
                    xml.leaf("manifest:file-entry", &attributes);
                };
                add("/", MIME_TYPE);
                for name in ["content.xml", "styles.xml", "meta.xml"] {
                    add(name, "text/xml");
                }
                let mut files: Vec<&String> = self.media.values().flatten().collect();
                files.sort();
                for file in files {
                    let extension = file.rsplit('.').next().unwrap_or_default();
                    add(file, &format!("image/{extension}"));
                }
            },
        );
        let (styles, meta) = (self.styles_xml(), self.meta_xml());
        let package = &mut self.package;
        package.add_xml("content.xml", content)?;
        package.add_xml("styles.xml", styles)?;
        package.add_xml("meta.xml", meta)?;
        package.add_xml("META-INF/manifest.xml", manifest)?;
        self.package.finish()
    }
}

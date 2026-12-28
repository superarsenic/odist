use super::look::twentieths;
use super::{W, Word};
use crate::office::flow::Section;
use crate::office::xml::{Attribute, Xml};
use crate::office::{WriteError, moment};
use odist_core::edit::{ChapterDetails, is_tracked};
use odist_core::{PageNumberFormat, PageNumberPosition};
use std::collections::HashMap;

const MARKUP: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const RELATIONS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE_RELATIONS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CONTENT_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const DRAWING: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const W14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const W15: &str = "http://schemas.microsoft.com/office/word/2012/wordml";
const MAIN_TYPE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
const EXTENDED_COMMENTS: &str =
    "http://schemas.microsoft.com/office/2011/relationships/commentsExtended";
const DETAILS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/custom-properties";
const VALUES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes";
const DETAILS_ID: &str = "{D5CDD505-2E9C-101B-9397-08002B2CF9AE}";
const PAGE_RELATION: &str = "rIdPage";
const FIRST_DETAIL: usize = 2;
const WORD_2013: u32 = 15;
const SHARE_OF_MARGIN: f64 = 0.5;

#[derive(Default)]
pub struct Relations {
    entries: Vec<(&'static str, String, bool)>,
    known: HashMap<(&'static str, String), String>,
    page: Option<(&'static str, String)>,
}

impl Relations {
    pub fn link(&mut self, address: &str) -> String {
        self.add("hyperlink", address, true)
    }

    pub fn picture(&mut self, file: &str) -> String {
        self.add("image", file, false)
    }

    fn add(&mut self, kind: &'static str, target: &str, is_external: bool) -> String {
        let key = (kind, target.to_owned());
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        self.entries.push((kind, target.to_owned(), is_external));
        let id = format!("rId{}", self.entries.len());
        self.known.insert(key, id.clone());
        id
    }

    fn xml(&self) -> Xml {
        Xml::document("Relationships", &[("xmlns", &PACKAGE_RELATIONS)], |xml| {
            for (index, (kind, target, is_external)) in self.entries.iter().enumerate() {
                let id = format!("rId{}", index + 1);
                let kind = if kind.contains(':') {
                    (*kind).to_owned()
                } else {
                    format!("{RELATIONS}/{kind}")
                };
                let mut attributes: Vec<Attribute> =
                    vec![("Id", &id), ("Type", &kind), ("Target", target)];
                if *is_external {
                    attributes.push(("TargetMode", &"External"));
                }
                xml.leaf("Relationship", &attributes);
            }
            if let Some((kind, file)) = &self.page {
                let kind = format!("{RELATIONS}/{kind}");
                let attributes: [Attribute; 3] =
                    [("Id", &PAGE_RELATION), ("Type", &kind), ("Target", file)];
                xml.leaf("Relationship", &attributes);
            }
        })
    }
}

fn part(tag: &str, content: impl FnOnce(&mut Xml)) -> Xml {
    Xml::document(
        tag,
        &[
            ("xmlns:w", &W),
            ("xmlns:r", &RELATIONS),
            ("xmlns:wp", &DRAWING),
            ("xmlns:mc", &MARKUP),
            ("xmlns:w14", &W14),
            ("xmlns:w15", &W15),
            ("mc:Ignorable", &"w14 w15"),
        ],
        content,
    )
}

fn paragraph_mark(index: usize) -> String {
    format!("{:08X}", index + 1)
}

impl Word<'_, '_> {
    pub fn media_of(&mut self, chapter: usize, asset: &str) -> Option<String> {
        if let Some(known) = self.media.get(asset) {
            return known.clone();
        }
        let found = (self.find_asset)(chapter, asset);
        let extension = found.as_ref().and_then(|found| match &*found.media_type {
            "image/png" => Some("png"),
            "image/jpeg" => Some("jpeg"),
            "image/gif" => Some("gif"),
            _ => None,
        });
        let file = found.zip(extension).and_then(|(found, extension)| {
            let number = self.media.values().flatten().count() + 1;
            let file = format!("media/image{number}.{extension}");
            let written = self
                .package
                .add_as_it_is(&format!("word/{file}"), &found.bytes);
            match written {
                Ok(()) => Some(file),
                Err(problem) => {
                    self.problem.get_or_insert(problem);
                    None
                }
            }
        });
        self.media.insert(asset.to_owned(), file.clone());
        file
    }

    pub fn write_section(&self, xml: &mut Xml, section: Section) {
        let setup = &self.book.setup;
        let geometry = &self.geometry;
        let margins = geometry.margins;
        let has_number = section.is_first && setup.page_numbers;
        xml.within("w:sectPr", &[], |xml| {
            if has_number {
                let tag = if setup.page_number_position.is_at_the_top() {
                    "w:headerReference"
                } else {
                    "w:footerReference"
                };
                xml.leaf(tag, &[("w:type", &"default"), ("r:id", &PAGE_RELATION)]);
            }
            xml.within(&format!("w:{}Pr", self.note_name()), &[], |xml| {
                xml.leaf("w:numFmt", &[("w:val", &"decimal")]);
                if self.restarts_notes {
                    xml.leaf("w:numRestart", &[("w:val", &"eachSect")]);
                }
            });
            if !section.is_first {
                let kind = if section.starts_page {
                    "nextPage"
                } else {
                    "continuous"
                };
                xml.leaf("w:type", &[("w:val", &kind)]);
            }
            let size = [geometry.width, geometry.height].map(twentieths);
            let mut attributes: Vec<Attribute> = vec![("w:w", &size[0]), ("w:h", &size[1])];
            if setup.landscape {
                attributes.push(("w:orient", &"landscape"));
            }
            xml.leaf("w:pgSz", &attributes);
            let around = [margins.top, margins.right, margins.bottom, margins.left];
            let [top, right, bottom, left] = around.map(twentieths);
            let [header, footer] =
                [margins.top, margins.bottom].map(|margin| twentieths(margin * SHARE_OF_MARGIN));
            xml.leaf(
                "w:pgMar",
                &[
                    ("w:top", &top),
                    ("w:right", &right),
                    ("w:bottom", &bottom),
                    ("w:left", &left),
                    ("w:header", &header),
                    ("w:footer", &footer),
                    ("w:gutter", &0),
                ],
            );
            let format = match setup.page_number_format {
                PageNumberFormat::Arabic => "decimal",
                PageNumberFormat::LowerRoman => "lowerRoman",
                PageNumberFormat::UpperRoman => "upperRoman",
            };
            let mut attributes: Vec<Attribute> = vec![("w:fmt", &format)];
            if section.is_first && setup.first_page_number != 1 {
                attributes.push(("w:start", &setup.first_page_number));
            }
            xml.leaf("w:pgNumType", &attributes);
            let gap = twentieths(geometry.column_gap);
            xml.leaf("w:cols", &[("w:num", &section.columns), ("w:space", &gap)]);
            if !section.ends_chapter && self.book.chapters.len() > 1 {
                xml.leaf("w:noEndnote", &[]);
            }
            if has_number && !setup.number_first_page {
                xml.leaf("w:titlePg", &[]);
            }
        });
    }

    fn page_number_xml(&self) -> Xml {
        let position = self.book.setup.page_number_position;
        let place = match position {
            PageNumberPosition::TopLeft | PageNumberPosition::BottomLeft => "left",
            PageNumberPosition::TopCenter | PageNumberPosition::BottomCenter => "center",
            PageNumberPosition::TopRight | PageNumberPosition::BottomRight => "right",
        };
        let tag = if position.is_at_the_top() {
            "w:hdr"
        } else {
            "w:ftr"
        };
        part(tag, |xml| {
            xml.within("w:p", &[], |xml| {
                xml.within("w:pPr", &[], |xml| {
                    xml.leaf("w:spacing", &[("w:before", &0), ("w:after", &0)]);
                    xml.leaf("w:jc", &[("w:val", &place)]);
                });
                super::blocks::field_start(xml, " PAGE ");
                xml.within("w:r", &[], |xml| super::runs::write_text(xml, "1", false));
                super::blocks::field_character(xml, "end");
            });
        })
    }

    fn notes_xml(&self) -> Xml {
        let name = self.note_name();
        let tag = format!("w:{name}");
        part(&format!("w:{name}s"), |xml| {
            for (id, kind) in [(-1, "separator"), (0, "continuationSeparator")] {
                xml.within(&tag, &[("w:type", &kind), ("w:id", &id)], |xml| {
                    xml.within("w:p", &[], |xml| {
                        xml.within("w:pPr", &[], |xml| {
                            xml.leaf(
                                "w:spacing",
                                &[
                                    ("w:before", &0),
                                    ("w:after", &0),
                                    ("w:line", &240),
                                    ("w:lineRule", &"auto"),
                                ],
                            );
                        });
                        xml.within("w:r", &[], |xml| xml.leaf(&format!("w:{kind}"), &[]));
                    });
                });
            }
            xml.add(&self.notes);
        })
    }

    fn comments_xml(&self) -> Xml {
        part("w:comments", |xml| {
            for (id, remark) in self.comments.iter().enumerate() {
                let author = match remark.author.trim() {
                    "" => "Unknown",
                    author => author,
                };
                let initials: String = author
                    .split_whitespace()
                    .filter_map(|word| word.chars().next())
                    .collect();
                let date = moment::text_of(remark.created_ms);
                let attributes: [Attribute; 4] = [
                    ("w:id", &id),
                    ("w:author", &author),
                    ("w:date", &date),
                    ("w:initials", &initials),
                ];
                xml.within("w:comment", &attributes, |xml| {
                    let lines: Vec<&str> = remark.text.split('\n').collect();
                    for (index, line) in lines.iter().enumerate() {
                        let mark = paragraph_mark(id);
                        let mark: &[Attribute] = if index + 1 == lines.len() {
                            &[("w14:paraId", &mark)]
                        } else {
                            &[]
                        };
                        xml.within("w:p", mark, |xml| {
                            if index == 0 {
                                xml.within("w:r", &[], |xml| xml.leaf("w:annotationRef", &[]));
                            }
                            xml.within("w:r", &[], |xml| {
                                super::runs::write_text(xml, line, false);
                            });
                        });
                    }
                });
            }
        })
    }

    fn extended_comments_xml(&self) -> Xml {
        part("w15:commentsEx", |xml| {
            for (id, remark) in self.comments.iter().enumerate() {
                let (own, thread) = (paragraph_mark(id), paragraph_mark(remark.thread));
                let done = u8::from(remark.is_resolved);
                let mut attributes: Vec<Attribute> = vec![("w15:paraId", &own)];
                if remark.thread != id {
                    attributes.push(("w15:paraIdParent", &thread));
                }
                attributes.push(("w15:done", &done));
                xml.leaf("w15:commentEx", &attributes);
            }
        })
    }

    fn settings_xml(&self) -> Xml {
        let mut chapters = self.book.chapters.iter();
        let is_tracked = chapters.any(|chapter| is_tracked(&chapter.document));
        part("w:settings", |xml| {
            if is_tracked {
                xml.leaf("w:trackRevisions", &[]);
            }
            let name = self.note_name();
            xml.within(&format!("w:{name}Pr"), &[], |xml| {
                if name == "endnote" && self.book.chapters.len() > 1 {
                    xml.leaf("w:pos", &[("w:val", &"sectEnd")]);
                }
                xml.leaf("w:numFmt", &[("w:val", &"decimal")]);
                for id in [-1, 0] {
                    xml.leaf(&format!("w:{name}"), &[("w:id", &id)]);
                }
            });
            xml.within("w:compat", &[], |xml| {
                xml.leaf(
                    "w:compatSetting",
                    &[
                        ("w:name", &"compatibilityMode"),
                        ("w:uri", &"http://schemas.microsoft.com/office/word"),
                        ("w:val", &WORD_2013),
                    ],
                );
            });
        })
    }

    fn core_xml(&self) -> Xml {
        Xml::document(
            "cp:coreProperties",
            &[
                (
                    "xmlns:cp",
                    &"http://schemas.openxmlformats.org/package/2006/metadata/core-properties",
                ),
                ("xmlns:dc", &"http://purl.org/dc/elements/1.1/"),
                ("xmlns:dcterms", &"http://purl.org/dc/terms/"),
                ("xmlns:xsi", &"http://www.w3.org/2001/XMLSchema-instance"),
            ],
            |xml| {
                xml.within("dc:title", &[], |xml| xml.text(&self.book.shown_title()));
                let authors = self.book.authors();
                if !authors.is_empty() {
                    xml.within("dc:creator", &[], |xml| xml.text(&authors));
                }
                if let Some(created) = self.book.created_ms {
                    for tag in ["dcterms:created", "dcterms:modified"] {
                        xml.within(tag, &[("xsi:type", &"dcterms:W3CDTF")], |xml| {
                            xml.text(&moment::text_of(created));
                        });
                    }
                }
            },
        )
    }

    fn own_details_xml(&self) -> Option<Xml> {
        let [only] = self.book.chapters else {
            return None;
        };
        let own = ChapterDetails::of(&only.document).own;
        (!own.is_empty()).then(|| {
            let spaces: [Attribute; 2] = [("xmlns", &DETAILS), ("xmlns:vt", &VALUES)];
            Xml::document("Properties", &spaces, |xml| {
                for (index, field) in own.iter().enumerate() {
                    let id = index + FIRST_DETAIL;
                    let attributes: [Attribute; 3] =
                        [("fmtid", &DETAILS_ID), ("pid", &id), ("name", &field.name)];
                    xml.within("property", &attributes, |xml| {
                        xml.within("vt:lpwstr", &[], |xml| xml.text(&field.value));
                    });
                }
            })
        })
    }

    pub fn finish(mut self, body: &Xml) -> Result<Vec<u8>, WriteError> {
        let document = part("w:document", |xml| {
            xml.within("w:body", &[], |xml| xml.add(body));
        });
        let numbering = self.numbering.xml(W, self.body_size);
        let styles = self.names.xml(self.book.sheet, self.book.language);
        let mut parts: Vec<(&'static str, &str, String, Xml)> = vec![
            ("styles", "styles", "styles.xml".into(), styles),
            ("numbering", "numbering", "numbering.xml".into(), numbering),
            (
                "settings",
                "settings",
                "settings.xml".into(),
                self.settings_xml(),
            ),
        ];
        let notes = if self.note_name() == "endnote" {
            "endnotes"
        } else {
            "footnotes"
        };
        parts.push((notes, notes, format!("{notes}.xml"), self.notes_xml()));
        if !self.comments.is_empty() {
            let comments = self.comments_xml();
            parts.push(("comments", "comments", "comments.xml".into(), comments));
            parts.push((
                EXTENDED_COMMENTS,
                "commentsExtended",
                "commentsExtended.xml".into(),
                self.extended_comments_xml(),
            ));
        }
        let setup = &self.book.setup;
        let page = setup.page_numbers.then(|| {
            let kind = if setup.page_number_position.is_at_the_top() {
                "header"
            } else {
                "footer"
            };
            (kind, format!("{kind}1.xml"), self.page_number_xml())
        });
        let own_details = self.own_details_xml();
        let core = self.core_xml();
        let package = &mut self.package;
        let types = Xml::document("Types", &[("xmlns", &CONTENT_TYPES)], |xml| {
            for (extension, kind) in [
                (
                    "rels",
                    "application/vnd.openxmlformats-package.relationships+xml",
                ),
                ("xml", "application/xml"),
                ("png", "image/png"),
                ("jpeg", "image/jpeg"),
                ("gif", "image/gif"),
            ] {
                xml.leaf(
                    "Default",
                    &[("Extension", &extension), ("ContentType", &kind)],
                );
            }
            let mut add = |name: &str, kind: &str| {
                xml.leaf("Override", &[("PartName", &name), ("ContentType", &kind)]);
            };
            add(
                "/word/document.xml",
                &format!("{MAIN_TYPE}.document.main+xml"),
            );
            for (_, kind, file, _) in &parts {
                add(&format!("/word/{file}"), &format!("{MAIN_TYPE}.{kind}+xml"));
            }
            if let Some((kind, file, _)) = &page {
                add(&format!("/word/{file}"), &format!("{MAIN_TYPE}.{kind}+xml"));
            }
            add(
                "/docProps/core.xml",
                "application/vnd.openxmlformats-package.core-properties+xml",
            );
            if own_details.is_some() {
                add(
                    "/docProps/custom.xml",
                    "application/vnd.openxmlformats-officedocument.custom-properties+xml",
                );
            }
        });
        package.add_xml("[Content_Types].xml", types)?;
        let mut whole = Relations::default();
        whole.add("officeDocument", "word/document.xml", false);
        whole.add(
            "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
            "docProps/core.xml",
            false,
        );
        if own_details.is_some() {
            whole.add("custom-properties", "docProps/custom.xml", false);
        }
        package.add_xml("_rels/.rels", whole.xml())?;
        package.add_xml("word/document.xml", document)?;
        let mut links = self.body_links;
        for (relation, _, file, xml) in parts {
            links.add(relation, &file, false);
            package.add_xml(&format!("word/{file}"), xml)?;
        }
        if let Some((kind, file, xml)) = page {
            links.page = Some((kind, file.clone()));
            package.add_xml(&format!("word/{file}"), xml)?;
        }
        package.add_xml("word/_rels/document.xml.rels", links.xml())?;
        if !self.note_links.entries.is_empty() {
            let file = format!("word/_rels/{notes}.xml.rels");
            package.add_xml(&file, self.note_links.xml())?;
        }
        package.add_xml("docProps/core.xml", core)?;
        if let Some(details) = own_details {
            package.add_xml("docProps/custom.xml", details)?;
        }
        self.package.finish()
    }
}

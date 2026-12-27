use super::notice::Refusal;
use super::page::Page;
use super::view::EditorView;
use odist_commands::Condition;
use odist_core::edit;
use odist_core::{
    BlockPicture, Document, Id, NodeKind, Picture, Position, Selection, TextPicture, Transaction,
};

const STEP_OF_WIDTH: u16 = 10;
const STEP_OF_HEIGHT: u16 = 25;
const HALF: u16 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageForm {
    OnItsOwnLine,
    InText,
}

impl ImageForm {
    pub const fn step(self) -> u16 {
        match self {
            Self::OnItsOwnLine => STEP_OF_WIDTH,
            Self::InText => STEP_OF_HEIGHT,
        }
    }

    pub const fn percents(self) -> (u16, u16) {
        match self {
            Self::OnItsOwnLine => (BlockPicture::SMALLEST_WIDTH, BlockPicture::FULL_WIDTH),
            Self::InText => (TextPicture::SMALLEST_HEIGHT, TextPicture::LARGEST_HEIGHT),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureValues {
    pub place: Position,
    pub form: ImageForm,
    pub percent: f64,
    revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageCommand {
    Insert(ImageForm),
    AddCaption,
    Describe,
    Grow(i8),
    Width(Option<u16>),
    AsHighAsText,
    Center,
    Move,
}

const COMMANDS: [(&str, ImageCommand); 12] = [
    ("insert", ImageCommand::Insert(ImageForm::OnItsOwnLine)),
    ("insertInText", ImageCommand::Insert(ImageForm::InText)),
    ("caption", ImageCommand::AddCaption),
    ("describe", ImageCommand::Describe),
    ("wider", ImageCommand::Grow(1)),
    ("narrower", ImageCommand::Grow(-1)),
    ("half", ImageCommand::Width(Some(HALF))),
    ("full", ImageCommand::Width(Some(BlockPicture::FULL_WIDTH))),
    ("original", ImageCommand::Width(None)),
    ("textHigh", ImageCommand::AsHighAsText),
    ("centered", ImageCommand::Center),
    ("move", ImageCommand::Move),
];

impl ImageCommand {
    pub fn called(id: &str) -> Option<Self> {
        let name = id.strip_prefix("editor.image.")?;
        let mut commands = COMMANDS.iter();
        commands
            .find(|(known, _)| *known == name)
            .map(|(_, command)| *command)
    }
}

#[derive(Clone, Debug)]
enum Stored {
    Block(Id, BlockPicture),
    InText(Position, TextPicture),
}

impl Stored {
    fn at(document: &Document, place: Position) -> Option<Self> {
        let node = document.node(place.node)?;
        if node.kind == NodeKind::Image {
            return Some(Self::Block(node.id, BlockPicture::of(node)?));
        }
        Some(Self::InText(place, node.picture_in_text(place.offset)?))
    }

    fn form(&self) -> ImageForm {
        match self {
            Self::Block(..) => ImageForm::OnItsOwnLine,
            Self::InText(..) => ImageForm::InText,
        }
    }

    fn picture(&self) -> &Picture {
        match self {
            Self::Block(_, stored) => &stored.picture,
            Self::InText(_, stored) => &stored.picture,
        }
    }

    fn picture_mut(&mut self) -> &mut Picture {
        match self {
            Self::Block(_, stored) => &mut stored.picture,
            Self::InText(_, stored) => &mut stored.picture,
        }
    }

    fn resize(&mut self, percent: f32) {
        let percent = percent.round() as u16;
        match self {
            Self::Block(_, stored) => {
                let possible =
                    percent.clamp(BlockPicture::SMALLEST_WIDTH, BlockPicture::FULL_WIDTH);
                stored.width_percent = Some(possible);
            }
            Self::InText(_, stored) => {
                stored.height_percent =
                    percent.clamp(TextPicture::SMALLEST_HEIGHT, TextPicture::LARGEST_HEIGHT);
            }
        }
    }

    fn set(&self, document: &Document, selection: Selection) -> Transaction {
        match self {
            Self::Block(id, stored) => edit::set_picture(document, selection, *id, stored),
            Self::InText(place, stored) => {
                edit::set_picture_in_text(document, selection, *place, stored)
            }
        }
    }
}

pub fn resized(
    document: &Document,
    selection: Selection,
    place: Position,
    percent: f32,
) -> Transaction {
    let Some(mut stored) = Stored::at(document, place) else {
        return Transaction::new(Vec::new());
    };
    stored.resize(percent);
    stored.set(document, selection)
}

impl EditorView {
    pub fn picture_values(&mut self) -> Option<PictureValues> {
        self.page_mut().picture_values()
    }
}

impl Page {
    pub fn chosen_picture(&self) -> Option<Position> {
        let (document, selection) = (self.document(), self.selection());
        let own_line = edit::picture_at(document, selection).map(|id| Position::new(id, 0));
        own_line.or_else(|| edit::picture_in_text_at(document, selection))
    }

    pub(super) fn meets_on_image(&self, condition: Condition) -> bool {
        let (document, selection) = (self.document(), self.selection());
        match condition {
            Condition::OnBlockImage => edit::picture_at(document, selection).is_some(),
            Condition::OnInlineImage => edit::picture_in_text_at(document, selection).is_some(),
            Condition::OnImage => self.chosen_picture().is_some(),
            _ => false,
        }
    }

    pub fn is_on_on_image(&self, command: ImageCommand) -> bool {
        let stored = || Stored::at(self.document(), self.chosen_picture()?);
        command == ImageCommand::Center
            && matches!(stored(), Some(Stored::InText(_, stored)) if stored.is_centered)
    }

    pub(super) fn run_on_image(&mut self, command: ImageCommand) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let styles = self.shared_styles();
        let edit = match command {
            ImageCommand::Insert(_) | ImageCommand::Describe => return Ok(()),
            ImageCommand::AddCaption => edit::add_picture_caption(document, selection),
            ImageCommand::Grow(steps) => return self.grow_picture(steps),
            ImageCommand::Move if edit::picture_at(document, selection).is_some() => {
                edit::move_picture_into_text(document, selection)
            }
            ImageCommand::Move => {
                let is_followed_by_body = |style| styles.is_followed_by_body(style);
                edit::move_picture_onto_own_line(document, selection, &is_followed_by_body)
            }
            ImageCommand::Width(_) | ImageCommand::AsHighAsText | ImageCommand::Center => {
                let place = self.chosen_picture();
                let Some(mut stored) = place.and_then(|place| Stored::at(document, place)) else {
                    return Ok(());
                };
                match (&mut stored, command) {
                    (Stored::Block(_, stored), ImageCommand::Width(width)) => {
                        stored.width_percent = width;
                    }
                    (Stored::InText(_, stored), ImageCommand::AsHighAsText) => {
                        stored.height_percent = TextPicture::AS_HIGH_AS_TEXT;
                    }
                    (Stored::InText(_, stored), ImageCommand::Center) => {
                        stored.is_centered = !stored.is_centered;
                    }
                    _ => return Ok(()),
                }
                stored.set(document, selection)
            }
        };
        self.commit(edit)
    }

    fn grow_picture(&mut self, steps: i8) -> Result<(), Refusal> {
        let Some(place) = self.chosen_picture() else {
            return Ok(());
        };
        let Some(stored) = Stored::at(self.document(), place) else {
            return Ok(());
        };
        let Some(current) = self.percent_of(place, &stored) else {
            return Ok(());
        };
        let wanted = current + f32::from(steps) * f32::from(stored.form().step());
        self.commit(resized(self.document(), self.selection(), place, wanted))
    }

    fn percent_of(&mut self, place: Position, stored: &Stored) -> Option<f32> {
        match stored {
            Stored::Block(..) => self.layout_mut().picture_percent(place).map(f32::round),
            Stored::InText(_, stored) => Some(f32::from(stored.height_percent)),
        }
    }

    fn picture_values(&mut self) -> Option<PictureValues> {
        let place = self.chosen_picture()?;
        let stored = Stored::at(self.document(), place)?;
        let form = stored.form();
        let percent = self.percent_of(place, &stored);
        Some(PictureValues {
            place,
            form,
            percent: f64::from(percent.unwrap_or_else(|| f32::from(form.percents().1))),
            revision: self.revision(),
        })
    }

    pub fn resize_picture(&mut self, percent: f64) -> Result<(), Refusal> {
        let Some(place) = self.chosen_picture() else {
            return Ok(());
        };
        let wanted = percent as f32;
        self.commit(resized(self.document(), self.selection(), place, wanted))
    }

    pub fn description_of(&self, place: Position) -> Option<String> {
        let stored = Stored::at(self.document(), place)?;
        Some(stored.picture().description.clone())
    }

    pub(super) fn describe_picture(
        &mut self,
        place: Position,
        description: &str,
    ) -> Result<(), Refusal> {
        let Some(mut stored) = Stored::at(self.document(), place) else {
            return Ok(());
        };
        description
            .trim()
            .clone_into(&mut stored.picture_mut().description);
        let edit = stored.set(self.document(), self.selection());
        if edit.is_empty() {
            return Ok(());
        }
        self.commit_in_place(edit)
    }

    pub fn insert_pictures(
        &mut self,
        pictures: Vec<Picture>,
        form: ImageForm,
    ) -> Result<(), Refusal> {
        let (document, selection) = (self.document(), self.selection());
        let pictures = pictures.into_iter();
        let edit = match form {
            ImageForm::OnItsOwnLine => {
                let pictures: Vec<_> = pictures.map(BlockPicture::new).collect();
                edit::insert_pictures(document, selection, &pictures, &|style| {
                    self.styles().is_followed_by_body(style)
                })
            }
            ImageForm::InText => {
                let pictures: Vec<_> = pictures.map(TextPicture::new).collect();
                let marks = self.typing_marks();
                edit::insert_pictures_in_text(document, selection, &pictures, &marks)
            }
        };
        self.commit(edit)
    }
}

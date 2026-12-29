use odist_layout::PictureState;
use std::sync::Arc;

const MOST_MEMORY_KEPT: usize = 256 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureWanted(pub Arc<str>);

#[derive(Clone, Default)]
pub struct Pictures {
    known: Vec<(Arc<str>, PictureState)>,
    asked_too_early: Vec<Arc<str>>,
}

fn size_of(picture: &PictureState) -> usize {
    match picture {
        PictureState::Ready(bitmap) => bitmap.rgba.len(),
        PictureState::Loading | PictureState::Missing => 0,
    }
}

impl Pictures {
    pub fn start_loading(&mut self, visible: Vec<Arc<str>>) -> Vec<Arc<str>> {
        let mut wanted = Vec::new();
        for asset in visible.into_iter().rev() {
            let place = self.known.iter().position(|(known, _)| *known == asset);
            let entry = match place {
                Some(place) => self.known.remove(place),
                None => {
                    wanted.push(asset.clone());
                    (asset, PictureState::Loading)
                }
            };
            self.known.insert(0, entry);
        }
        wanted
    }

    pub fn state_of(&self, asset: &str) -> PictureState {
        let found = self.known.iter().find(|(known, _)| **known == *asset);
        found
            .map(|(_, picture)| picture.clone())
            .unwrap_or_default()
    }

    pub fn ready(&self) -> usize {
        let pictures = self.known.iter().map(|(_, picture)| picture);
        pictures
            .filter(|picture| matches!(picture, PictureState::Ready(_)))
            .count()
    }

    pub fn set(&mut self, asset: &str, picture: PictureState) {
        let early = self
            .asked_too_early
            .iter()
            .position(|early| **early == *asset);
        if let Some(early) = early {
            self.asked_too_early.swap_remove(early);
            if matches!(picture, PictureState::Missing) {
                self.known.retain(|(known, _)| **known != *asset);
                return;
            }
        }
        if let Some(entry) = self.known.iter_mut().find(|(known, _)| **known == *asset) {
            entry.1 = picture;
        }
        let mut kept = 0;
        let mut is_first = true;
        self.known.retain(|(_, picture)| {
            kept += size_of(picture);
            std::mem::take(&mut is_first) || kept <= MOST_MEMORY_KEPT || size_of(picture) == 0
        });
    }

    pub fn forget_missing(&mut self) {
        self.known
            .retain(|(_, picture)| !matches!(picture, PictureState::Missing));
        let loading = self.known.iter();
        let loading = loading.filter(|(_, picture)| matches!(picture, PictureState::Loading));
        self.asked_too_early = loading.map(|(asset, _)| Arc::clone(asset)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use odist_scene::Bitmap;

    fn picture(megabytes: usize) -> PictureState {
        PictureState::Ready(Arc::new(Bitmap {
            width: 1,
            height: 1,
            rgba: vec![0; megabytes << 20],
        }))
    }

    fn is_ready(pictures: &Pictures, asset: &str) -> bool {
        matches!(pictures.state_of(asset), PictureState::Ready(_))
    }

    #[test]
    fn a_picture_is_asked_for_once_and_again_when_it_was_missing() {
        let mut pictures = Pictures::default();
        let visible = || vec![Arc::from("a"), Arc::from("b")];
        assert_eq!(pictures.start_loading(visible()).len(), 2);
        assert!(pictures.start_loading(visible()).is_empty());
        pictures.set("a", PictureState::Missing);
        assert!(matches!(pictures.state_of("a"), PictureState::Missing));
        assert!(pictures.start_loading(visible()).is_empty());
        pictures.forget_missing();
        assert_eq!(pictures.start_loading(visible()), [Arc::from("a")]);
    }

    #[test]
    fn a_picture_that_arrives_during_the_search_for_it_is_asked_for_again() {
        let mut pictures = Pictures::default();
        let visible = || vec![Arc::from("a")];
        assert_eq!(pictures.start_loading(visible()).len(), 1);
        pictures.forget_missing();
        assert!(pictures.start_loading(visible()).is_empty());
        pictures.set("a", PictureState::Missing);
        assert_eq!(pictures.start_loading(visible()), [Arc::from("a")]);
        pictures.set("a", PictureState::Missing);
        assert!(pictures.start_loading(visible()).is_empty());
        pictures.forget_missing();
        assert_eq!(pictures.start_loading(visible()).len(), 1);
        pictures.forget_missing();
        pictures.set("a", picture(1));
        assert!(is_ready(&pictures, "a"));
        pictures.set("a", PictureState::Missing);
        assert!(pictures.start_loading(visible()).is_empty());
    }

    #[test]
    fn pictures_that_left_the_screen_long_ago_give_their_memory_back() {
        let mut pictures = Pictures::default();
        for asset in ["a", "b", "c"] {
            pictures.start_loading(vec![asset.into()]);
            pictures.set(asset, picture(100));
        }
        assert!(!is_ready(&pictures, "a"));
        assert!(is_ready(&pictures, "b") && is_ready(&pictures, "c"));
        assert_eq!(pictures.start_loading(vec!["a".into()]), [Arc::from("a")]);
    }
}

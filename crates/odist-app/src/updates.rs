use gpui::{App, Global};
use odist_update::{
    Installation, Offer, Restarted, Source, UpdateError, VerifyingKey, Version, confirm_start,
    this_system,
};
use std::io;
use std::ops::ControlFlow;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_PAGE: &str = "https://github.com/superarsenic/odist/releases";
pub const WEBSITE: &str = "https://superarsenic.github.io/odist/";

const REPOSITORY: &str = "superarsenic/odist";
const RELEASE_KEY: [u8; 32] = [
    191, 216, 234, 78, 162, 205, 168, 42, 212, 205, 211, 8, 70, 90, 170, 116, 202, 234, 250, 187,
    25, 129, 106, 112, 36, 24, 218, 183, 104, 58, 99, 217,
];
const PATIENCE: Duration = Duration::from_secs(60);

pub type Progress<'a> = &'a mut dyn FnMut(u64) -> ControlFlow<()>;

pub trait Updates: Send + Sync {
    fn look(&self) -> Result<Option<Offer>, UpdateError>;
    fn fetch(&self, offer: &Offer, progress: Progress) -> Result<(), UpdateError>;
    fn restart(&self, open: Option<&Path>) -> Result<Restarted, UpdateError>;
    fn confirm_start(&self) -> io::Result<()>;
    fn tidy(&self) -> io::Result<()>;
}

#[derive(Clone)]
struct Chosen(Arc<dyn Updates>);

impl Global for Chosen {}

pub fn use_updates(updates: impl Updates + 'static, cx: &mut App) {
    cx.set_global(Chosen(Arc::new(updates)));
}

pub fn updates(cx: &App) -> Option<Arc<dyn Updates>> {
    cx.try_global::<Chosen>().map(|chosen| chosen.0.clone())
}

pub struct UpdatesOfThisProgram(Installation);

impl UpdatesOfThisProgram {
    pub fn find() -> io::Result<Self> {
        Installation::of_this_program().map(Self)
    }
}

impl Updates for UpdatesOfThisProgram {
    fn look(&self) -> Result<Option<Offer>, UpdateError> {
        let trusted = VerifyingKey::from_bytes(&RELEASE_KEY).map_err(|_| UpdateError::NotSigned)?;
        let running: Version = VERSION.parse().map_err(|_| UpdateError::Unreadable)?;
        Source::on_github(REPOSITORY).newer_than(&running, &this_system(), &trusted)
    }

    fn fetch(&self, offer: &Offer, progress: Progress) -> Result<(), UpdateError> {
        self.0
            .fetch(&Source::on_github(REPOSITORY), offer, progress)
    }

    fn restart(&self, open: Option<&Path>) -> Result<Restarted, UpdateError> {
        let arguments: Vec<_> = open.into_iter().map(|path| path.into()).collect();
        self.0.restart(&arguments, PATIENCE)
    }

    fn confirm_start(&self) -> io::Result<()> {
        confirm_start()
    }

    fn tidy(&self) -> io::Result<()> {
        self.0.tidy()
    }
}

pub fn in_plain_words(error: &UpdateError) -> String {
    match error {
        UpdateError::NoRelease => "There is no released version yet.".into(),
        UpdateError::NoProgram => "The new version isn't made for this system.".into(),
        UpdateError::Network(_) => {
            "GitHub can't be reached. Check the connection to the internet and try again.".into()
        }
        UpdateError::Refused => "GitHub doesn't answer at the moment. Try again later.".into(),
        UpdateError::Download(_) | UpdateError::Stopped => {
            "The download broke off. Try again.".into()
        }
        UpdateError::NotSigned | UpdateError::Changed | UpdateError::Unreadable => {
            "The new version isn't as it was released, so it was not installed.".into()
        }
        UpdateError::File(error) => {
            format!("Odist can't replace itself in its folder: {error}.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_and_the_version_of_this_program_are_usable() {
        assert!(VerifyingKey::from_bytes(&RELEASE_KEY).is_ok());
        assert!(VERSION.parse::<Version>().is_ok());
        assert!(RELEASES_PAGE.contains(REPOSITORY));
    }
}

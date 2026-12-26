use super::main_window::MainWindow;
use crate::files::Chapter;
use gpui::{Context, WeakEntity};
use scribe_core::{Document, Transaction};
use scribe_interchange::{Asset, Assets, assets_placed_by, assets_used_by};
use std::collections::BTreeMap;

struct Carried {
    from: Option<WeakEntity<Chapter>>,
    asset: Option<Asset>,
    wanted_in: Vec<WeakEntity<Chapter>>,
}

#[derive(Default)]
pub struct CarriedPictures(BTreeMap<String, Carried>);

pub fn pictures_in<'a>(fragments: impl Iterator<Item = &'a Document>) -> Vec<String> {
    let used = fragments.flat_map(assets_used_by);
    used.map(str::to_owned).collect()
}

impl MainWindow {
    pub(super) fn carry_pictures(&mut self, held: &[String], cx: &mut Context<Self>) {
        self.carried
            .0
            .retain(|id, carried| held.contains(id) || !carried.wanted_in.is_empty());
        let Some(chapter) = self.project().read(cx).current().cloned() else {
            return;
        };
        for id in held {
            if self.carried.0.contains_key(id) {
                continue;
            }
            let carried = Carried {
                from: Some(chapter.downgrade()),
                asset: None,
                wanted_in: Vec::new(),
            };
            self.carried.0.insert(id.clone(), carried);
            let reading = chapter.read(cx).read_picture(id, cx);
            let id = id.clone();
            cx.spawn(async move |main, cx| {
                let asset = reading.await;
                let _ = main.update(cx, |main, cx| main.picture_was_read(&id, asset, cx));
            })
            .detach();
        }
    }

    pub(super) fn hold_pictures(&mut self, assets: Assets) {
        for (id, asset) in assets {
            self.carried.0.entry(id).or_insert_with(|| Carried {
                from: None,
                asset: Some(asset),
                wanted_in: Vec::new(),
            });
        }
    }

    fn picture_was_read(&mut self, id: &str, asset: Option<Asset>, cx: &mut Context<Self>) {
        let Some(mut carried) = self.carried.0.remove(id) else {
            return;
        };
        for chapter in carried.wanted_in.drain(..) {
            let _ = chapter.update(cx, |chapter, cx| {
                chapter.receive_picture(id, asset.as_ref(), cx);
            });
        }
        if asset.is_some() {
            carried.asset = asset;
            self.carried.0.insert(id.to_owned(), carried);
        }
    }

    pub(super) fn bring_pictures(&mut self, edit: &Transaction, cx: &mut Context<Self>) {
        if self.carried.0.is_empty() {
            return;
        }
        let Some(chapter) = self.project().read(cx).current().cloned() else {
            return;
        };
        for id in assets_placed_by(edit) {
            let Some(carried) = self.carried.0.get_mut(id) else {
                continue;
            };
            if carried.from == Some(chapter.downgrade()) {
                continue;
            }
            match &carried.asset {
                Some(asset) => {
                    chapter.update(cx, |chapter, cx| chapter.bring_picture(id, asset, cx));
                }
                None => {
                    carried.wanted_in.push(chapter.downgrade());
                    chapter.update(cx, |chapter, _| chapter.expect_picture());
                }
            }
        }
    }
}

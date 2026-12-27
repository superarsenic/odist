use super::fields::{Choices, named_choices, show_choice};
use gpui::{Context, Entity, Subscription, Window};
use gpui_component::select::{SelectEvent, SelectState};

pub struct StyleOffer<T> {
    styles: Vec<T>,
    names: Vec<String>,
    pub select: Entity<SelectState<Choices>>,
    _change: Subscription,
}

impl<T: Copy + PartialEq> StyleOffer<T> {
    pub fn following<F: 'static>(
        former: Option<Self>,
        (styles, names): (Vec<T>, Vec<String>),
        current: T,
        choose: fn(&mut F, usize, &mut Window, &mut Context<F>),
        window: &mut Window,
        cx: &mut Context<F>,
    ) -> Self {
        let chosen = styles.iter().position(|style| *style == current);
        let chosen = chosen.unwrap_or(0);
        let is_known = |former: &Self| former.styles == styles && former.names == names;
        if let Some(former) = former.filter(is_known) {
            show_choice(&former.select, chosen, window, cx);
            return former;
        }
        let select = named_choices(names.clone(), chosen, window, cx);
        let change = cx.subscribe_in(&select, window, move |form, _, event, window, cx| {
            if let SelectEvent::Confirm(Some(index)) = event {
                choose(form, *index, window, cx);
            }
        });
        Self {
            styles,
            names,
            select,
            _change: change,
        }
    }

    pub fn style(&self, index: usize) -> Option<T> {
        self.styles.get(index).copied()
    }
}

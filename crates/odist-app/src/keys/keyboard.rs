use super::Keys;
use gpui::{App, AppContext, Context, Entity, Subscription, Task, WeakEntity, Window};
use odist_commands::{
    Command, Condition, Focus, Key, KeyInput, KeyPress, LocalCommand, Modifiers, Named, Outcome,
    Place,
};
use std::sync::Arc;
use std::time::Duration;

pub const TIME_FOR_NEXT_KEY: Duration = Duration::from_secs(1);

pub trait CommandHost: Sized + 'static {
    fn key_focus(&self, window: &Window, cx: &App) -> Focus;
    fn can_run(&self, command: &Command, cx: &App) -> bool;
    fn run_command(
        &mut self,
        command: &'static Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    );

    fn run_own_command(&mut self, _: &str, _: &mut Window, _: &mut Context<Self>) -> bool {
        false
    }

    fn note_command(&mut self, _: &str) {}

    fn press_in_vim(&mut self, _: &KeyPress, _: &mut Window, _: &mut Context<Self>) -> bool {
        false
    }
}

pub struct Keyboard<H> {
    host: WeakEntity<H>,
    input: KeyInput,
    waiting: Option<Task<()>>,
    _keys: Subscription,
}

impl<H: CommandHost> Keyboard<H> {
    pub fn listen(host: &Entity<H>, window: &Window, cx: &mut App) -> Entity<Self> {
        let host = host.downgrade();
        let own_window = window.window_handle();
        cx.new(|cx: &mut Context<Self>| {
            let keyboard = cx.weak_entity();
            let keys = cx.intercept_keystrokes(move |event, window, cx| {
                if window.window_handle() != own_window {
                    return;
                }
                let press = cx.global::<Keys>().press_of(event, window);
                let is_taken = press.is_some_and(|press| {
                    keyboard
                        .update(cx, |keyboard, cx| keyboard.press(&press, window, cx))
                        .unwrap_or(false)
                });
                if is_taken {
                    cx.stop_propagation();
                }
            });
            Self {
                host,
                input: KeyInput::default(),
                waiting: None,
                _keys: keys,
            }
        })
    }

    fn press(&mut self, press: &KeyPress, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(host) = self.host.upgrade() else {
            return false;
        };
        let focus = host.read(cx).key_focus(window, cx);
        let keymap = Arc::clone(&cx.global::<Keys>().keymap);
        let mut vim =
            |press: &KeyPress| host.update(cx, |host, cx| host.press_in_vim(press, window, cx));
        let outcome = self.input.press(&keymap, focus, press, Some(&mut vim));
        self.wait_for_next_key(window, cx);
        match outcome {
            Outcome::Unused if focus == Focus::Document => {
                LocalCommand::pressed(Place::Text, press).any(|command| {
                    let has_run = run_if_possible(&host, command, window, cx);
                    if has_run && !is_noted_as_text(press) {
                        host.update(cx, |host, _| host.note_command(command.id));
                    }
                    has_run || command.needs == Condition::CanType
                })
            }
            Outcome::Unused => false,
            Outcome::Taken | Outcome::Waiting => true,
            Outcome::Run(commands) => {
                run_first_possible(&host, &commands, window, cx);
                true
            }
            Outcome::RunAndPressAgain(commands) => {
                run_first_possible(&host, &commands, window, cx);
                self.press(press, window, cx)
            }
        }
    }

    fn wait_for_next_key(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.waiting = self.input.is_waiting().then(|| {
            cx.spawn_in(window, async move |keyboard, cx| {
                cx.background_executor().timer(TIME_FOR_NEXT_KEY).await;
                let _ = keyboard.update_in(cx, Self::end_waiting);
            })
        });
    }

    fn end_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let outcome = self.input.time_is_up(&cx.global::<Keys>().keymap);
        if let (Outcome::Run(commands), Some(host)) = (outcome, self.host.upgrade()) {
            run_first_possible(&host, &commands, window, cx);
        }
    }
}

fn is_noted_as_text(press: &KeyPress) -> bool {
    press.modifiers.without_shift() == Modifiers::NONE
        && matches!(press.key, Key::Named(Named::Enter | Named::Backspace))
}

fn run_first_possible<H: CommandHost>(
    host: &Entity<H>,
    commands: &[String],
    window: &mut Window,
    cx: &mut App,
) {
    for id in commands {
        let has_run = match Command::find(id) {
            Some(command) => run_if_possible(host, command, window, cx),
            None => host.update(cx, |host, cx| host.run_own_command(id, window, cx)),
        };
        if has_run {
            host.update(cx, |host, _| host.note_command(id));
            return;
        }
    }
}

fn run_if_possible<H: CommandHost>(
    host: &Entity<H>,
    command: &'static Command,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let is_possible = host.read(cx).can_run(command, cx);
    if is_possible {
        host.update(cx, |host, cx| host.run_command(command, window, cx));
    }
    is_possible
}

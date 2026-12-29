use super::computer::Computer;
use super::mailbox::Sender;
use odist_workspace::{ComputerSettings, PreferencesNotice};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const LONGEST_WAIT_FOR_READERS: Duration = Duration::from_secs(10);
const PAUSE: Duration = Duration::from_millis(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    Elsewhere,
    InAnotherWindow,
}

type Bells = Arc<Mutex<Vec<(u64, Sender<Changed>)>>>;

#[derive(Default)]
struct Kept {
    settings: Option<Arc<ComputerSettings>>,
    users: usize,
    next_user: u64,
}

#[derive(Default)]
pub struct SharedSettings {
    kept: Mutex<Kept>,
    bells: Bells,
}

pub struct SettingsUser {
    pub settings: Arc<ComputerSettings>,
    id: u64,
}

fn locked<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SharedSettings {
    pub fn open(
        &self,
        computer: &Computer,
        bell: Sender<Changed>,
    ) -> (SettingsUser, Option<PreferencesNotice>) {
        let mut kept = locked(&self.kept);
        let id = kept.next_user;
        kept.next_user += 1;
        kept.users += 1;
        locked(&self.bells).push((id, bell));
        if let Some(settings) = kept.settings.clone() {
            return (SettingsUser { settings, id }, None);
        }
        let bells = self.bells.clone();
        let ring = move || {
            for (_, bell) in locked(&bells).iter() {
                bell.send(Changed::Elsewhere);
            }
        };
        let data = computer.folders.data();
        let (settings, notice) = ComputerSettings::open(&data, &computer.work_folder(), ring);
        let settings = Arc::new(settings);
        kept.settings = Some(settings.clone());
        (SettingsUser { settings, id }, notice)
    }

    pub fn tell_others(&self, user: &SettingsUser) {
        for (id, bell) in locked(&self.bells).iter() {
            if *id != user.id {
                bell.send(Changed::InAnotherWindow);
            }
        }
    }

    pub fn close(&self, user: SettingsUser) {
        let SettingsUser { settings, id } = user;
        drop(settings);
        let mut kept = locked(&self.kept);
        locked(&self.bells).retain(|(known, _)| *known != id);
        kept.users -= 1;
        if kept.users == 0
            && let Some(settings) = kept.settings.take()
        {
            write_out(settings);
        }
    }
}

fn write_out(mut settings: Arc<ComputerSettings>) {
    settings.start_closing();
    let start = Instant::now();
    loop {
        settings = match Arc::try_unwrap(settings) {
            Ok(settings) => {
                if let Err(error) = settings.close() {
                    eprintln!("The preferences are not in their file yet: {error}");
                }
                return;
            }
            Err(still_read) => still_read,
        };
        if start.elapsed() > LONGEST_WAIT_FOR_READERS {
            return;
        }
        thread::sleep(PAUSE);
    }
}

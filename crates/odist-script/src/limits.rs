use mlua::{Error, Lua, LuaOptions, Result, StdLib, Value, VmState};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub const LONGEST_RUN: Duration = Duration::from_millis(200);
pub const MOST_MEMORY: usize = 32 * 1024 * 1024;
const TAKEN_AWAY: [&str; 8] = [
    "collectgarbage",
    "gcinfo",
    "getfenv",
    "loadstring",
    "newproxy",
    "print",
    "require",
    "setfenv",
];

pub struct Clock {
    start: Instant,
    end: AtomicU64,
}

impl Clock {
    fn now(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_micros()).unwrap_or(u64::MAX)
    }

    pub fn begin(&self) {
        let allowed = u64::try_from(LONGEST_RUN.as_micros()).unwrap_or(u64::MAX);
        let end = self.now().saturating_add(allowed);
        self.end.store(end, Ordering::Relaxed);
    }

    pub fn is_over(&self) -> bool {
        self.now() > self.end.load(Ordering::Relaxed)
    }
}

pub fn limited() -> Result<(Lua, Arc<Clock>)> {
    let libraries =
        StdLib::COROUTINE | StdLib::MATH | StdLib::STRING | StdLib::TABLE | StdLib::UTF8;
    let lua = Lua::new_with(libraries, LuaOptions::default())?;
    for name in TAKEN_AWAY {
        lua.globals().set(name, Value::Nil)?;
    }
    lua.set_memory_limit(MOST_MEMORY)?;
    let clock = Arc::new(Clock {
        start: Instant::now(),
        end: AtomicU64::new(0),
    });
    let watched = clock.clone();
    lua.set_interrupt(move |_| {
        if watched.is_over() {
            Err(Error::runtime("too slow"))
        } else {
            Ok(VmState::Continue)
        }
    });
    Ok((lua, clock))
}

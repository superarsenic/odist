#![allow(dead_code)]

pub mod chapters;

use scribe_layout::{Pool, Wake};
use std::num::NonZero;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send>;

pub struct Threads(Sender<Job>);

impl Threads {
    pub fn new() -> Self {
        let (sender, receiver) = channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let count = std::thread::available_parallelism().map_or(1, NonZero::get);
        for _ in 0..count {
            let receiver = receiver.clone();
            std::thread::spawn(move || {
                loop {
                    let job = receiver
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .recv();
                    match job {
                        Ok(job) => job(),
                        Err(_) => return,
                    }
                }
            });
        }
        Self(sender)
    }
}

impl Pool for Threads {
    fn run(&self, job: Job) {
        let _ = self.0.send(job);
    }
}

pub fn waking() -> (Wake, Receiver<()>) {
    let (sender, woken) = channel();
    let wake = move || {
        let _ = sender.send(());
    };
    (Arc::new(wake), woken)
}

pub fn median_and_worst(mut times: Vec<Duration>) -> (Duration, Duration) {
    times.sort_unstable();
    let median = times.get(times.len() / 2).copied().unwrap_or_default();
    (median, times.last().copied().unwrap_or_default())
}

pub fn summary(times: Vec<Duration>) -> String {
    let (median, worst) = median_and_worst(times);
    format!("{median:?} (slowest {worst:?})")
}

use crate::blocks::{LaidOut, Settings, written_by};
use crate::footnotes::Counted;
use crate::written::Room;
use crate::written::{Source, WrittenParagraph};
use odist_core::{Id, Node};
use odist_text::Typesetter;
use std::collections::HashSet;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

pub(crate) const PARAGRAPHS_IN_A_JOB: usize = 32;

pub trait Pool {
    fn run(&self, job: Box<dyn FnOnce() + Send>);
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub changed: bool,
    pub finished: bool,
    pub pages: Option<PageCount>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageCount {
    pub pages: u32,
    pub is_provisional: bool,
}

pub(crate) struct Ordered {
    pub(crate) id: Id,
    pub(crate) index: usize,
    pub(crate) node: Arc<Node>,
    pub(crate) counted: Counted,
    pub(crate) with_other_number: Option<Arc<WrittenParagraph>>,
}

pub(crate) struct Order {
    pub(crate) paragraphs: Vec<Ordered>,
    pub(crate) room: Room,
}

pub(crate) struct Finished {
    pub(crate) id: Id,
    pub(crate) index: usize,
    pub(crate) laid_out: LaidOut,
}

pub(crate) struct Background {
    typesetters: Arc<Mutex<Vec<Typesetter>>>,
    prototype: Arc<Mutex<Typesetter>>,
    wanted_epoch: Arc<AtomicU64>,
    ordered: HashSet<Id>,
    sender: Sender<Vec<Vec<Finished>>>,
    receiver: Receiver<Vec<Vec<Finished>>>,
}

impl fmt::Debug for Background {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Background")
            .field("ordered", &self.ordered.len())
            .finish_non_exhaustive()
    }
}

impl Background {
    pub(crate) fn new(typesetter: &Typesetter) -> Self {
        let (sender, receiver) = channel();
        Self {
            typesetters: Arc::default(),
            prototype: Arc::new(Mutex::new(typesetter.clone())),
            wanted_epoch: Arc::default(),
            ordered: HashSet::new(),
            sender,
            receiver,
        }
    }

    pub(crate) fn want(&mut self, epoch: u64) {
        self.wanted_epoch.store(epoch, Ordering::Relaxed);
        self.ordered.clear();
    }

    pub(crate) fn is_ordered(&self, id: Id) -> bool {
        self.ordered.contains(&id)
    }

    pub(crate) fn order(
        &mut self,
        orders: Vec<Order>,
        settings: &Settings,
        pool: &dyn Pool,
        wake: &Wake,
    ) {
        let ordered = orders.iter().flat_map(|order| &order.paragraphs);
        self.ordered.extend(ordered.map(|paragraph| paragraph.id));
        let mut orders = orders.into_iter().peekable();
        while orders.peek().is_some() {
            let batch: Vec<Order> = orders.by_ref().take(PARAGRAPHS_IN_A_JOB).collect();
            pool.run(self.job(batch, settings.clone(), wake.clone()));
        }
    }

    fn job(&self, batch: Vec<Order>, settings: Settings, wake: Wake) -> Box<dyn FnOnce() + Send> {
        let typesetters = self.typesetters.clone();
        let prototype = self.prototype.clone();
        let wanted = self.wanted_epoch.clone();
        let sender = self.sender.clone();
        Box::new(move || {
            let is_wanted = || wanted.load(Ordering::Relaxed) == settings.epoch;
            if !is_wanted() {
                return;
            }
            let spare = locked(&typesetters).pop();
            let mut typesetter = spare.unwrap_or_else(|| locked(&prototype).clone());
            let finished: Vec<Vec<Finished>> = batch
                .into_iter()
                .take_while(|_| is_wanted())
                .map(|order| finish(order, &mut typesetter, &settings))
                .collect();
            locked(&typesetters).push(typesetter);
            if sender.send(finished).is_ok() {
                wake();
            }
        })
    }

    pub(crate) fn take_finished_job(&mut self) -> Option<Vec<Vec<Finished>>> {
        let finished = self.receiver.try_recv().ok()?;
        for paragraph in finished.iter().flatten() {
            self.ordered.remove(&paragraph.id);
        }
        Some(finished)
    }
}

fn finish(order: Order, typesetter: &mut Typesetter, settings: &Settings) -> Vec<Finished> {
    let nodes: Vec<_> = order
        .paragraphs
        .iter()
        .map(|paragraph| Source {
            node: &paragraph.node,
            counted: &paragraph.counted,
            insertion: None,
            with_other_number: paragraph.with_other_number.clone(),
            entries: &settings.entries,
        })
        .collect();
    let written = written_by(typesetter, settings, &nodes, &order.room);
    std::iter::zip(order.paragraphs, written)
        .map(|(paragraph, written)| Finished {
            id: paragraph.id,
            index: paragraph.index,
            laid_out: LaidOut {
                node: paragraph.node,
                counted: paragraph.counted,
                epoch: settings.epoch,
                room: order.room.clone(),
                written: Arc::new(written),
            },
        })
        .collect()
}

impl Drop for Background {
    fn drop(&mut self) {
        self.wanted_epoch.store(u64::MAX, Ordering::Relaxed);
    }
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

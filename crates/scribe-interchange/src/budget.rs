use crate::ImportError;
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MOST_TIME: Duration = Duration::from_secs(10);
const STEPS_PER_LOOK_AT_THE_CLOCK: u32 = 64;

#[derive(Clone, Debug, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn ask(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_asked(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub struct Budget {
    end: Option<Instant>,
    cancel: Cancel,
    steps: Cell<u32>,
}

impl Budget {
    pub fn usual() -> Self {
        Self::of(MOST_TIME)
    }

    pub fn of(time: Duration) -> Self {
        Self {
            end: Instant::now().checked_add(time),
            ..Self::without_end()
        }
    }

    pub fn without_end() -> Self {
        Self {
            end: None,
            cancel: Cancel::default(),
            steps: Cell::new(0),
        }
    }

    pub fn until(self, cancel: &Cancel) -> Self {
        Self {
            cancel: cancel.clone(),
            ..self
        }
    }

    pub fn check(&self) -> Result<(), ImportError> {
        if self.cancel.is_asked() {
            return Err(ImportError::Cancelled);
        }
        if self.end.is_some_and(|end| Instant::now() >= end) {
            return Err(ImportError::TooComplex);
        }
        Ok(())
    }

    pub fn step(&self) -> Result<(), ImportError> {
        let steps = self.steps.get().wrapping_add(1);
        self.steps.set(steps);
        if steps.is_multiple_of(STEPS_PER_LOOK_AT_THE_CLOCK) {
            self.check()
        } else if self.cancel.is_asked() {
            Err(ImportError::Cancelled)
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Budget, Cancel};
    use crate::ImportError;
    use std::time::Duration;

    #[test]
    fn a_spent_budget_ends_the_work() {
        let spent = Budget::of(Duration::ZERO);
        assert_eq!(spent.check(), Err(ImportError::TooComplex));
        assert!((0..64).any(|_| spent.step().is_err()));
        let usual = Budget::usual();
        assert!((0..1000).all(|_| usual.step().is_ok()));
    }

    #[test]
    fn work_ends_with_the_next_step_after_somebody_asks() {
        let cancel = Cancel::default();
        for budget in [Budget::usual(), Budget::without_end()] {
            let budget = budget.until(&cancel);
            assert_eq!(budget.step().is_err(), cancel.is_asked());
            cancel.ask();
            assert_eq!(budget.step(), Err(ImportError::Cancelled));
            assert_eq!(budget.check(), Err(ImportError::Cancelled));
        }
    }
}

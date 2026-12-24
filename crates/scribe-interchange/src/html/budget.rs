use crate::ImportError;
use std::cell::Cell;
use std::time::{Duration, Instant};

const MOST_TIME: Duration = Duration::from_secs(10);
const STEPS_PER_LOOK_AT_THE_CLOCK: u32 = 64;

pub struct Budget {
    end: Option<Instant>,
    steps: Cell<u32>,
}

impl Budget {
    pub fn usual() -> Self {
        Self::of(MOST_TIME)
    }

    pub fn of(time: Duration) -> Self {
        Self {
            end: Instant::now().checked_add(time),
            steps: Cell::new(0),
        }
    }

    pub fn check(&self) -> Result<(), ImportError> {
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
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Budget;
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
}

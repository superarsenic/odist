use std::collections::VecDeque;
use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

struct Letters<T> {
    waiting: VecDeque<T>,
    waker: Option<Waker>,
    senders: usize,
}

struct Shared<T>(Arc<Mutex<Letters<T>>>);

pub struct Sender<T>(Shared<T>);

pub struct Mailbox<T>(Shared<T>);

pub fn mailbox<T>() -> (Sender<T>, Mailbox<T>) {
    let letters = Arc::new(Mutex::new(Letters {
        waiting: VecDeque::new(),
        waker: None,
        senders: 1,
    }));
    (Sender(Shared(letters.clone())), Mailbox(Shared(letters)))
}

impl<T> Shared<T> {
    fn letters(&self) -> MutexGuard<'_, Letters<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, change: impl FnOnce(&mut Letters<T>)) {
        let mut letters = self.letters();
        change(&mut letters);
        let waker = letters.waker.take();
        drop(letters);
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

impl<T> Sender<T> {
    pub fn send(&self, letter: T) {
        self.0.change(|letters| letters.waiting.push_back(letter));
    }
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        self.0.letters().senders += 1;
        Self(Shared(self.0.0.clone()))
    }
}

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        self.0.change(|letters| letters.senders -= 1);
    }
}

impl<T> Mailbox<T> {
    pub async fn next(&mut self) -> Option<T> {
        poll_fn(|context| self.poll(context)).await
    }

    fn poll(&mut self, context: &mut Context<'_>) -> Poll<Option<T>> {
        let mut letters = self.0.letters();
        if let Some(letter) = letters.waiting.pop_front() {
            return Poll::Ready(Some(letter));
        }
        if letters.senders == 0 {
            return Poll::Ready(None);
        }
        letters.waker = Some(context.waker().clone());
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::block_on;

    #[test]
    fn letters_from_another_thread_arrive_in_order() {
        let (sender, mut mailbox) = mailbox();
        let thread = std::thread::spawn(move || (0..100).for_each(|number| sender.send(number)));
        let received = block_on(async {
            let mut received = Vec::new();
            while let Some(number) = mailbox.next().await {
                received.push(number);
            }
            received
        });
        thread.join().unwrap();
        assert_eq!(received, (0..100).collect::<Vec<_>>());
    }

    #[test]
    fn a_mailbox_ends_only_when_nobody_can_send_any_more() {
        let (sender, mut mailbox) = mailbox::<u8>();
        let second = sender.clone();
        drop(sender);
        second.send(1);
        assert_eq!(block_on(mailbox.next()), Some(1));
        let thread = std::thread::spawn(move || drop(second));
        assert_eq!(block_on(mailbox.next()), None);
        thread.join().unwrap();
    }
}

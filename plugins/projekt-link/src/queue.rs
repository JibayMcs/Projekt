//! SPSC queue (one producer, one consumer) with fixed capacity, no lock and no allocation after creation.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Ring<T> {
    buf: Box<[UnsafeCell<MaybeUninit<T>>]>,
    mask: usize,
        head: AtomicUsize, // next to read (written by the consumer)
        tail: AtomicUsize, // next to write (written by the producer)
}

// Accesses to each slot are separated by head/tail (acquire/release).
unsafe impl<T: Send> Sync for Ring<T> {}
unsafe impl<T: Send> Send for Ring<T> {}

pub struct Producer<T: Copy> {
    ring: Arc<Ring<T>>,
}
pub struct Consumer<T: Copy> {
    ring: Arc<Ring<T>>,
}

/// Creates a queue of `capacity` elements (rounded up to the next power of 2).
pub fn channel<T: Copy + Send>(capacity: usize) -> (Producer<T>, Consumer<T>) {
    let cap = capacity.max(2).next_power_of_two();
    let buf: Vec<_> = (0..cap).map(|_| UnsafeCell::new(MaybeUninit::uninit())).collect();
    let ring = Arc::new(Ring {
        buf: buf.into_boxed_slice(),
        mask: cap - 1,
        head: AtomicUsize::new(0),
        tail: AtomicUsize::new(0),
    });
    (Producer { ring: ring.clone() }, Consumer { ring })
}

impl<T: Copy> Producer<T> {
    /// Pushes an element; returns `false` (and drops the element) if the queue is full.
    pub fn push(&mut self, value: T) -> bool {
        let r = &*self.ring;
        let tail = r.tail.load(Ordering::Relaxed);
        let head = r.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) > r.mask {
            return false;
        }
        unsafe { (*r.buf[tail & r.mask].get()).write(value) };
        r.tail.store(tail.wrapping_add(1), Ordering::Release);
        true
    }
}

impl<T: Copy> Consumer<T> {
    pub fn pop(&mut self) -> Option<T> {
        let r = &*self.ring;
        let head = r.head.load(Ordering::Relaxed);
        let tail = r.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        let v = unsafe { (*r.buf[head & r.mask].get()).assume_init() };
        r.head.store(head.wrapping_add(1), Ordering::Release);
        Some(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_and_full() {
        let (mut p, mut c) = channel::<u32>(4);
        for i in 0..4 {
            assert!(p.push(i));
        }
        assert!(!p.push(99));
        for i in 0..4 {
            assert_eq!(c.pop(), Some(i));
        }
        assert_eq!(c.pop(), None);
        assert!(p.push(7));
        assert_eq!(c.pop(), Some(7));
    }

    #[test]
    fn between_threads() {
        let (mut p, mut c) = channel::<u32>(64);
        let t = std::thread::spawn(move || {
            let mut i = 0u32;
            while i < 10_000 {
                if p.push(i) {
                    i += 1;
                }
            }
        });
        let mut expected = 0u32;
        while expected < 10_000 {
            if let Some(v) = c.pop() {
                assert_eq!(v, expected);
                expected += 1;
            }
        }
        t.join().unwrap();
    }
}

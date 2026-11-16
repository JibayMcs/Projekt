//! File SPSC (un producteur, un consommateur) a capacite fixe, sans verrou ni allocation apres creation.

use std::cell::UnsafeCell;
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct Ring<T> {
    buf: Box<[UnsafeCell<MaybeUninit<T>>]>,
    mask: usize,
    head: AtomicUsize, // prochain a lire (ecrit par le consommateur)
    tail: AtomicUsize, // prochain a ecrire (ecrit par le producteur)
}

// Les acces a chaque case sont separes par head/tail (acquire/release).
unsafe impl<T: Send> Sync for Ring<T> {}
unsafe impl<T: Send> Send for Ring<T> {}

pub struct Producer<T: Copy> {
    ring: Arc<Ring<T>>,
}
pub struct Consumer<T: Copy> {
    ring: Arc<Ring<T>>,
}

/// Cree une file de `capacity` elements (arrondie a la puissance de 2 superieure).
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
    /// Pousse un element ; renvoie `false` (et abandonne l'element) si la file est pleine.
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
    fn fifo_et_pleine() {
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
    fn entre_threads() {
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

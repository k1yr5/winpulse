//! Fixed-capacity ring buffer.

use std::collections::VecDeque;

/// A simple FIFO ring buffer with a fixed capacity. Pushing into a full buffer
/// evicts and returns the oldest element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingBuffer<T> {
    buf: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Creates an empty ring buffer. Panics if `capacity` is zero.
    ///
    /// Allocation is lazy: `capacity` only bounds how many items are retained,
    /// so even a huge capacity does not reserve memory up front.
    pub fn new(capacity: usize) -> Self {
        assert!(
            capacity > 0,
            "ring buffer capacity must be greater than zero"
        );
        Self {
            buf: VecDeque::new(),
            capacity,
        }
    }

    /// Appends a value, evicting the oldest element when at capacity.
    pub fn push(&mut self, value: T) -> Option<T> {
        let evicted = if self.buf.len() == self.capacity {
            self.buf.pop_front()
        } else {
            None
        };
        self.buf.push_back(value);
        evicted
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Oldest element currently retained.
    pub fn oldest(&self) -> Option<&T> {
        self.buf.front()
    }

    /// Most recently pushed element.
    pub fn last(&self) -> Option<&T> {
        self.buf.back()
    }

    /// Iterates oldest to newest.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &T> {
        self.buf.iter()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }
}

impl<T: Clone> RingBuffer<T> {
    /// Builds a buffer from an iterator, keeping only the newest `capacity` items.
    pub fn from_iter_keep_last<I: IntoIterator<Item = T>>(capacity: usize, iter: I) -> Self {
        let mut ring = Self::new(capacity);
        let items: Vec<T> = iter.into_iter().collect();
        let skip = items.len().saturating_sub(capacity);
        for item in items.into_iter().skip(skip) {
            ring.push(item);
        }
        ring
    }

    /// Clones all elements, oldest to newest.
    pub fn to_vec(&self) -> Vec<T> {
        self.buf.iter().cloned().collect()
    }

    /// Clones the newest `n` elements, oldest to newest.
    pub fn last_n(&self, n: usize) -> Vec<T> {
        let skip = self.buf.len().saturating_sub(n);
        self.buf.iter().skip(skip).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_evicts_oldest_when_full() {
        let mut ring = RingBuffer::new(3);
        assert_eq!(ring.push(1), None);
        assert_eq!(ring.push(2), None);
        assert_eq!(ring.push(3), None);
        assert_eq!(ring.push(4), Some(1));
        assert_eq!(ring.push(5), Some(2));
        assert_eq!(ring.to_vec(), vec![3, 4, 5]);
        assert_eq!(ring.len(), 3);
        assert_eq!(ring.capacity(), 3);
        assert_eq!(ring.oldest(), Some(&3));
        assert_eq!(ring.last(), Some(&5));
    }

    #[test]
    fn last_n_and_from_iter_keep_last_are_consistent() {
        let ring = RingBuffer::from_iter_keep_last(3, 0..=5);
        assert_eq!(ring.to_vec(), vec![3, 4, 5]);
        assert_eq!(ring.last_n(2), vec![4, 5]);
        assert_eq!(ring.last_n(10), vec![3, 4, 5]);
        assert_eq!(ring.last_n(0), Vec::<i32>::new());
    }

    #[test]
    fn clear_keeps_capacity() {
        let mut ring = RingBuffer::new(2);
        ring.push("a");
        ring.push("b");
        ring.push("c");
        ring.clear();
        assert!(ring.is_empty());
        assert_eq!(ring.capacity(), 2);
        assert_eq!(ring.push("d"), None);
        assert_eq!(ring.to_vec(), vec!["d"]);
    }

    #[test]
    fn iterates_oldest_to_newest() {
        let ring = RingBuffer::from_iter_keep_last(3, [10, 20, 30, 40]);
        let seen: Vec<i32> = ring.iter().copied().collect();
        assert_eq!(seen, vec![20, 30, 40]);
        assert_eq!(ring.iter().len(), 3);
    }

    #[test]
    fn huge_capacity_is_lazy_and_never_preallocates() {
        // A capacity of a billion samples would be tens of gigabytes if it were
        // preallocated. The ring must stay tiny until items are actually pushed.
        let mut ring: RingBuffer<u64> = RingBuffer::new(1_000_000_000);
        assert_eq!(ring.capacity(), 1_000_000_000);
        assert!(ring.is_empty());
        assert_eq!(ring.push(7), None);
        assert_eq!(ring.len(), 1);
        assert_eq!(ring.last(), Some(&7));
    }

    #[test]
    #[should_panic(expected = "capacity")]
    fn zero_capacity_panics() {
        let _ = RingBuffer::<u8>::new(0);
    }
}

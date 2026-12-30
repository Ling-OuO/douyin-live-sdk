use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone)]
pub struct DedupConfig {
    pub capacity: usize,
    pub ttl_ms: i64,
}

impl Default for DedupConfig {
    fn default() -> Self {
        Self {
            capacity: 20_000,
            ttl_ms: 5 * 60 * 1000,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct DedupStats {
    pub accepted: u64,
    pub duplicates: u64,
    pub evicted: u64,
}

#[derive(Debug)]
struct Entry {
    key: String,
    seen_at_ms: i64,
}

#[derive(Debug)]
pub struct EventDeduplicator {
    capacity: usize,
    ttl_ms: i64,
    entries: HashMap<String, i64>,
    order: VecDeque<Entry>,
    stats: DedupStats,
}

impl EventDeduplicator {
    pub fn new(config: DedupConfig) -> Self {
        let capacity = config.capacity.max(1);
        Self {
            capacity,
            ttl_ms: config.ttl_ms.max(1),
            entries: HashMap::with_capacity(capacity),
            order: VecDeque::with_capacity(capacity),
            stats: DedupStats::default(),
        }
    }

    /// Returns `true` when the key was already present within the configured TTL.
    pub fn check_and_insert(&mut self, key: impl Into<String>, now_ms: i64) -> bool {
        self.expire(now_ms);
        let key = key.into();
        if let Some(last) = self.entries.get(&key) {
            if now_ms.saturating_sub(*last) < self.ttl_ms {
                self.stats.duplicates += 1;
                return true;
            }
            self.entries.remove(&key);
        }

        self.entries.insert(key.clone(), now_ms);
        self.order.push_back(Entry {
            key,
            seen_at_ms: now_ms,
        });
        self.stats.accepted += 1;
        self.trim();
        false
    }

    pub fn stats(&self) -> &DedupStats {
        &self.stats
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn expire(&mut self, now_ms: i64) {
        while let Some(front) = self.order.front() {
            if now_ms.saturating_sub(front.seen_at_ms) < self.ttl_ms {
                break;
            }
            let Some(front) = self.order.pop_front() else {
                break;
            };
            if self.entries.get(&front.key) == Some(&front.seen_at_ms) {
                self.entries.remove(&front.key);
            }
        }
    }

    fn trim(&mut self) {
        while self.entries.len() > self.capacity {
            let Some(front) = self.order.pop_front() else {
                break;
            };
            if self.entries.get(&front.key) == Some(&front.seen_at_ms) {
                self.entries.remove(&front.key);
                self.stats.evicted += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_within_ttl_are_dropped_then_allowed_again() {
        let mut dedupe = EventDeduplicator::new(DedupConfig {
            capacity: 2,
            ttl_ms: 1_000,
        });
        assert!(!dedupe.check_and_insert("a", 100));
        assert!(dedupe.check_and_insert("a", 500));
        assert!(!dedupe.check_and_insert("a", 1_100));
        assert_eq!(dedupe.stats().duplicates, 1);
    }

    #[test]
    fn capacity_evicts_oldest_entry() {
        let mut dedupe = EventDeduplicator::new(DedupConfig {
            capacity: 2,
            ttl_ms: 10_000,
        });
        assert!(!dedupe.check_and_insert("a", 1));
        assert!(!dedupe.check_and_insert("b", 2));
        assert!(!dedupe.check_and_insert("c", 3));
        assert_eq!(dedupe.len(), 2);
        assert!(!dedupe.check_and_insert("a", 4));
        assert_eq!(dedupe.stats().evicted, 2);
    }
}

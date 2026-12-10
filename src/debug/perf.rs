use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;

const WINDOW_SAMPLES: usize = 128;
const NS_PER_US: u64 = 1_000;

#[derive(Clone, Default)]
struct Bucket {
    count: u64,
    total_ns: u64,
    max_ns: u64,
    samples: VecDeque<u64>,
}

impl Bucket {
    fn record(&mut self, ns: u64) {
        self.count = self.count.saturating_add(1);
        self.total_ns = self.total_ns.saturating_add(ns);
        self.max_ns = self.max_ns.max(ns);
        if self.samples.len() >= WINDOW_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(ns);
    }

    fn snapshot(&self, name: &str) -> PerfEntry {
        let avg_ns = self.total_ns.checked_div(self.count).unwrap_or(0);
        let p99_ns = if self.samples.is_empty() {
            0
        } else {
            let mut sorted: Vec<u64> = self.samples.iter().copied().collect();
            sorted.sort_unstable();
            let idx = (sorted.len().saturating_sub(1) * 99) / 100;
            sorted[idx]
        };
        PerfEntry {
            name: name.to_owned(),
            count: self.count,
            avg_us: avg_ns / NS_PER_US,
            p99_us: p99_ns / NS_PER_US,
            max_us: self.max_ns / NS_PER_US,
            avg_ns,
            p99_ns,
            max_ns: self.max_ns,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PerfEntry {
    pub(crate) name: String,
    pub(crate) count: u64,
    pub(crate) avg_us: u64,
    pub(crate) p99_us: u64,
    pub(crate) max_us: u64,
    pub(crate) avg_ns: u64,
    pub(crate) p99_ns: u64,
    pub(crate) max_ns: u64,
}

static PERF: Mutex<BTreeMap<&'static str, Bucket>> = Mutex::new(BTreeMap::new());
static ENABLED: AtomicBool = AtomicBool::new(false);

pub(crate) struct ScopeGuard {
    name: &'static str,
    started: Instant,
}

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        record_duration(self.name, self.started.elapsed());
    }
}

pub(crate) fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub(crate) fn scope(name: &'static str) -> Option<ScopeGuard> {
    ENABLED.load(Ordering::Relaxed).then(|| ScopeGuard {
        name,
        started: Instant::now(),
    })
}

pub(crate) fn record_duration(name: &'static str, elapsed: Duration) {
    let ns = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
    if let Ok(mut map) = PERF.try_lock() {
        map.entry(name).or_default().record(ns);
    }
}

pub(crate) fn snapshot(reset: bool) -> Vec<PerfEntry> {
    let buckets = {
        let Ok(mut map) = PERF.lock() else {
            return Vec::new();
        };
        if reset {
            std::mem::take(&mut *map)
        } else {
            map.clone()
        }
    };
    buckets
        .into_iter()
        .map(|(name, bucket)| bucket.snapshot(name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_stats_and_resets_cleanly() {
        let _ = snapshot(true);
        for us in 1..=100 {
            record_duration("test.hook", Duration::from_micros(us));
        }
        let entries = snapshot(false);
        let entry = entries
            .iter()
            .find(|e| e.name == "test.hook")
            .expect("perf entry present");
        assert_eq!(entry.count, 100);
        assert_eq!(entry.max_us, 100);
        assert_eq!(entry.avg_us, 50);
        assert!(entry.p99_us >= 99);
        assert_eq!(entry.avg_ns, 50_500);

        let cleared = snapshot(true);
        assert!(!cleared.is_empty());
        assert!(snapshot(false).is_empty());

        set_enabled(false);
        assert!(scope("test.hook").is_none());
        set_enabled(true);
        let measurement = scope("test.hook");
        drop(measurement);
        set_enabled(false);
        assert_eq!(snapshot(true)[0].count, 1);

        record_duration("test.hook", Duration::from_nanos(300));
        let entry = snapshot(true).remove(0);
        assert_eq!(entry.max_us, 0);
        assert_eq!((entry.avg_ns, entry.p99_ns, entry.max_ns), (300, 300, 300));
    }
}

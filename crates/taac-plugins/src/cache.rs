//! Disk response cache and per-run request budget for online plugins.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

/// Default cache TTL: 24 hours.
pub const DEFAULT_TTL_SECS: u64 = 24 * 3600;

/// Resolve the default cache directory (`$XDG_CACHE_HOME/taac/plugins` or `~/.cache/taac/plugins`).
pub fn default_cache_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CACHE_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("taac").join("plugins");
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home)
            .join(".cache")
            .join("taac")
            .join("plugins");
    }
    std::env::temp_dir().join("taac-plugins-cache")
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// Deterministic 128-bit FNV-1a-derived hex hash for cache keys (no external crate needed).
pub fn cache_key(plugin: &str, op: &str, payload: &str) -> String {
    let h1 = fnv1a_64(0xcbf2_9ce4_8422_2325, plugin, op, payload);
    let h2 = fnv1a_64(0xaf63_dc4c_8601_ec8c, payload, plugin, op);
    format!("{plugin}-{op}-{h1:016x}{h2:016x}")
}

/// A short fingerprint of a plugin's code, so a changed plugin doesn't get
/// answers its previous version cached.
pub fn code_hash(wasm: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in wasm {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn fnv1a_64(seed: u64, a: &str, b: &str, c: &str) -> u64 {
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = seed;
    for part in [a.as_bytes(), b"\0", b.as_bytes(), b"\0", c.as_bytes()] {
        for &byte in part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    hash
}

#[derive(Debug, Serialize, Deserialize)]
struct CacheEntry<T> {
    stored_at_unix: i64,
    value: T,
}

/// Simple JSON-file response cache with TTL.
#[derive(Debug, Clone)]
pub struct ResponseCache {
    dir: PathBuf,
    ttl_secs: u64,
    enabled: bool,
}

impl ResponseCache {
    pub fn new(dir: PathBuf, ttl_secs: u64, enabled: bool) -> Self {
        Self {
            dir,
            ttl_secs,
            enabled,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn get<T: for<'de> Deserialize<'de>>(&self, key: &str) -> Option<T> {
        if !self.enabled {
            return None;
        }
        let path = self.dir.join(format!("{key}.json"));
        let content = fs::read_to_string(path).ok()?;
        let entry: CacheEntry<T> = serde_json::from_str(&content).ok()?;
        let age = now_unix_secs().saturating_sub(entry.stored_at_unix);
        if age < 0 || u64::try_from(age).unwrap_or(u64::MAX) > self.ttl_secs {
            return None;
        }
        Some(entry.value)
    }

    pub fn put<T: Serialize>(&self, key: &str, value: &T) {
        if !self.enabled {
            return;
        }
        if fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let entry = CacheEntry {
            stored_at_unix: now_unix_secs(),
            value,
        };
        if let Ok(json) = serde_json::to_string(&entry) {
            let path = self.dir.join(format!("{key}.json"));
            let _ = fs::write(path, json);
        }
    }
}

/// Caps live requests per run and paces them.
#[derive(Debug)]
pub struct RequestBudget {
    max_per_run: usize,
    min_delay: Duration,
    run_count: usize,
    last_request: Option<Instant>,
}

impl RequestBudget {
    pub fn new(max_per_run: usize, min_delay_ms: u64) -> Self {
        Self {
            max_per_run,
            min_delay: Duration::from_millis(min_delay_ms),
            run_count: 0,
            last_request: None,
        }
    }

    pub fn live_requests(&self) -> usize {
        self.run_count
    }

    /// Check the per-run cap and wait out the pacing before a live request.
    pub fn acquire(&mut self) -> Result<()> {
        if self.run_count >= self.max_per_run {
            bail!(
                "reached per-run live request limit ({}) for plugin calls; pass --max-requests to raise it or rely on cached responses",
                self.max_per_run
            );
        }
        if let Some(last) = self.last_request
            && let Some(remaining) = self.min_delay.checked_sub(last.elapsed())
        {
            thread::sleep(remaining);
        }
        self.run_count += 1;
        self.last_request = Some(Instant::now());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_round_trips_values() {
        let dir =
            std::env::temp_dir().join(format!("taac-cache-test-{}", now_unix_secs() ^ 0x55aa));
        let _ = fs::remove_dir_all(&dir);
        let cache = ResponseCache::new(dir.clone(), 3600, true);
        let key = cache_key("transitous", "plan", "{\"a\":1}");
        assert_eq!(cache.get::<String>(&key), None);
        cache.put(&key, &"hello".to_owned());
        assert_eq!(cache.get::<String>(&key).as_deref(), Some("hello"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn budget_enforces_per_run_limit() {
        let mut budget = RequestBudget::new(2, 0);
        assert!(budget.acquire().is_ok());
        assert!(budget.acquire().is_ok());
        assert!(budget.acquire().is_err());
    }
}

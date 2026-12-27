use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bs_core::PlayerProfile;

use crate::error::ApiError;

pub use bs_data::GroupedEventDto as GroupedEvent;

pub const DEFAULT_PLAYER_TTL_SECS: u64 = 180;
pub const DEFAULT_EVENTS_TTL_SECS: u64 = 300;
pub const DEFAULT_MAX_ENTRIES: usize = 512;

const EVENTS_KEY: &str = "events:active";

fn player_key(normalized_tag: &str) -> String {
    format!("player:{normalized_tag}")
}

/// Current Unix epoch seconds, saturating to 0 on a pre-epoch clock.
pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Zero-network source abstraction for players and active events.
#[async_trait]
pub trait PlayerDataSource: Send + Sync {
    async fn get_player(&self, normalized_tag: &str) -> Result<PlayerProfile, ApiError>;
    async fn get_active_events(&self) -> Result<Vec<GroupedEvent>, ApiError>;
}

#[derive(Debug, Clone)]
pub struct CachedEvents {
    pub events: Vec<GroupedEvent>,
    pub cached_at_epoch_secs: u64,
}

#[derive(Debug, Clone)]
enum CacheValue {
    Player(PlayerProfile),
    Events(Vec<GroupedEvent>),
}

#[derive(Debug)]
struct CacheEntry {
    value: CacheValue,
    cached_at_epoch_secs: u64,
    expires_at_epoch_secs: u64,
    sequence: u64,
}

#[derive(Debug, Default)]
struct CacheInner {
    entries: HashMap<String, CacheEntry>,
    next_sequence: u64,
}

/// Bounded, thread-safe in-memory TTL cache.
///
/// The mutex is only held for short synchronous map operations and is never
/// held across an `.await`.
pub struct MemoryCache {
    inner: Mutex<CacheInner>,
    player_ttl_secs: u64,
    events_ttl_secs: u64,
    max_entries: usize,
}

impl Default for MemoryCache {
    fn default() -> Self {
        Self::new(
            DEFAULT_PLAYER_TTL_SECS,
            DEFAULT_EVENTS_TTL_SECS,
            DEFAULT_MAX_ENTRIES,
        )
    }
}

impl MemoryCache {
    pub fn new(player_ttl_secs: u64, events_ttl_secs: u64, max_entries: usize) -> Self {
        Self {
            inner: Mutex::new(CacheInner::default()),
            player_ttl_secs,
            events_ttl_secs,
            max_entries,
        }
    }

    pub fn player_ttl_secs(&self) -> u64 {
        self.player_ttl_secs
    }

    pub fn events_ttl_secs(&self) -> u64 {
        self.events_ttl_secs
    }

    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    pub fn get_player(&self, normalized_tag: &str, now_epoch_secs: u64) -> Option<PlayerProfile> {
        let key = player_key(normalized_tag);
        let mut inner = self.lock_inner();

        let expired = inner
            .entries
            .get(&key)
            .is_some_and(|entry| now_epoch_secs >= entry.expires_at_epoch_secs);
        if expired {
            inner.entries.remove(&key);
            return None;
        }

        match inner.entries.get(&key).map(|entry| &entry.value) {
            Some(CacheValue::Player(profile)) => Some(profile.clone()),
            _ => None,
        }
    }

    pub fn insert_player(&self, normalized_tag: &str, profile: PlayerProfile, now_epoch_secs: u64) {
        self.insert_entry(
            player_key(normalized_tag),
            CacheValue::Player(profile),
            self.player_ttl_secs,
            now_epoch_secs,
        );
    }

    pub fn get_events(&self, now_epoch_secs: u64) -> Option<CachedEvents> {
        let mut inner = self.lock_inner();

        let expired = inner
            .entries
            .get(EVENTS_KEY)
            .is_some_and(|entry| now_epoch_secs >= entry.expires_at_epoch_secs);
        if expired {
            inner.entries.remove(EVENTS_KEY);
            return None;
        }

        match inner.entries.get(EVENTS_KEY) {
            Some(entry) => match &entry.value {
                CacheValue::Events(events) => Some(CachedEvents {
                    events: events.clone(),
                    cached_at_epoch_secs: entry.cached_at_epoch_secs,
                }),
                CacheValue::Player(_) => None,
            },
            None => None,
        }
    }

    pub fn insert_events(&self, events: Vec<GroupedEvent>, now_epoch_secs: u64) {
        self.insert_entry(
            EVENTS_KEY.to_string(),
            CacheValue::Events(events),
            self.events_ttl_secs,
            now_epoch_secs,
        );
    }

    fn insert_entry(&self, key: String, value: CacheValue, ttl_secs: u64, now_epoch_secs: u64) {
        if self.max_entries == 0 {
            return;
        }

        let mut inner = self.lock_inner();
        inner
            .entries
            .retain(|_, entry| now_epoch_secs < entry.expires_at_epoch_secs);

        if !inner.entries.contains_key(&key) {
            while inner.entries.len() >= self.max_entries {
                let oldest_key = inner
                    .entries
                    .iter()
                    .min_by_key(|(_, entry)| (entry.cached_at_epoch_secs, entry.sequence))
                    .map(|(entry_key, _)| entry_key.clone());
                match oldest_key {
                    Some(entry_key) => {
                        inner.entries.remove(&entry_key);
                    }
                    None => break,
                }
            }
        }

        inner.next_sequence = inner.next_sequence.wrapping_add(1);
        let sequence = inner.next_sequence;
        inner.entries.insert(
            key,
            CacheEntry {
                value,
                cached_at_epoch_secs: now_epoch_secs,
                expires_at_epoch_secs: now_epoch_secs.saturating_add(ttl_secs),
                sequence,
            },
        );
    }

    fn lock_inner(&self) -> MutexGuard<'_, CacheInner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

#[cfg(test)]
mod tests {
    use bs_core::{AccountBrawler, BuffieState, PlayerProfile};

    use super::*;

    fn profile(name: &str) -> PlayerProfile {
        PlayerProfile {
            player_tag: name.to_string(),
            name: name.to_string(),
            brawlers: vec![AccountBrawler {
                name: "Shelly".to_string(),
                id: 1,
                power_level: 1,
                owned_gadget: false,
                owned_star_power: false,
                owned_gears: 0,
                owned_hypercharge: false,
                buffies: BuffieState::default(),
            }],
        }
    }

    #[test]
    fn ttl_expires_and_evicts_expired_first_then_oldest() {
        let cache = MemoryCache::new(10, 20, 2);
        assert_eq!(cache.player_ttl_secs(), 10);
        assert_eq!(cache.events_ttl_secs(), 20);
        assert_eq!(cache.max_entries(), 2);

        cache.insert_player("A", profile("A"), 100);
        cache.insert_player("B", profile("B"), 100);
        assert!(cache.get_player("A", 105).is_some());

        // Expired lookup removes A; inserting C then evicts oldest remaining B.
        assert!(cache.get_player("A", 110).is_none());
        assert!(cache.get_player("B", 105).is_some());
        cache.insert_player("B", profile("B2"), 106);
        cache.insert_player("C", profile("C"), 107);
        assert!(cache.get_player("B", 110).is_some());
        assert!(cache.get_player("C", 110).is_some());
        cache.insert_player("D", profile("D"), 108);
        assert!(cache.get_player("B", 110).is_none());
        assert!(cache.get_player("C", 110).is_some());
        assert!(cache.get_player("D", 110).is_some());
    }

    #[test]
    fn events_cache_returns_cached_timestamp() {
        let cache = MemoryCache::new(10, 20, 4);
        let grouped = vec![GroupedEvent {
            mode: "gemGrab".to_string(),
            map_name: "Hard Rock Mine".to_string(),
            windows: Vec::new(),
        }];
        assert!(cache.get_events(50).is_none());
        cache.insert_events(grouped.clone(), 50);
        let cached = cache.get_events(69).expect("fresh events");
        assert_eq!(cached.cached_at_epoch_secs, 50);
        assert_eq!(cached.events, grouped);
        assert!(cache.get_events(70).is_none());
    }
}

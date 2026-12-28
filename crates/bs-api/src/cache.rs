use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use bs_core::PlayerProfile;
use bs_data::BrawlerMetadataDto;

use crate::error::ApiError;

pub use bs_data::GroupedEventDto as GroupedEvent;

pub const DEFAULT_PLAYER_TTL_SECS: u64 = 180;
pub const DEFAULT_EVENTS_TTL_SECS: u64 = 300;
pub const DEFAULT_MAX_ENTRIES: usize = 512;

pub const ICON_CACHE_MAX_ENTRIES: usize = 160;
pub const ICON_HIT_TTL_SECS: u64 = 86_400;
pub const ICON_MISS_TTL_SECS: u64 = 3_600;
pub const ICON_URL_MAP_TTL_SECS: u64 = 86_400;
pub const METADATA_TTL_SECS: u64 = 86_400;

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

/// Source abstraction for brawler portrait URLs, image bytes, and metadata.
#[async_trait]
pub trait IconDataSource: Send + Sync {
    async fn get_icon_url_map(&self) -> Result<HashMap<u64, String>, ApiError>;
    async fn get_icon_bytes(&self, url: &str) -> Result<Option<(Vec<u8>, &'static str)>, ApiError>;
    async fn get_brawler_metadata(&self) -> Result<BTreeMap<u64, BrawlerMetadataDto>, ApiError> {
        Ok(BTreeMap::new())
    }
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

#[derive(Debug, Clone)]
pub enum CachedIcon {
    Found {
        bytes: Arc<[u8]>,
        content_type: &'static str,
    },
    Missing,
}

#[derive(Debug)]
struct IconEntry {
    value: CachedIcon,
    cached_at_epoch_secs: u64,
    expires_at_epoch_secs: u64,
    sequence: u64,
}

#[derive(Debug)]
struct IconUrlMapEntry {
    map: HashMap<u64, String>,
    expires_at_epoch_secs: u64,
}

#[derive(Debug)]
struct MetadataEntry {
    map: BTreeMap<u64, BrawlerMetadataDto>,
    expires_at_epoch_secs: u64,
}

#[derive(Debug, Default)]
struct IconCacheInner {
    icons: HashMap<u64, IconEntry>,
    url_map: Option<IconUrlMapEntry>,
    metadata: Option<MetadataEntry>,
    next_sequence: u64,
}

/// Bounded, thread-safe in-memory TTL cache for brawler portraits.
///
/// The mutex is only held for short synchronous map operations and is never
/// held across an `.await`.
pub struct IconCache {
    inner: Mutex<IconCacheInner>,
    max_entries: usize,
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl IconCache {
    pub fn new() -> Self {
        Self::with_max_entries(ICON_CACHE_MAX_ENTRIES)
    }

    pub fn with_max_entries(max_entries: usize) -> Self {
        Self {
            inner: Mutex::new(IconCacheInner::default()),
            max_entries,
        }
    }

    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    pub fn get(&self, id: u64, now_epoch_secs: u64) -> Option<CachedIcon> {
        let mut inner = self.lock_inner();
        let expired = inner
            .icons
            .get(&id)
            .is_some_and(|entry| now_epoch_secs >= entry.expires_at_epoch_secs);
        if expired {
            inner.icons.remove(&id);
            return None;
        }
        inner.icons.get(&id).map(|entry| entry.value.clone())
    }

    pub fn insert_found(
        &self,
        id: u64,
        bytes: Arc<[u8]>,
        content_type: &'static str,
        now_epoch_secs: u64,
    ) {
        self.insert_icon(
            id,
            CachedIcon::Found {
                bytes,
                content_type,
            },
            ICON_HIT_TTL_SECS,
            now_epoch_secs,
        );
    }

    pub fn insert_missing(&self, id: u64, now_epoch_secs: u64) {
        self.insert_icon(id, CachedIcon::Missing, ICON_MISS_TTL_SECS, now_epoch_secs);
    }

    fn insert_icon(&self, id: u64, value: CachedIcon, ttl_secs: u64, now_epoch_secs: u64) {
        if self.max_entries == 0 {
            return;
        }

        let mut inner = self.lock_inner();
        inner
            .icons
            .retain(|_, entry| now_epoch_secs < entry.expires_at_epoch_secs);

        if !inner.icons.contains_key(&id) {
            while inner.icons.len() >= self.max_entries {
                let oldest_key = inner
                    .icons
                    .iter()
                    .min_by_key(|(_, entry)| (entry.cached_at_epoch_secs, entry.sequence))
                    .map(|(entry_id, _)| *entry_id);
                match oldest_key {
                    Some(entry_id) => {
                        inner.icons.remove(&entry_id);
                    }
                    None => break,
                }
            }
        }

        inner.next_sequence = inner.next_sequence.wrapping_add(1);
        let sequence = inner.next_sequence;
        inner.icons.insert(
            id,
            IconEntry {
                value,
                cached_at_epoch_secs: now_epoch_secs,
                expires_at_epoch_secs: now_epoch_secs.saturating_add(ttl_secs),
                sequence,
            },
        );
    }

    pub fn get_url_map(&self, now_epoch_secs: u64) -> Option<HashMap<u64, String>> {
        let mut inner = self.lock_inner();
        let expired = inner
            .url_map
            .as_ref()
            .is_some_and(|entry| now_epoch_secs >= entry.expires_at_epoch_secs);
        if expired {
            inner.url_map = None;
            return None;
        }
        inner.url_map.as_ref().map(|entry| entry.map.clone())
    }

    pub fn insert_url_map(&self, map: HashMap<u64, String>, now_epoch_secs: u64) {
        let mut inner = self.lock_inner();
        inner.url_map = Some(IconUrlMapEntry {
            map,
            expires_at_epoch_secs: now_epoch_secs.saturating_add(ICON_URL_MAP_TTL_SECS),
        });
    }

    pub fn get_metadata(&self, now_epoch_secs: u64) -> Option<BTreeMap<u64, BrawlerMetadataDto>> {
        let mut inner = self.lock_inner();
        let expired = inner
            .metadata
            .as_ref()
            .is_some_and(|entry| now_epoch_secs >= entry.expires_at_epoch_secs);
        if expired {
            inner.metadata = None;
            return None;
        }
        inner.metadata.as_ref().map(|entry| entry.map.clone())
    }

    pub fn insert_metadata(&self, map: BTreeMap<u64, BrawlerMetadataDto>, now_epoch_secs: u64) {
        let mut inner = self.lock_inner();
        inner.metadata = Some(MetadataEntry {
            map,
            expires_at_epoch_secs: now_epoch_secs.saturating_add(METADATA_TTL_SECS),
        });
    }

    fn lock_inner(&self) -> MutexGuard<'_, IconCacheInner> {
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

    #[test]
    fn icon_cache_respects_ttls_bounds_and_url_map() {
        let cache = IconCache::with_max_entries(2);
        assert_eq!(cache.max_entries(), 2);

        let bytes: Arc<[u8]> = Arc::from(&b"\x89PNG\r\n\x1a\n"[..]);
        cache.insert_found(1, Arc::clone(&bytes), "image/png", 100);
        cache.insert_missing(2, 100);
        match cache.get(1, 100) {
            Some(CachedIcon::Found {
                bytes: cached,
                content_type,
            }) => {
                assert_eq!(&cached[..], &bytes[..]);
                assert_eq!(content_type, "image/png");
            }
            other => panic!("expected found icon, got {other:?}"),
        }
        assert!(matches!(cache.get(2, 100), Some(CachedIcon::Missing)));
        // Hit TTL (86400) expires at 86500; miss TTL (3600) expires earlier.
        assert!(cache.get(2, 3_700).is_none());
        assert!(matches!(
            cache.get(1, 86_499),
            Some(CachedIcon::Found { .. })
        ));
        assert!(cache.get(1, 86_500).is_none());

        cache.insert_found(3, Arc::clone(&bytes), "image/png", 200);
        cache.insert_found(4, Arc::clone(&bytes), "image/png", 201);
        cache.insert_found(5, Arc::clone(&bytes), "image/png", 202);
        assert!(cache.get(3, 203).is_none());
        assert!(cache.get(4, 203).is_some());
        assert!(cache.get(5, 203).is_some());

        let mut urls = HashMap::new();
        urls.insert(7, "https://cdn.brawlify.com/a.png".to_string());
        assert!(cache.get_url_map(300).is_none());
        cache.insert_url_map(urls.clone(), 300);
        assert_eq!(cache.get_url_map(86_699), Some(urls));
        assert!(cache.get_url_map(86_700).is_none());

        let mut metadata = BTreeMap::new();
        metadata.insert(
            7,
            BrawlerMetadataDto {
                id: 7,
                name: "Shelly".to_string(),
                brawler_class: Some("Damage Dealer".to_string()),
                rarity: Some("Starting Brawler".to_string()),
                rarity_color: Some("#b9eaff".to_string()),
            },
        );
        assert!(cache.get_metadata(300).is_none());
        cache.insert_metadata(metadata.clone(), 300);
        assert_eq!(cache.get_metadata(86_699), Some(metadata));
        assert!(cache.get_metadata(86_700).is_none());
    }
}

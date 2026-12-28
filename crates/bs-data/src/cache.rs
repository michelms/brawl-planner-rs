#[cfg(feature = "native")]
use std::fs::{self, OpenOptions};
#[cfg(feature = "native")]
use std::io::Write;
#[cfg(feature = "native")]
use std::path::{Path, PathBuf};
#[cfg(feature = "native")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "native")]
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(feature = "native")]
use serde::de::DeserializeOwned;
#[cfg(feature = "native")]
use serde::{Deserialize, Serialize};

use crate::error::DataError;

#[cfg(feature = "native")]
static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Current Unix epoch time in seconds, saturating to `0` if the clock is before
/// the Unix epoch.
#[cfg(feature = "native")]
pub fn current_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

/// Validate a cache key.
///
/// Only ASCII alphanumerics, `_`, and `-` are accepted. Dots, path separators,
/// whitespace, and empty keys are rejected.
pub fn validate_cache_key(key: &str) -> Result<(), DataError> {
    if key.is_empty() {
        return Err(DataError::InvalidConfig(
            "cache key must not be empty".to_string(),
        ));
    }
    if key.starts_with('.') {
        return Err(DataError::InvalidConfig(format!(
            "cache key must not start with '.': {key}"
        )));
    }
    if !key
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return Err(DataError::InvalidConfig(format!(
            "invalid cache key (allowed: ASCII alphanumeric, '_', '-'): {key}"
        )));
    }
    Ok(())
}

#[cfg(feature = "native")]
#[derive(Debug, Serialize, Deserialize)]
struct CacheEnvelope<T> {
    cached_at_epoch_secs: u64,
    payload: T,
}

/// Atomic JSON file cache rooted at a configurable directory.
#[cfg(feature = "native")]
#[derive(Debug, Clone)]
pub struct DiskCache {
    dir: PathBuf,
}

#[cfg(feature = "native")]
impl Default for DiskCache {
    fn default() -> Self {
        Self::new(".cache")
    }
}

#[cfg(feature = "native")]
impl DiskCache {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Cache rooted at the default `.cache/` directory.
    pub fn default_cache() -> Self {
        Self::default()
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Validate `key` and return `<cache_dir>/<key>.json`.
    pub fn path_for_key(&self, key: &str) -> Result<PathBuf, DataError> {
        validate_cache_key(key)?;
        Ok(self.dir.join(format!("{key}.json")))
    }

    /// Write a cache envelope atomically, using an explicit timestamp.
    pub fn write<T: Serialize>(
        &self,
        key: &str,
        payload: &T,
        cached_at_epoch_secs: u64,
    ) -> Result<(), DataError> {
        let final_path = self.path_for_key(key)?;
        let envelope = CacheEnvelope {
            cached_at_epoch_secs,
            payload,
        };
        let bytes = serde_json::to_vec(&envelope).map_err(|source| DataError::Json {
            context: format!("serialize cache key '{key}'"),
            source,
        })?;

        fs::create_dir_all(&self.dir).map_err(|source| DataError::Io {
            path: self.dir.display().to_string(),
            source,
        })?;

        let (temp_path, mut file) = self.create_temp_file(key)?;

        let write_result = file
            .write_all(&bytes)
            .map_err(|source| DataError::Io {
                path: temp_path.display().to_string(),
                source,
            })
            .and_then(|()| {
                file.sync_all().map_err(|source| DataError::Io {
                    path: temp_path.display().to_string(),
                    source,
                })
            });
        drop(file);

        let rename_result = write_result.and_then(|()| {
            fs::rename(&temp_path, &final_path).map_err(|source| DataError::Io {
                path: final_path.display().to_string(),
                source,
            })
        });

        if rename_result.is_err() {
            let _ = fs::remove_file(&temp_path);
        }

        rename_result
    }

    /// Write a cache envelope using the current system clock.
    pub fn write_now<T: Serialize>(&self, key: &str, payload: &T) -> Result<(), DataError> {
        self.write(key, payload, current_epoch_secs())
    }

    /// Read a cached payload if present and strictly younger than `ttl_secs`.
    ///
    /// An age equal to `ttl_secs` is considered expired. Missing files return
    /// `Ok(None)`; malformed envelopes return `DataError::CacheCorruption`.
    pub fn read_if_fresh<T: DeserializeOwned>(
        &self,
        key: &str,
        ttl_secs: u64,
        now_epoch_secs: u64,
    ) -> Result<Option<T>, DataError> {
        let path = self.path_for_key(key)?;
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(source) => {
                return Err(DataError::Io {
                    path: path.display().to_string(),
                    source,
                });
            }
        };

        let envelope: CacheEnvelope<T> = serde_json::from_slice(&bytes).map_err(|source| {
            DataError::CacheCorruption(format!(
                "cache file '{}' is not a valid envelope: {source}",
                path.display()
            ))
        })?;

        let age = now_epoch_secs.saturating_sub(envelope.cached_at_epoch_secs);
        if age < ttl_secs {
            Ok(Some(envelope.payload))
        } else {
            Ok(None)
        }
    }

    fn create_temp_file(&self, key: &str) -> Result<(PathBuf, fs::File), DataError> {
        for _ in 0..64 {
            let sequence = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let name = format!(".tmp-{key}-{}-{sequence}", std::process::id());
            let path = self.dir.join(name);
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Ok((path, file)),
                Err(source) if source.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(source) => {
                    return Err(DataError::Io {
                        path: path.display().to_string(),
                        source,
                    });
                }
            }
        }

        Err(DataError::Io {
            path: self.dir.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "unable to allocate unique temporary cache file",
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_cache_key_accepts_safe_and_rejects_unsafe_keys() {
        for good_key in ["player_ABC-123", "events_active", "a9"] {
            assert!(
                validate_cache_key(good_key).is_ok(),
                "expected good key to pass: {good_key:?}"
            );
        }
        for bad_key in ["../x", "a/b", "a\\b", ".hidden", "", "a.b", "a b"] {
            assert!(
                validate_cache_key(bad_key).is_err(),
                "expected bad key to fail: {bad_key:?}"
            );
        }
    }
}

#[cfg(all(test, feature = "native"))]
mod native_tests {
    use std::path::Path;

    use serde::{Deserialize, Serialize};

    use super::*;

    static TEST_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let sequence = TEST_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "bs-data-cache-{label}-{}-{sequence}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Payload {
        label: String,
        count: u32,
    }

    #[test]
    fn atomic_round_trip_overwrite_and_no_temp_leftovers() {
        let temp = TempDir::new("roundtrip");
        let cache_dir = temp.path().join("nested").join("cache");
        let cache = DiskCache::new(&cache_dir);
        let key = "player_ABC-123";

        assert!(
            cache
                .read_if_fresh::<Payload>(key, 60, 100)
                .expect("read missing")
                .is_none()
        );

        let first = Payload {
            label: "first".to_string(),
            count: 1,
        };
        cache.write(key, &first, 100).expect("write first");
        assert_eq!(
            cache
                .read_if_fresh::<Payload>(key, 60, 159)
                .expect("read fresh"),
            Some(first)
        );

        let second = Payload {
            label: "second".to_string(),
            count: 2,
        };
        cache.write(key, &second, 120).expect("overwrite");
        assert_eq!(
            cache
                .read_if_fresh::<Payload>(key, 60, 179)
                .expect("read overwritten"),
            Some(second)
        );
        assert_eq!(
            cache
                .read_if_fresh::<Payload>(key, 60, 180)
                .expect("read expired boundary"),
            None
        );
        assert_eq!(
            cache
                .read_if_fresh::<Payload>(key, 0, 120)
                .expect("zero ttl"),
            None
        );

        let key_path = cache.path_for_key(key).expect("valid key");
        let raw = fs::read_to_string(&key_path).expect("read raw cache file");
        let raw_json: serde_json::Value = serde_json::from_str(&raw).expect("raw JSON");
        assert_eq!(raw_json["cached_at_epoch_secs"], 120);
        assert_eq!(raw_json["payload"]["label"], "second");

        let names: Vec<String> = fs::read_dir(&cache_dir)
            .expect("read cache dir")
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().all(|name| !name.contains(".tmp-")),
            "leftover temp files: {names:?}"
        );
        assert!(names.contains(&format!("{key}.json")));
    }

    #[test]
    fn rejects_path_traversal_and_unsafe_keys() {
        let temp = TempDir::new("keys");
        let cache = DiskCache::new(temp.path());
        let payload = Payload {
            label: "x".to_string(),
            count: 1,
        };

        for bad_key in ["../x", "a/b", "a\\b", ".hidden", "", "a.b", "a b"] {
            assert!(
                validate_cache_key(bad_key).is_err(),
                "expected bad key to fail: {bad_key:?}"
            );
            assert!(cache.path_for_key(bad_key).is_err());
            assert!(cache.write(bad_key, &payload, 1).is_err());
            assert!(cache.read_if_fresh::<Payload>(bad_key, 60, 1).is_err());
        }

        assert!(
            !temp
                .path()
                .parent()
                .expect("parent")
                .join("x.json")
                .exists()
        );
    }

    #[test]
    fn corrupt_cache_returns_corruption_error() {
        let temp = TempDir::new("corrupt");
        let cache = DiskCache::new(temp.path());
        let key = "corrupt_key";
        cache.write(key, &"original", 10).expect("write");
        let path = cache.path_for_key(key).expect("path");
        fs::write(&path, b"not-json").expect("corrupt file");

        assert!(matches!(
            cache.read_if_fresh::<String>(key, 60, 11),
            Err(DataError::CacheCorruption(_))
        ));
    }

    #[test]
    fn current_epoch_secs_is_usable() {
        assert!(current_epoch_secs() > 0);
    }
}

#[cfg(feature = "native")]
use std::path::Path;

use bs_core::{MetaCatalog, validate_meta_catalog};

use crate::dto::normalize_brawler_name;
use crate::error::DataError;

/// Parse, normalize, and validate a meta catalog TOML document.
///
/// Brawler names in both `brawlers` and map `picks` are normalized to canonical
/// Title Case so `content/meta.toml` entries match player brawler names mapped
/// from the official API, where names arrive uppercase (for example `"SHELLY"`).
pub fn parse_meta_catalog(raw: &str) -> Result<MetaCatalog, DataError> {
    let mut catalog: MetaCatalog = toml::from_str(raw).map_err(|source| DataError::Toml {
        path: "content/meta.toml".to_string(),
        source,
    })?;

    for brawler in &mut catalog.brawlers {
        brawler.name = normalize_brawler_name(&brawler.name);
    }
    for map in &mut catalog.maps {
        for pick in &mut map.picks {
            pick.brawler_name = normalize_brawler_name(&pick.brawler_name);
        }
    }

    validate_meta_catalog(&catalog)?;
    Ok(catalog)
}

/// Load, parse, normalize, and validate a meta catalog TOML file.
#[cfg(feature = "native")]
pub fn load_meta_catalog(path: &Path) -> Result<MetaCatalog, DataError> {
    let path_str = path.display().to_string();
    let contents = std::fs::read_to_string(path).map_err(|source| DataError::Io {
        path: path_str.clone(),
        source,
    })?;

    parse_meta_catalog(&contents).map_err(|error| match error {
        DataError::Toml { source, .. } => DataError::Toml {
            path: path_str,
            source,
        },
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use bs_core::CoreError;

    use super::*;

    #[test]
    fn parses_real_workspace_meta_toml() {
        let catalog = parse_meta_catalog(include_str!("../../../content/meta.toml"))
            .expect("parse workspace content/meta.toml");
        assert!(!catalog.brawlers.is_empty());
        assert!(!catalog.maps.is_empty());
        validate_meta_catalog(&catalog).expect("catalog validates");

        assert!(catalog.brawlers.iter().any(|b| b.name == "Spike"));
        assert!(catalog.brawlers.iter().any(|b| b.name == "Nita"));
        assert!(catalog.maps.iter().any(|map| map.mode == "gemGrab"));
        assert!(catalog.maps.iter().any(|map| map.mode == "brawlBall"));
        assert!(catalog.maps.iter().any(|map| map.mode == "knockout"));
        assert!(catalog.maps.iter().any(|map| map.mode == "hotZone"));
    }

    #[test]
    fn workspace_meta_declares_season_52_ranked_pool() {
        let catalog = parse_meta_catalog(include_str!("../../../content/meta.toml"))
            .expect("parse workspace content/meta.toml");
        validate_meta_catalog(&catalog).expect("catalog validates");
        assert_eq!(catalog.ranked_season, Some(52));

        let ranked: Vec<_> = catalog.maps.iter().filter(|map| map.in_ranked).collect();
        assert_eq!(ranked.len(), 24);
        for mode in [
            "gemGrab",
            "brawlBall",
            "heist",
            "bounty",
            "hotZone",
            "knockout",
        ] {
            let count = ranked.iter().filter(|map| map.mode == mode).count();
            assert_eq!(count, 4, "mode {mode} should have 4 Ranked maps");
        }
        for map in &ranked {
            assert!(
                map.picks.len() >= 6,
                "Ranked map '{}' has only {} picks",
                map.map_name,
                map.picks.len()
            );
        }
        assert!(
            catalog
                .maps
                .iter()
                .any(|map| map.map_name == "Goldarm Gulch" && !map.in_ranked)
        );
    }

    #[test]
    fn legacy_toml_catalog_defaults_ranked_fields() {
        let catalog = parse_meta_catalog(
            r#"
[[brawlers]]
name = "Shelly"
tier = "A"
score = 0.8

[[maps]]
map_name = "Legacy Map"
mode = "gemGrab"
picks = [{ brawler_name = "Shelly", score = 0.9 }]
"#,
        )
        .expect("parse legacy catalog without ranked fields");

        assert_eq!(catalog.ranked_season, None);
        assert!(!catalog.maps[0].in_ranked);
    }

    #[test]
    fn legacy_json_catalog_defaults_ranked_fields() {
        let catalog: bs_core::MetaCatalog = serde_json::from_str(
            r#"{
                "brawlers": [{"name": "Shelly", "tier": "A", "score": 0.8}],
                "maps": [{
                    "map_name": "Legacy Map",
                    "mode": "gemGrab",
                    "picks": [{"brawler_name": "Shelly", "score": 0.9}]
                }]
            }"#,
        )
        .expect("deserialize legacy JSON catalog without ranked fields");

        assert_eq!(catalog.ranked_season, None);
        assert!(!catalog.maps[0].in_ranked);
    }

    #[test]
    fn rejects_malformed_toml() {
        assert!(matches!(
            parse_meta_catalog("[[brawlers]\nname = \"Shelly\"\n"),
            Err(DataError::Toml { .. })
        ));
    }

    #[test]
    fn rejects_invalid_and_nan_scores() {
        let invalid = r#"
[[brawlers]]
name = "Shelly"
tier = "S"
score = 1.25
"#;
        assert!(matches!(
            parse_meta_catalog(invalid),
            Err(DataError::Core(CoreError::InvalidMetaConfig(_)))
        ));

        let nan = r#"
[[brawlers]]
name = "Shelly"
tier = "S"
score = nan
"#;
        assert!(matches!(
            parse_meta_catalog(nan),
            Err(DataError::Core(CoreError::NonFiniteScore(_)))
        ));
    }

    #[test]
    fn normalizes_catalog_and_pick_name_casing() {
        let catalog = parse_meta_catalog(
            r#"
[[brawlers]]
name = "sHeLlY"
tier = "S"
score = 0.9

[[maps]]
map_name = "Hard Rock Mine"
mode = "gemGrab"
picks = [{ brawler_name = "SHELLY", score = 0.8 }]
"#,
        )
        .expect("parse normalized catalog");
        assert_eq!(catalog.brawlers[0].name, "Shelly");
        assert_eq!(catalog.maps[0].picks[0].brawler_name, "Shelly");
    }
}

#[cfg(all(test, feature = "native"))]
mod native_tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use bs_core::CoreError;

    use super::*;

    static TEST_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempFile {
        path: PathBuf,
    }

    impl TempFile {
        fn new(label: &str, contents: &str) -> Self {
            let sequence = TEST_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "bs-data-meta-{label}-{}-{sequence}.toml",
                std::process::id()
            ));
            fs::write(&path, contents).expect("write temp TOML");
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn workspace_meta_path() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/meta.toml")
    }

    #[test]
    fn loads_real_workspace_meta_toml_and_validates() {
        let path = workspace_meta_path();
        let catalog = load_meta_catalog(&path).expect("load workspace content/meta.toml");
        assert!(!catalog.brawlers.is_empty());
        assert!(!catalog.maps.is_empty());
        validate_meta_catalog(&catalog).expect("catalog validates");
        assert_eq!(catalog.ranked_season, Some(52));
        assert_eq!(catalog.maps.iter().filter(|map| map.in_ranked).count(), 24);

        assert!(catalog.brawlers.iter().any(|b| b.name == "Spike"));
        assert!(catalog.brawlers.iter().any(|b| b.name == "Nita"));
    }

    #[test]
    fn rejects_malformed_toml_file() {
        let file = TempFile::new("malformed", "[[brawlers]\nname = \"Shelly\"\n");
        match load_meta_catalog(file.path()) {
            Err(DataError::Toml { path, .. }) => {
                assert_eq!(path, file.path().display().to_string())
            }
            other => panic!("expected Toml error, got {other:?}"),
        }
    }

    #[test]
    fn rejects_invalid_and_nan_scores_from_file() {
        let invalid = TempFile::new(
            "invalid-score",
            r#"
[[brawlers]]
name = "Shelly"
tier = "S"
score = 1.25
"#,
        );
        assert!(matches!(
            load_meta_catalog(invalid.path()),
            Err(DataError::Core(CoreError::InvalidMetaConfig(_)))
        ));

        let nan = TempFile::new(
            "nan-score",
            r#"
[[brawlers]]
name = "Shelly"
tier = "S"
score = nan
"#,
        );
        assert!(matches!(
            load_meta_catalog(nan.path()),
            Err(DataError::Core(CoreError::NonFiniteScore(_)))
        ));
    }

    #[test]
    fn normalizes_catalog_and_pick_name_casing_from_file() {
        let file = TempFile::new(
            "casing",
            r#"
[[brawlers]]
name = "sHeLlY"
tier = "S"
score = 0.9

[[maps]]
map_name = "Hard Rock Mine"
mode = "gemGrab"
picks = [{ brawler_name = "SHELLY", score = 0.8 }]
"#,
        );

        let catalog = load_meta_catalog(file.path()).expect("load normalized catalog");
        assert_eq!(catalog.brawlers[0].name, "Shelly");
        assert_eq!(catalog.maps[0].picks[0].brawler_name, "Shelly");
    }

    #[test]
    fn missing_file_returns_io_error() {
        let missing =
            std::env::temp_dir().join(format!("bs-data-missing-meta-{}.toml", std::process::id()));
        assert!(matches!(
            load_meta_catalog(&missing),
            Err(DataError::Io { .. })
        ));
    }
}

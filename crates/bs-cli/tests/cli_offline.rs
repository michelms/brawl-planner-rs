use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use bs_core::{MetaTier, validate_meta_catalog};
use bs_data::load_meta_catalog;

static FIXTURE_COUNTER: AtomicU64 = AtomicU64::new(0);

const FIXTURE_JSON: &str = r##"{
  "tag": "#2PP0",
  "name": "IntegrationTester",
  "trophies": 42000,
  "highestTrophies": 45000,
  "brawlers": [
    {
      "id": 0,
      "name": "SHELLY",
      "power": 6,
      "trophies": 400,
      "highestTrophies": 500,
      "gadgets": [],
      "starPowers": [],
      "gears": []
    },
    {
      "id": 1,
      "name": "SPIKE",
      "power": 11,
      "trophies": 900,
      "highestTrophies": 1000,
      "gadgets": [{"id": 1, "name": "Popping Pimp"}],
      "starPowers": [{"id": 2, "name": "Fertilize"}],
      "gears": [{"id": 3, "name": "Speed Gear"}, {"id": 4, "name": "Health Gear"}],
      "hyperCharges": [{"id": 5, "name": "Hypercharge"}],
      "buffies": {"gadget": true, "starPower": true, "hyperCharge": true}
    },
    {
      "id": 2,
      "name": "KENJI",
      "power": 8,
      "gadgets": [{"id": 6, "name": "Gadget"}],
      "starPowers": [],
      "gears": []
    },
    {
      "id": 3,
      "name": "PIPER",
      "power": 10,
      "gadgets": [{"id": 7, "name": "Gadget"}],
      "starPowers": [{"id": 8, "name": "Star Power"}],
      "gears": [{"id": 9, "name": "Gear 1"}, {"id": 10, "name": "Gear 2"}],
      "hyperCharges": [{"id": 11, "name": "Hypercharge"}],
      "buffies": {"gadget": true, "starPower": true, "hyperCharge": false}
    },
    {
      "id": 4,
      "name": "NITA",
      "power": 11,
      "gadgets": [{"id": 12, "name": "Gadget"}],
      "starPowers": [{"id": 13, "name": "Star Power"}],
      "gears": [{"id": 14, "name": "Gear 1"}],
      "hyperCharges": [],
      "buffies": {"gadget": false, "starPower": false, "hyperCharge": false}
    },
    {
      "id": 5,
      "name": "BROCK",
      "power": 5,
      "gadgets": [],
      "starPowers": [],
      "gears": []
    }
  ]
}
"##;

const BRAWLERS_JSON: &str = r#"{
  "items": [
    {"id": 0, "name": "SHELLY"},
    {"id": 1, "name": "SPIKE"},
    {"id": 20, "name": "BROCK"},
    {"id": 21, "name": "MANDY"}
  ]
}"#;

const PLAN_META_FIXTURE: &str = r##"# Minimal self-contained plan fixture with one unrated brawler.

[[brawlers]]
name = "Shelly"
tier = "B"
score = 0.66
rated = true

[[brawlers]]
name = "Spike"
tier = "S"
score = 0.95
rated = true

[[brawlers]]
name = "Kenji"
tier = "S"
score = 0.92
rated = true

[[brawlers]]
name = "Piper"
tier = "A"
score = 0.84
rated = true

[[brawlers]]
name = "Nita"
tier = "D"
score = 0.28
rated = true

[[brawlers]]
name = "Brock"
tier = "C"
score = 0.50
rated = false
"##;

const SYNC_ROSTER_META: &str = r##"# Minimal self-contained sync-roster fixture.

[[brawlers]]
name = "Shelly"
tier = "B"
score = 0.66

[[brawlers]]
name = "Spike"
tier = "S"
score = 0.95

[[maps]]
map_name = "Hard Rock Mine"
mode = "gemGrab"
picks = [
  { brawler_name = "Spike", score = 0.90 },
  { brawler_name = "Shelly", score = 0.72 },
]
"##;

const APPLY_TIERS_META: &str = r##"# Custom apply-tiers test meta.

[[brawlers]]
name = "Spike"
tier = "B"
score = 0.60
rated = false

[[brawlers]]
name = "8-Bit"
tier = "D"
score = 0.20
rated = false

[[brawlers]]
name = "Mr. P"
tier = "D"
score = 0.20
rated = false

[[brawlers]]
name = "R-T"
tier = "D"
score = 0.20
rated = false

[[brawlers]]
name = "El Primo"
tier = "D"
score = 0.20
rated = false

[[brawlers]]
name = "Jae-Yong"
tier = "D"
score = 0.20
rated = false

[[brawlers]]
name = "Larry & Lawrie"
tier = "C"
score = 0.40
rated = false

[[brawlers]]
name = "Colt"
tier = "B"
score = 0.60
rated = true

[[brawlers]]
name = "Kenji"
tier = "S"
score = 1.00
rated = true

[[brawlers]]
name = "Brock"
tier = "C"
score = 0.40
rated = false

# --- Maps ---
[[maps]]
map_name = "Hard Rock Mine"
mode = "gemGrab"
picks = [
  { brawler_name = "Spike", score = 0.90 },
  { brawler_name = "Colt", score = 0.72 },
]

[[maps]]
map_name = "Center Stage"
mode = "brawlBall"
picks = [
  { brawler_name = "Kenji", score = 0.91 },
  { brawler_name = "Larry & Lawrie", score = 0.55 },
]
"##;

const RANKED_MAPS_META: &str = r##"# Ranked pool CLI fixture with one non-Ranked map and one underleveled pick.
ranked_season = 52

[[brawlers]]
name = "Spike"
tier = "S"
score = 0.95
rated = true

[[brawlers]]
name = "Piper"
tier = "A"
score = 0.84
rated = true

[[maps]]
map_name = "Ranked Gem Map"
mode = "gemGrab"
in_ranked = true
picks = [
  { brawler_name = "Spike", score = 0.80 },
  { brawler_name = "Piper", score = 0.96 },
]

[[maps]]
map_name = "Casual Bounty Map"
mode = "bounty"
in_ranked = false
picks = [
  { brawler_name = "Spike", score = 0.90 },
]
"##;

const APPLY_TIERS_INPUT: &str = r##"# Inline and multi-line tier list comments are ignored.
S+: Spike, 8-Bit
S Tier:
  Mr. P
  R-T, Jae-Yong
S: Kenji

# folded labels
A-: El Primo
F: Larry & Lawrie, Colt
C: MissingNo, Mandy
"##;

fn catalog_brawler<'a>(catalog: &'a bs_core::MetaCatalog, name: &str) -> &'a bs_core::BrawlerMeta {
    catalog
        .brawlers
        .iter()
        .find(|brawler| brawler.name == name)
        .unwrap_or_else(|| panic!("missing brawler {name}"))
}

struct TempFixture {
    path: PathBuf,
}

impl TempFixture {
    fn new(label: &str) -> Self {
        Self::with_contents(label, FIXTURE_JSON)
    }

    fn with_contents(label: &str, contents: &str) -> Self {
        let sequence = FIXTURE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bs-cli-fixture-{label}-{}-{sequence}.json",
            std::process::id()
        ));
        fs::write(&path, contents).expect("write fixture");
        Self { path }
    }

    fn path_str(&self) -> &str {
        self.path.to_str().expect("utf-8 fixture path")
    }
}

struct TempMeta {
    path: PathBuf,
}

impl TempMeta {
    fn new(label: &str, contents: &str) -> Self {
        let sequence = FIXTURE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bs-cli-meta-{label}-{}-{sequence}.toml",
            std::process::id()
        ));
        fs::write(&path, contents).expect("write meta fixture");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn path_str(&self) -> &str {
        self.path.to_str().expect("utf-8 meta path")
    }
}

impl Drop for TempMeta {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn manifest_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn plan_offline_json_exits_zero_and_emits_recommendations() {
    let fixture = TempFixture::new("plan-json");
    let meta = TempMeta::new("plan-json-meta", PLAN_META_FIXTURE);
    let output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--format",
            "json",
            "--coins",
            "5000",
            "--pp",
            "1000",
        ])
        .output()
        .expect("run bs plan");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON stdout");
    assert_eq!(parsed["player_tag"], "2PP0");
    assert_eq!(parsed["budget_coins"], 5000);
    assert_eq!(parsed["budget_pp"], 1000);
    assert_eq!(parsed["strategy"], "resource_efficiency");
    assert_eq!(parsed["ranked_summary"]["diamond_target"], 12);
    let recommendations = parsed["recommendations"]
        .as_array()
        .expect("recommendations array");
    assert!(!recommendations.is_empty());
    assert!(recommendations[0]["brawler_name"].is_string());
    assert!(recommendations[0]["step"].is_string());
    assert!(recommendations[0]["coin_cost"].is_number());
    assert!(recommendations[0]["pp_cost"].is_number());
    assert!(recommendations[0]["affordable_now"].is_boolean());
    assert_eq!(parsed["unrated_count"], 1);
    assert_eq!(parsed["total_owned_steps"], recommendations.len());
    let brock = recommendations
        .iter()
        .find(|item| item["brawler_name"] == "Brock")
        .expect("unrated Brock recommendation");
    assert_eq!(brock["brawler_id"], 5);
    assert_eq!(brock["is_rated"], false);
}

#[test]
fn plan_rated_only_suppresses_unrated_rows_but_default_labels_them() {
    let fixture = TempFixture::new("plan-rated-only");
    let meta = TempMeta::new("plan-rated-only-meta", PLAN_META_FIXTURE);
    let default_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--format",
            "table",
        ])
        .output()
        .expect("run bs plan default");
    assert!(
        default_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&default_output.stderr)
    );
    let default_stdout = String::from_utf8(default_output.stdout).expect("utf-8 stdout");
    assert!(default_stdout.contains("Brock"));
    assert!(default_stdout.contains("Unrated"));
    assert!(default_stdout.contains("Showing"));

    let rated_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--format",
            "table",
            "--rated-only",
        ])
        .output()
        .expect("run bs plan rated only");
    assert!(
        rated_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&rated_output.stderr)
    );
    let rated_stdout = String::from_utf8(rated_output.stdout).expect("utf-8 stdout");
    assert!(!rated_stdout.contains("Brock"));
    assert!(!rated_stdout.contains("Unrated"));
    assert!(rated_stdout.contains("Shelly"));
}

#[test]
fn sync_roster_reports_missing_and_appends_only_missing_unrated_entries() {
    let meta = TempMeta::new("sync-roster", SYNC_ROSTER_META);
    let brawlers = TempFixture::with_contents("brawlers-sync", BRAWLERS_JSON);

    let preview = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "sync-roster",
            "--meta",
            meta.path_str(),
            "--brawlers-json",
            brawlers.path_str(),
        ])
        .output()
        .expect("run bs sync-roster preview");
    assert!(
        preview.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&preview.stderr)
    );
    let preview_stdout = String::from_utf8(preview.stdout).expect("utf-8 stdout");
    assert!(preview_stdout.contains("official_count: 4"));
    assert!(preview_stdout.contains("in_meta: 2"));
    assert!(preview_stdout.contains("missing_count: 2"));
    assert!(preview_stdout.contains("missing: Brock, Mandy"));
    assert!(preview_stdout.contains("Brock"));
    assert!(preview_stdout.contains("Mandy"));
    assert_eq!(
        fs::read_to_string(meta.path()).expect("read preview meta"),
        SYNC_ROSTER_META
    );

    let write = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "sync-roster",
            "--meta",
            meta.path_str(),
            "--brawlers-json",
            brawlers.path_str(),
            "--write",
        ])
        .output()
        .expect("run bs sync-roster write");
    assert!(
        write.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&write.stderr)
    );
    let updated = fs::read_to_string(meta.path()).expect("read updated meta");
    assert!(updated.starts_with(SYNC_ROSTER_META));
    assert!(updated.contains("# Unrated scaffold — update tier/score from live meta"));
    assert!(updated.contains("name = \"Brock\"\ntier = \"C\"\nscore = 0.50\nrated = false"));
    assert!(updated.contains("name = \"Mandy\"\ntier = \"C\"\nscore = 0.50\nrated = false"));
    assert_eq!(
        updated
            .lines()
            .filter(|line| line.trim() == "name = \"Spike\"")
            .count(),
        1
    );
    assert_eq!(
        updated
            .lines()
            .filter(|line| line.trim() == "name = \"Brock\"")
            .count(),
        1
    );
    assert_eq!(
        updated
            .lines()
            .filter(|line| line.trim() == "name = \"Mandy\"")
            .count(),
        1
    );

    let second_write = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "sync-roster",
            "--meta",
            meta.path_str(),
            "--brawlers-json",
            brawlers.path_str(),
            "--write",
        ])
        .output()
        .expect("run bs sync-roster second write");
    assert!(
        second_write.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&second_write.stderr)
    );
    let second_stdout = String::from_utf8(second_write.stdout).expect("utf-8 stdout");
    assert!(second_stdout.contains("missing_count: 0"));
    assert_eq!(
        fs::read_to_string(meta.path()).expect("read meta after second write"),
        updated
    );
    let parent = meta.path().parent().expect("temp dir");
    let file_name = meta
        .path()
        .file_name()
        .and_then(|name| name.to_str())
        .expect("file name");
    let leftover_temp = fs::read_dir(parent)
        .expect("read temp dir")
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&format!(".{file_name}.tmp-"))
        });
    assert!(!leftover_temp, "temporary meta file left behind");
}

#[test]
fn apply_tiers_dry_run_parses_formats_folds_labels_and_leaves_meta_unchanged() {
    let meta = TempMeta::new("apply-tiers-dry", APPLY_TIERS_META);
    let input = TempFixture::with_contents("apply-tiers-dry-input", APPLY_TIERS_INPUT);

    let output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "apply-tiers",
            "--meta",
            meta.path_str(),
            "--input",
            input.path_str(),
            "--source",
            "SpenLC S57",
            "--date",
            "2026-12-27",
        ])
        .output()
        .expect("run bs apply-tiers dry-run");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    assert!(
        stdout.contains("tier_score_map: S -> 1.00, A -> 0.80, B -> 0.60, C -> 0.40, D -> 0.20")
    );
    assert!(stdout.contains("remapped_labels:"));
    assert!(stdout.contains("S+ -> S"));
    assert!(stdout.contains("A- -> A"));
    assert!(stdout.contains("F -> D"));
    assert!(stdout.contains("updated_count: 8"));
    assert!(stdout.contains("already_matching_count: 1"));
    assert!(stdout.contains("still_unrated_in_meta: Brock"));
    assert!(stdout.contains("unrecognized_in_input: Mandy, Missingno"));
    assert_eq!(
        fs::read_to_string(meta.path()).expect("read dry-run meta"),
        APPLY_TIERS_META
    );
}

#[test]
fn apply_tiers_write_updates_ratings_preserves_maps_and_validates() {
    let meta = TempMeta::new("apply-tiers-write", APPLY_TIERS_META);
    let input = TempFixture::with_contents("apply-tiers-write-input", APPLY_TIERS_INPUT);
    let maps_start = APPLY_TIERS_META
        .find("# --- Maps ---")
        .expect("maps marker");
    let maps_section = &APPLY_TIERS_META[maps_start..];

    let output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "apply-tiers",
            "--meta",
            meta.path_str(),
            "--input",
            input.path_str(),
            "--source",
            "SpenLC S57",
            "--date",
            "2026-12-27",
            "--write",
        ])
        .output()
        .expect("run bs apply-tiers write");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    assert!(stdout.contains("updated_count: 8"));
    assert!(stdout.contains("already_matching_count: 1"));

    let updated = fs::read_to_string(meta.path()).expect("read updated meta");
    assert!(updated.starts_with("# Meta tiers source: SpenLC S57 (2026-12-27)\n"));
    assert_eq!(
        updated
            .lines()
            .filter(|line| line.starts_with("# Meta tiers source:"))
            .count(),
        1
    );
    assert!(updated.ends_with(maps_section));
    assert!(updated.contains("name = \"Spike\"\ntier = \"S\"\nscore = 1.00\nrated = true"));

    let catalog = load_meta_catalog(meta.path()).expect("load updated meta");
    validate_meta_catalog(&catalog).expect("validate updated meta");

    for name in ["Spike", "8-Bit", "Mr. P", "R-T", "Jae-Yong", "Kenji"] {
        let brawler = catalog_brawler(&catalog, name);
        assert_eq!(brawler.tier, MetaTier::S, "brawler: {name}");
        assert!((brawler.score - 1.0).abs() < 1e-9, "brawler: {name}");
        assert!(brawler.rated, "brawler: {name}");
    }
    let el_primo = catalog_brawler(&catalog, "El Primo");
    assert_eq!(el_primo.tier, MetaTier::A);
    assert!((el_primo.score - 0.8).abs() < 1e-9);
    assert!(el_primo.rated);

    for name in ["Larry & Lawrie", "Colt"] {
        let brawler = catalog_brawler(&catalog, name);
        assert_eq!(brawler.tier, MetaTier::D, "brawler: {name}");
        assert!((brawler.score - 0.2).abs() < 1e-9, "brawler: {name}");
        assert!(brawler.rated, "brawler: {name}");
    }
    let brock = catalog_brawler(&catalog, "Brock");
    assert_eq!(brock.tier, MetaTier::C);
    assert!((brock.score - 0.4).abs() < 1e-9);
    assert!(!brock.rated);

    let second = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "apply-tiers",
            "--meta",
            meta.path_str(),
            "--input",
            input.path_str(),
            "--source",
            "Updated Source",
            "--date",
            "2026-12-28",
            "--write",
        ])
        .output()
        .expect("run bs apply-tiers second write");
    assert!(
        second.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&second.stderr)
    );
    let second_stdout = String::from_utf8(second.stdout).expect("utf-8 second stdout");
    assert!(second_stdout.contains("updated_count: 0"));
    assert!(second_stdout.contains("already_matching_count: 9"));

    let updated_again = fs::read_to_string(meta.path()).expect("read meta after second write");
    assert!(updated_again.starts_with("# Meta tiers source: Updated Source (2026-12-28)\n"));
    assert_eq!(
        updated_again
            .lines()
            .filter(|line| line.starts_with("# Meta tiers source:"))
            .count(),
        1
    );
    assert!(!updated_again.contains("SpenLC S57"));
    assert!(updated_again.ends_with(maps_section));
    let catalog_again = load_meta_catalog(meta.path()).expect("load meta after second write");
    validate_meta_catalog(&catalog_again).expect("validate meta after second write");

    let parent = meta.path().parent().expect("temp dir");
    let file_name = meta
        .path()
        .file_name()
        .and_then(|name| name.to_str())
        .expect("file name");
    let leftover_temp = fs::read_dir(parent)
        .expect("read temp dir")
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(&format!(".{file_name}.tmp-"))
        });
    assert!(!leftover_temp, "temporary meta file left behind");
}

#[test]
fn apply_tiers_rejects_duplicate_and_malformed_date() {
    let meta = TempMeta::new("apply-tiers-errors", APPLY_TIERS_META);

    let duplicate_input = TempFixture::with_contents("apply-tiers-dup", "S: Spike\nA: spike\n");
    let duplicate = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "apply-tiers",
            "--meta",
            meta.path_str(),
            "--input",
            duplicate_input.path_str(),
            "--source",
            "Test Source",
            "--date",
            "2026-12-27",
        ])
        .output()
        .expect("run duplicate apply-tiers");
    assert!(!duplicate.status.success());
    let duplicate_stderr = String::from_utf8_lossy(&duplicate.stderr);
    assert!(duplicate_stderr.to_lowercase().contains("duplicate"));
    assert!(duplicate_stderr.contains("Spike"));
    assert!(!duplicate_stderr.contains("panicked at"));
    assert_eq!(
        fs::read_to_string(meta.path()).expect("read meta after duplicate"),
        APPLY_TIERS_META
    );

    let valid_input = TempFixture::with_contents("apply-tiers-date-input", "S: Spike\n");
    for bad_date in [
        "2026-13-01",
        "2026-12-32",
        "2026-1-01",
        "2026/12/27",
        "not-a-date",
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_bs"))
            .current_dir(manifest_dir())
            .args([
                "apply-tiers",
                "--meta",
                meta.path_str(),
                "--input",
                valid_input.path_str(),
                "--source",
                "Test Source",
                "--date",
                bad_date,
                "--write",
            ])
            .output()
            .expect("run bad date apply-tiers");
        assert!(!output.status.success(), "bad date should fail: {bad_date}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("--date"), "stderr for {bad_date}: {stderr}");
        assert!(
            stderr.contains("YYYY-MM-DD"),
            "stderr for {bad_date}: {stderr}"
        );
        assert!(!stderr.contains("panicked at"));
        assert_eq!(
            fs::read_to_string(meta.path()).expect("read meta after bad date"),
            APPLY_TIERS_META
        );
    }
}

#[test]
fn maps_offline_markdown_exits_zero_and_prints_map_sections() {
    let fixture = TempFixture::new("maps-md");
    let output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "maps",
            "--player-json",
            fixture.path_str(),
            "--meta",
            "../../content/meta.toml",
            "--top",
            "2",
            "--format",
            "md",
        ])
        .output()
        .expect("run bs maps");

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    assert!(stdout.contains("# Map Recommendations"));
    assert!(stdout.contains("## Hard Rock Mine"));
    assert!(stdout.contains("## Center Stage"));
    assert!(stdout.contains("| Brawler |"));
    assert!(stdout.contains("| Spike |"));
}

#[test]
fn maps_pool_ranked_filters_maps_and_renders_my_tier_and_warnings() {
    let fixture = TempFixture::new("maps-ranked");
    let meta = TempMeta::new("maps-ranked-meta", RANKED_MAPS_META);

    let table_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "maps",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--pool",
            "ranked",
            "--format",
            "table",
        ])
        .output()
        .expect("run bs maps ranked table");
    assert!(
        table_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&table_output.stderr)
    );
    let table = String::from_utf8(table_output.stdout).expect("utf-8 stdout");
    assert!(table.contains("pool=ranked"));
    assert!(table.contains("My Tier"));
    assert!(table.contains("Ranked Gem Map"));
    assert!(!table.contains("Casual Bounty Map"));
    assert!(table.contains("Underleveled top pick: Piper"));
    assert!(table.contains("Power 11 to unlock for Ranked"));

    let json_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "maps",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--pool",
            "ranked",
            "--format",
            "json",
        ])
        .output()
        .expect("run bs maps ranked json");
    assert!(
        json_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&json_output.stderr)
    );
    let stdout = String::from_utf8(json_output.stdout).expect("utf-8 stdout");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid maps JSON");
    assert_eq!(parsed["pool"], "ranked");
    assert_eq!(parsed["mode_summaries"].as_array().map(Vec::len), Some(1));
    let maps = parsed["maps"].as_array().expect("maps array");
    assert_eq!(maps.len(), 1);
    assert_eq!(maps[0]["map_name"], "Ranked Gem Map");
    assert_eq!(maps[0]["in_ranked"], true);
    assert_eq!(maps[0]["picks"][0]["brawler_name"], "Spike");
    assert_eq!(maps[0]["picks"][0]["my_tier"], "S");
    assert_eq!(maps[0]["underleveled_warnings"][0]["brawler_name"], "Piper");
    assert_eq!(
        maps[0]["underleveled_warnings"][0]["ranked_ineligible"],
        true
    );

    let all_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "maps",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--format",
            "json",
        ])
        .output()
        .expect("run bs maps default all json");
    assert!(
        all_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&all_output.stderr)
    );
    let all_stdout = String::from_utf8(all_output.stdout).expect("utf-8 stdout");
    let all_parsed: serde_json::Value = serde_json::from_str(&all_stdout).expect("valid JSON");
    assert_eq!(all_parsed["pool"], "all");
    assert_eq!(all_parsed["maps"].as_array().map(Vec::len), Some(2));
}

#[test]
fn plan_strategy_ranked_renders_readiness_and_reasons_across_formats() {
    let fixture = TempFixture::new("plan-ranked");
    let meta = TempMeta::new("plan-ranked-meta", RANKED_MAPS_META);

    let table_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--strategy",
            "ranked",
            "--format",
            "table",
        ])
        .output()
        .expect("run bs plan ranked table");
    assert!(
        table_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&table_output.stderr)
    );
    let table = String::from_utf8(table_output.stdout).expect("utf-8 stdout");
    assert!(table.contains("Strategy: ranked_efficiency"));
    assert!(table.contains("Ranked Readiness: 2 / 12 Power 11"));
    assert!(table.contains("1/1 modes covered (gemGrab)"));
    assert!(table.contains("Ranked Ready (P11)"));
    assert!(table.contains("A-Tier meta"));
    assert!(table.contains("Strong on 1/1 Ranked maps"));

    let md_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--strategy",
            "ranked",
            "--format",
            "md",
        ])
        .output()
        .expect("run bs plan ranked md");
    assert!(
        md_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&md_output.stderr)
    );
    let md = String::from_utf8(md_output.stdout).expect("utf-8 stdout");
    assert!(md.contains("# Upgrade Plan"));
    assert!(md.contains("- **Strategy:** ranked_efficiency"));
    assert!(md.contains("- **Ranked Readiness:** 2 / 12 Power 11"));
    assert!(md.contains("Ranked Ready (P11)"));
    assert!(md.contains("A-Tier meta"));

    let json_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            meta.path_str(),
            "--strategy",
            "ranked",
            "--format",
            "json",
        ])
        .output()
        .expect("run bs plan ranked json");
    assert!(
        json_output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&json_output.stderr)
    );
    let stdout = String::from_utf8(json_output.stdout).expect("utf-8 stdout");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON stdout");
    assert_eq!(parsed["strategy"], "ranked_efficiency");
    assert_eq!(parsed["ranked_summary"]["p11_count"], 2);
    assert_eq!(parsed["ranked_summary"]["diamond_target"], 12);
    assert_eq!(parsed["ranked_summary"]["modes_covered"], 1);
    assert_eq!(parsed["ranked_summary"]["total_ranked_modes"], 1);
    assert_eq!(
        parsed["ranked_summary"]["mode_coverage"][0]["mode"],
        "gemGrab"
    );
    let recommendations = parsed["recommendations"]
        .as_array()
        .expect("recommendations array");
    let piper = recommendations
        .iter()
        .find(|item| item["brawler_name"] == "Piper")
        .expect("Piper ranked recommendation");
    assert_eq!(piper["step"], "RankedReady");
    assert_eq!(piper["target_power"], 11);
    assert_eq!(piper["ranked_maps_strong"], 1);
    let reasons = piper["reasons"].as_array().expect("Piper reasons");
    assert!(reasons.iter().any(|reason| reason == "A-Tier meta"));
    assert!(
        reasons
            .iter()
            .any(|reason| reason == "Strong on 1/1 Ranked maps")
    );
}

#[test]
fn plan_missing_api_key_exits_nonzero_with_actionable_message() {
    let output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .env_remove("BS_API_KEY")
        .env_remove("BS_API_BASE_URL")
        .args(["plan", "--tag", "#2PP0", "--env-file", "/nonexistent/path"])
        .output()
        .expect("run bs plan missing key");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("BS_API_KEY"));
    assert!(stderr.contains(".env.example"));
    assert!(stderr.contains("developer.brawlstars.com"));
    assert!(stderr.contains("https://bsproxy.royaleapi.dev/v1"));
    assert!(stderr.contains("45.79.218.79"));
    assert!(!stderr.contains("panicked at"));
}

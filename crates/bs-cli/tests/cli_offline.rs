use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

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
    let output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            "../../content/meta.toml",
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
    let default_output = Command::new(env!("CARGO_BIN_EXE_bs"))
        .current_dir(manifest_dir())
        .args([
            "plan",
            "--player-json",
            fixture.path_str(),
            "--meta",
            "../../content/meta.toml",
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
            "../../content/meta.toml",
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
    let workspace_meta =
        fs::read_to_string(manifest_dir().join("../../content/meta.toml")).expect("read meta.toml");
    let meta = TempMeta::new("sync-roster", &workspace_meta);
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
    assert!(preview_stdout.contains("Brock"));
    assert!(preview_stdout.contains("Mandy"));
    assert_eq!(
        fs::read_to_string(meta.path()).expect("read preview meta"),
        workspace_meta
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
    assert!(updated.starts_with(&workspace_meta));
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

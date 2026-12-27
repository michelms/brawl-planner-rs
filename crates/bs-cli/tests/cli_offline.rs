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
    }
  ]
}
"##;

struct TempFixture {
    path: PathBuf,
}

impl TempFixture {
    fn new(label: &str) -> Self {
        let sequence = FIXTURE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bs-cli-fixture-{label}-{}-{sequence}.json",
            std::process::id()
        ));
        fs::write(&path, FIXTURE_JSON).expect("write fixture");
        Self { path }
    }

    fn path_str(&self) -> &str {
        self.path.to_str().expect("utf-8 fixture path")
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

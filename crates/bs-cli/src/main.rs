mod env;
mod format;
mod tiers;

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bs_core::{MapPool, MetaCatalog, PlayerProfile, UpgradeConfig, UpgradeStrategy};
use bs_data::{
    BrawlApiClient, BrawlApiClientConfig, BrawlClient, BrawlClientConfig, BrawlerInfoDto,
    DataError, EventRotationItemDto, load_meta_catalog, normalize_brawler_name,
    parse_brawlers_json, parse_events_rotation_json,
};
use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::env::{
    ALLOWED_ORIGINS_ENV, API_BASE_URL_ENV, API_KEY_ENV, DEFAULT_API_BASE_URL, EnvLoadError,
    load_dotenv_optional, resolve_setting,
};
use crate::format::{
    ActiveEventEntry, ActiveEventsReport, MapReportEntry, MapsReport, OutputFormat, PlanReport,
    TrophySummary, render_active, render_maps, render_plan,
};

#[derive(Debug, Parser)]
#[command(
    name = "bs",
    version,
    about = "Brawl Stars account planning CLI",
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Rank the next actionable upgrades for a player account.
    Plan(PlanArgs),
    /// Recommend ready-now owned picks per map/mode.
    Maps(MapsArgs),
    /// Cross-reference the active event rotation with the meta catalog.
    Active(ActiveArgs),
    /// Diff official brawlers against the meta catalog and optionally scaffold missing ones.
    SyncRoster(SyncRosterArgs),
    /// Apply a plain-text tier list to brawler ratings in meta.toml.
    ApplyTiers(ApplyTiersArgs),
    /// Serve the Axum 0.8 web app and JSON API.
    Serve(ServeArgs),
}

#[derive(Debug, Clone, Args)]
struct CommonArgs {
    /// Path to the meta catalog TOML file.
    #[arg(long, default_value = "content/meta.toml")]
    meta: PathBuf,

    /// Optional .env file loaded without mutating the process environment.
    #[arg(long, default_value = ".env")]
    env_file: PathBuf,

    /// Directory for the atomic HTTP cache.
    #[arg(long, default_value = ".cache")]
    cache_dir: PathBuf,

    /// Brawl Stars API base URL (env BS_API_BASE_URL, fallback .env).
    #[arg(long, env = "BS_API_BASE_URL")]
    base_url: Option<String>,

    /// Bypass fresh disk cache entries.
    #[arg(long)]
    refresh: bool,

    /// Output format.
    #[arg(long, value_enum, default_value = "table")]
    format: OutputFormat,
}

#[derive(Debug, Args)]
struct PlanArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Player tag (required unless --player-json is supplied).
    #[arg(long)]
    tag: Option<String>,

    /// Offline player JSON fixture (no API key required).
    #[arg(long)]
    player_json: Option<PathBuf>,

    /// Upgrade ranking strategy (resource or ranked).
    #[arg(long, value_enum, default_value = "resource")]
    strategy: PlanStrategyArg,

    /// Optional coin budget.
    #[arg(long)]
    coins: Option<u32>,

    /// Optional Power Point budget.
    #[arg(long)]
    pp: Option<u32>,

    /// Weight applied to coin cost in ROI ranking.
    #[arg(long, default_value_t = 1.0)]
    coin_weight: f64,

    /// Weight applied to Power Point cost in ROI ranking.
    #[arg(long, default_value_t = 2.0)]
    pp_weight: f64,

    /// Suppress buffie upgrade recommendations.
    #[arg(long)]
    no_buffies: bool,

    /// Exclude owned brawlers that are not rated in the meta catalog.
    #[arg(long)]
    rated_only: bool,

    /// Maximum recommendations to show (0 shows all).
    #[arg(long, default_value_t = 15)]
    top: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum PlanStrategyArg {
    Resource,
    Ranked,
}

impl From<PlanStrategyArg> for UpgradeStrategy {
    fn from(value: PlanStrategyArg) -> Self {
        match value {
            PlanStrategyArg::Resource => Self::ResourceEfficiency,
            PlanStrategyArg::Ranked => Self::RankedEfficiency,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum PoolArg {
    All,
    Ranked,
}

impl From<PoolArg> for MapPool {
    fn from(value: PoolArg) -> Self {
        match value {
            PoolArg::All => Self::All,
            PoolArg::Ranked => Self::Ranked,
        }
    }
}

#[derive(Debug, Args)]
struct MapsArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Player tag (required unless --player-json is supplied).
    #[arg(long)]
    tag: Option<String>,

    /// Offline player JSON fixture (no API key required).
    #[arg(long)]
    player_json: Option<PathBuf>,

    /// Map pool to evaluate (all or ranked).
    #[arg(long, value_enum, default_value = "all")]
    pool: PoolArg,

    /// Optional case-insensitive mode filter (for example gemGrab).
    #[arg(long)]
    mode: Option<String>,

    /// Ready-now picks per map.
    #[arg(long, default_value_t = 3)]
    top: usize,

    /// Filter maps to events currently active in the rotation.
    #[arg(long)]
    active_only: bool,

    /// Offline events rotation JSON fixture for --active-only.
    #[arg(long)]
    events_json: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct ActiveArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Offline events rotation JSON fixture (no API key required).
    #[arg(long)]
    events_json: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct SyncRosterArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Offline /brawlers JSON fixture (no API key required).
    #[arg(long)]
    brawlers_json: Option<PathBuf>,

    /// Append missing official brawlers to the meta file as unrated placeholders.
    #[arg(long)]
    write: bool,
}

#[derive(Debug, Args)]
struct ApplyTiersArgs {
    /// Path to the meta catalog TOML file.
    #[arg(long, default_value = "content/meta.toml")]
    meta: PathBuf,

    /// Plain-text tier list file.
    #[arg(long)]
    input: PathBuf,

    /// Source label written into the meta header comment.
    #[arg(long)]
    source: String,

    /// Tier list date in YYYY-MM-DD format.
    #[arg(long)]
    date: String,

    /// Write changes atomically instead of dry-run.
    #[arg(long)]
    write: bool,
}

#[derive(Debug, Args)]
struct ServeArgs {
    #[command(flatten)]
    common: CommonArgs,

    /// Host/IP to bind the web server to.
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// Port to bind the web server to.
    #[arg(long, default_value_t = 8501)]
    port: u16,
}

static SYNC_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug)]
enum CliError {
    Env(EnvLoadError),
    Data(DataError),
    Io {
        path: String,
        source: std::io::Error,
    },
    InvalidInput(String),
    MissingApiKey(String),
    Server(std::io::Error),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Env(error) => write!(f, "{error}"),
            Self::Data(error) => write!(f, "{error}"),
            Self::Io { path, source } => write!(f, "I/O error for '{path}': {source}"),
            Self::InvalidInput(message) => write!(f, "invalid input: {message}"),
            Self::MissingApiKey(message) => write!(f, "{message}"),
            Self::Server(source) => write!(f, "server error: {source}"),
        }
    }
}

impl std::error::Error for CliError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Env(error) => Some(error),
            Self::Data(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            Self::Server(source) => Some(source),
            Self::InvalidInput(_) | Self::MissingApiKey(_) => None,
        }
    }
}

impl From<EnvLoadError> for CliError {
    fn from(error: EnvLoadError) -> Self {
        Self::Env(error)
    }
}

impl From<DataError> for CliError {
    fn from(error: DataError) -> Self {
        Self::Data(error)
    }
}

impl From<bs_core::CoreError> for CliError {
    fn from(error: bs_core::CoreError) -> Self {
        Self::Data(DataError::from(error))
    }
}

struct LoadedPlayer {
    profile: PlayerProfile,
    trophy_summary: TrophySummary,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    run(cli).await?;
    Ok(())
}

async fn run(cli: Cli) -> Result<(), CliError> {
    match cli.command {
        Commands::Plan(args) => run_plan(args).await,
        Commands::Maps(args) => run_maps(args).await,
        Commands::Active(args) => run_active(args).await,
        Commands::SyncRoster(args) => run_sync_roster(args).await,
        Commands::ApplyTiers(args) => tiers::run_apply_tiers(
            &args.meta,
            &args.input,
            &args.source,
            &args.date,
            args.write,
        ),
        Commands::Serve(args) => run_serve(args).await,
    }
}

fn validate_weights(coin_weight: f64, pp_weight: f64) -> Result<(), CliError> {
    if !coin_weight.is_finite() || !pp_weight.is_finite() {
        return Err(CliError::InvalidInput(
            "--coin-weight and --pp-weight must be finite numbers".to_string(),
        ));
    }
    if coin_weight < 0.0 || pp_weight < 0.0 {
        return Err(CliError::InvalidInput(
            "--coin-weight and --pp-weight must be non-negative".to_string(),
        ));
    }
    Ok(())
}

fn load_env_map(path: &Path) -> Result<BTreeMap<String, String>, CliError> {
    Ok(load_dotenv_optional(path)?)
}

fn resolve_base_url(common: &CommonArgs, env_map: &BTreeMap<String, String>) -> String {
    if let Some(value) = common
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return value.to_string();
    }

    resolve_setting(API_BASE_URL_ENV, |key| std::env::var(key).ok(), env_map)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_API_BASE_URL.to_string())
}

fn missing_api_key_message() -> String {
    "Missing BS_API_KEY. Set BS_API_KEY in your environment or in .env (copy .env.example as a template). \
     Create a developer API key at https://developer.brawlstars.com. For the proxy base URL \
     https://bsproxy.royaleapi.dev/v1, whitelist IP 45.79.218.79 in the developer portal."
        .to_string()
}

fn resolve_api_key(env_map: &BTreeMap<String, String>) -> Result<String, CliError> {
    let value = resolve_setting(API_KEY_ENV, |key| std::env::var(key).ok(), env_map)
        .map(|raw| raw.trim().to_string())
        .filter(|raw| !raw.is_empty());
    match value {
        Some(key) => Ok(key),
        None => Err(CliError::MissingApiKey(missing_api_key_message())),
    }
}

fn build_brawl_client(
    common: &CommonArgs,
    env_map: &BTreeMap<String, String>,
) -> Result<BrawlClient, CliError> {
    let base_url = resolve_base_url(common, env_map);
    let api_key = resolve_api_key(env_map)?;
    let config = BrawlClientConfig {
        base_url,
        api_key,
        cache_dir: common.cache_dir.clone(),
        player_ttl_secs: 300,
        static_ttl_secs: 86_400,
    };
    Ok(BrawlClient::new(config)?)
}

fn load_player_fixture(path: &Path) -> Result<LoadedPlayer, CliError> {
    let bytes = fs::read(path).map_err(|source| CliError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let profile = bs_data::brawl_client::parse_player_json(&bytes)?;
    let trophy_summary = match serde_json::from_slice::<bs_data::PlayerDto>(&bytes) {
        Ok(dto) => TrophySummary {
            brawlers_owned: dto.brawlers.len(),
            trophies: Some(dto.trophies),
            highest_trophies: Some(dto.highest_trophies),
        },
        Err(_) => TrophySummary {
            brawlers_owned: profile.brawlers.len(),
            trophies: None,
            highest_trophies: None,
        },
    };
    Ok(LoadedPlayer {
        profile,
        trophy_summary,
    })
}

async fn load_player_live(
    tag: &str,
    common: &CommonArgs,
    env_map: &BTreeMap<String, String>,
) -> Result<LoadedPlayer, CliError> {
    let client = build_brawl_client(common, env_map)?;
    let profile = client.fetch_player(tag, common.refresh).await?;
    let trophy_summary = TrophySummary {
        brawlers_owned: profile.brawlers.len(),
        trophies: None,
        highest_trophies: None,
    };
    Ok(LoadedPlayer {
        profile,
        trophy_summary,
    })
}

fn load_events_fixture(path: &Path) -> Result<Vec<EventRotationItemDto>, CliError> {
    let bytes = fs::read(path).map_err(|source| CliError::Io {
        path: path.display().to_string(),
        source,
    })?;
    Ok(parse_events_rotation_json(&bytes)?)
}

fn meta_has_picks(meta: &MetaCatalog, mode: &str, map_name: &str) -> bool {
    meta.maps.iter().any(|map| {
        map.mode.eq_ignore_ascii_case(mode.trim())
            && map.map_name.eq_ignore_ascii_case(map_name.trim())
            && !map.picks.is_empty()
    })
}

async fn run_plan(args: PlanArgs) -> Result<(), CliError> {
    validate_weights(args.coin_weight, args.pp_weight)?;

    if args.tag.is_none() && args.player_json.is_none() {
        return Err(CliError::InvalidInput(
            "bs plan requires either --tag <TAG> or --player-json <PATH>".to_string(),
        ));
    }

    let env_map = load_env_map(&args.common.env_file)?;
    if args.player_json.is_none() {
        let _ = resolve_api_key(&env_map)?;
    }

    let meta = load_meta_catalog(&args.common.meta)?;

    let loaded = match &args.player_json {
        Some(path) => load_player_fixture(path)?,
        None => match args.tag.as_deref() {
            Some(tag) => load_player_live(tag, &args.common, &env_map).await?,
            None => {
                return Err(CliError::InvalidInput(
                    "bs plan requires either --tag <TAG> or --player-json <PATH>".to_string(),
                ));
            }
        },
    };

    let strategy = UpgradeStrategy::from(args.strategy);
    let config = UpgradeConfig {
        coin_weight: args.coin_weight,
        pp_weight: args.pp_weight,
        owned_coins: args.coins,
        owned_pp: args.pp,
        include_buffies: !args.no_buffies,
        include_unrated: !args.rated_only,
        unrated_score: 0.5,
        strategy,
    };
    let ranked_summary = bs_core::ranked_readiness_summary(&loaded.profile, &meta);
    let all_recommendations = bs_core::rank_upgrades(&loaded.profile, &meta, &config)?;
    let total_owned_steps = all_recommendations.len();
    let unrated_count = all_recommendations
        .iter()
        .filter(|recommendation| !recommendation.is_rated)
        .count();
    let recommendations = if args.top == 0 {
        all_recommendations
    } else {
        all_recommendations
            .into_iter()
            .take(args.top)
            .collect::<Vec<_>>()
    };

    let report = PlanReport {
        player_tag: loaded.profile.player_tag.clone(),
        player_name: loaded.profile.name.clone(),
        trophy_summary: loaded.trophy_summary,
        meta_path: args.common.meta.display().to_string(),
        budget_coins: args.coins,
        budget_pp: args.pp,
        coin_weight: args.coin_weight,
        pp_weight: args.pp_weight,
        include_buffies: !args.no_buffies,
        include_unrated: !args.rated_only,
        unrated_count,
        total_owned_steps,
        strategy,
        ranked_summary,
        recommendations,
    };

    print!("{}", render_plan(&report, args.common.format));
    Ok(())
}

async fn run_maps(args: MapsArgs) -> Result<(), CliError> {
    if args.tag.is_none() && args.player_json.is_none() {
        return Err(CliError::InvalidInput(
            "bs maps requires either --tag <TAG> or --player-json <PATH>".to_string(),
        ));
    }

    let env_map = load_env_map(&args.common.env_file)?;
    let needs_network_player = args.player_json.is_none();
    let needs_network_events = args.active_only && args.events_json.is_none();
    if needs_network_player || needs_network_events {
        let _ = resolve_api_key(&env_map)?;
    }

    let meta = load_meta_catalog(&args.common.meta)?;

    let loaded = match &args.player_json {
        Some(path) => load_player_fixture(path)?,
        None => match args.tag.as_deref() {
            Some(tag) => load_player_live(tag, &args.common, &env_map).await?,
            None => {
                return Err(CliError::InvalidInput(
                    "bs maps requires either --tag <TAG> or --player-json <PATH>".to_string(),
                ));
            }
        },
    };

    let mut selected_maps = meta.maps.clone();
    let mut active_event_flag = None;

    if args.active_only {
        let rotation = if let Some(path) = &args.events_json {
            load_events_fixture(path)?
        } else {
            let client = build_brawl_client(&args.common, &env_map)?;
            client.fetch_event_rotation(args.common.refresh).await?
        };

        let live_events: HashSet<(String, String)> = rotation
            .iter()
            .map(|item| {
                (
                    item.event.mode.to_ascii_lowercase(),
                    item.event.map.to_ascii_lowercase(),
                )
            })
            .collect();

        selected_maps.retain(|map| {
            live_events.contains(&(
                map.mode.to_ascii_lowercase(),
                map.map_name.to_ascii_lowercase(),
            ))
        });

        if selected_maps.is_empty() {
            eprintln!(
                "warning: no active events from the rotation match maps in {} (the starter meta snapshot may be out of date); showing no maps.",
                args.common.meta.display()
            );
        }

        active_event_flag = Some(true);
    }

    let pool = MapPool::from(args.pool);
    let filtered_meta = MetaCatalog {
        ranked_season: meta.ranked_season,
        brawlers: meta.brawlers.clone(),
        maps: selected_maps,
    };

    let recommendations = bs_core::recommend_by_map_mode_with_pool(
        &loaded.profile,
        &filtered_meta,
        args.mode.as_deref(),
        args.top,
        pool,
    )?;
    let mut mode_summaries = bs_core::summarize_modes(&loaded.profile, &filtered_meta, pool, 5)?;
    if let Some(mode_filter) = &args.mode {
        let needle = mode_filter.trim();
        if !needle.is_empty() {
            mode_summaries.retain(|summary| summary.mode.eq_ignore_ascii_case(needle));
        }
    }
    let maps = recommendations
        .into_iter()
        .map(|recommendation| MapReportEntry {
            recommendation,
            active_event: active_event_flag,
        })
        .collect::<Vec<_>>();

    let report = MapsReport {
        player_tag: loaded.profile.player_tag.clone(),
        player_name: loaded.profile.name.clone(),
        meta_path: args.common.meta.display().to_string(),
        active_only: args.active_only,
        mode_filter: args.mode.clone(),
        pool,
        mode_summaries,
        maps,
    };

    print!("{}", render_maps(&report, args.common.format));
    Ok(())
}

async fn run_active(args: ActiveArgs) -> Result<(), CliError> {
    let env_map = load_env_map(&args.common.env_file)?;
    if args.events_json.is_none() {
        let _ = resolve_api_key(&env_map)?;
    }

    let meta = load_meta_catalog(&args.common.meta)?;

    let rotation = if let Some(path) = &args.events_json {
        load_events_fixture(path)?
    } else {
        let client = build_brawl_client(&args.common, &env_map)?;
        client.fetch_event_rotation(args.common.refresh).await?
    };

    let events = rotation
        .into_iter()
        .map(|item| ActiveEventEntry {
            mode: item.event.mode.clone(),
            map_name: item.event.map.clone(),
            start_time: item.start_time,
            end_time: item.end_time,
            in_meta: meta_has_picks(&meta, &item.event.mode, &item.event.map),
        })
        .collect::<Vec<_>>();

    let report = ActiveEventsReport {
        meta_path: args.common.meta.display().to_string(),
        events,
    };

    print!("{}", render_active(&report, args.common.format));
    Ok(())
}

fn load_brawlers_fixture(path: &Path) -> Result<Vec<BrawlerInfoDto>, CliError> {
    let bytes = fs::read(path).map_err(|source| CliError::Io {
        path: path.display().to_string(),
        source,
    })?;
    Ok(parse_brawlers_json(&bytes)?)
}

fn official_brawler_names(brawlers: &[BrawlerInfoDto]) -> Vec<String> {
    let mut names: Vec<String> = brawlers
        .iter()
        .map(|brawler| normalize_brawler_name(&brawler.name))
        .filter(|name| !name.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}

fn escape_toml_basic_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn atomic_write_file(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("meta.toml");

    for _ in 0..64 {
        let sequence = SYNC_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = parent.join(format!(
            ".{file_name}.tmp-{}-{sequence}",
            std::process::id()
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
        {
            Ok(mut file) => {
                let write_result = file
                    .write_all(bytes)
                    .map_err(|source| CliError::Io {
                        path: temp_path.display().to_string(),
                        source,
                    })
                    .and_then(|()| {
                        file.sync_all().map_err(|source| CliError::Io {
                            path: temp_path.display().to_string(),
                            source,
                        })
                    });
                drop(file);

                let rename_result = write_result.and_then(|()| {
                    fs::rename(&temp_path, path).map_err(|source| CliError::Io {
                        path: path.display().to_string(),
                        source,
                    })
                });
                if rename_result.is_err() {
                    let _ = fs::remove_file(&temp_path);
                }
                return rename_result;
            }
            Err(source) if source.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(CliError::Io {
                    path: temp_path.display().to_string(),
                    source,
                });
            }
        }
    }

    Err(CliError::Io {
        path: path.display().to_string(),
        source: std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "unable to allocate unique temporary meta file",
        ),
    })
}

fn append_unrated_brawlers(path: &Path, missing: &[String]) -> Result<(), CliError> {
    let existing = fs::read_to_string(path).map_err(|source| CliError::Io {
        path: path.display().to_string(),
        source,
    })?;
    let mut appended = String::new();
    if !existing.is_empty() && !existing.ends_with('\n') {
        appended.push('\n');
    }
    for name in missing {
        appended.push_str("\n# Unrated scaffold — update tier/score from live meta\n\n");
        appended.push_str("[[brawlers]]\n");
        appended.push_str(&format!("name = \"{}\"\n", escape_toml_basic_string(name)));
        appended.push_str("tier = \"C\"\nscore = 0.50\nrated = false\n");
    }
    let combined = format!("{existing}{appended}");
    atomic_write_file(path, combined.as_bytes())
}

async fn run_sync_roster(args: SyncRosterArgs) -> Result<(), CliError> {
    let env_map = load_env_map(&args.common.env_file)?;
    let meta = load_meta_catalog(&args.common.meta)?;

    let official_brawlers = if let Some(path) = &args.brawlers_json {
        load_brawlers_fixture(path)?
    } else {
        let client = build_brawl_client(&args.common, &env_map)?;
        client.fetch_brawlers(args.common.refresh).await?
    };

    let official_names = official_brawler_names(&official_brawlers);
    let meta_names: HashSet<String> = meta
        .brawlers
        .iter()
        .map(|brawler| brawler.name.to_ascii_lowercase())
        .collect();
    let missing: Vec<String> = official_names
        .iter()
        .filter(|name| !meta_names.contains(&name.to_ascii_lowercase()))
        .cloned()
        .collect();
    let in_meta = official_names.len().saturating_sub(missing.len());

    println!("official_count: {}", official_names.len());
    println!("in_meta: {in_meta}");
    println!("missing_count: {}", missing.len());
    if missing.is_empty() {
        println!("missing: (none)");
    } else {
        println!("missing: {}", missing.join(", "));
    }

    if args.write && !missing.is_empty() {
        append_unrated_brawlers(&args.common.meta, &missing)?;
    }

    Ok(())
}

fn load_allowed_origins(env_map: &BTreeMap<String, String>) -> Vec<String> {
    resolve_setting(ALLOWED_ORIGINS_ENV, |key| std::env::var(key).ok(), env_map)
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|origin| !origin.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
}

async fn resolve_bind_addr(host: &str, port: u16) -> Result<SocketAddr, CliError> {
    let mut addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|source| {
            CliError::InvalidInput(format!("invalid listen address {host}:{port}: {source}"))
        })?;
    addrs.next().ok_or_else(|| {
        CliError::InvalidInput(format!("could not resolve listen address {host}:{port}"))
    })
}

async fn run_serve(args: ServeArgs) -> Result<(), CliError> {
    let env_map = load_env_map(&args.common.env_file)?;
    let base_url = resolve_base_url(&args.common, &env_map);
    let api_key = resolve_api_key(&env_map)?;
    let meta = load_meta_catalog(&args.common.meta)?;

    let client = BrawlClient::new(BrawlClientConfig {
        base_url,
        api_key,
        cache_dir: args.common.cache_dir.clone(),
        player_ttl_secs: bs_api::DEFAULT_PLAYER_TTL_SECS,
        static_ttl_secs: bs_api::DEFAULT_EVENTS_TTL_SECS,
    })?;
    let data_source = Arc::new(bs_api::BrawlDataSource::new(client));

    let brawlapi_config = BrawlApiClientConfig {
        cache_dir: args.common.cache_dir.clone(),
        ..BrawlApiClientConfig::default()
    };
    let brawlapi_client = BrawlApiClient::new(brawlapi_config)?;
    let icon_source = Arc::new(bs_api::BrawlIconDataSource::new(brawlapi_client));
    let state = Arc::new(
        bs_api::AppState::new(Arc::new(meta), None, data_source).with_icon_source(icon_source),
    );
    let allowed_origins = load_allowed_origins(&env_map);
    let addr = resolve_bind_addr(&args.host, args.port).await?;

    bs_api::serve(addr, state, &allowed_origins)
        .await
        .map_err(CliError::Server)
}

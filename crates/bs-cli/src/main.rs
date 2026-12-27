mod env;
mod format;

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use bs_core::{MetaCatalog, PlayerProfile, UpgradeConfig};
use bs_data::{
    BrawlClient, BrawlClientConfig, DataError, EventRotationItemDto, load_meta_catalog,
    parse_events_rotation_json,
};
use clap::{Args, Parser, Subcommand};

use crate::env::{
    API_BASE_URL_ENV, API_KEY_ENV, DEFAULT_API_BASE_URL, EnvLoadError, load_dotenv_optional,
    resolve_setting,
};
use crate::format::{
    ActiveEventEntry, ActiveEventsReport, MapReportEntry, MapsReport, OutputFormat, PlanReport,
    TrophySummary, render_active, render_maps, render_plan,
};

#[derive(Debug, Parser)]
#[command(name = "bs", version, about = "Brawl Stars account planning CLI")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Rank the next actionable upgrades for a player account.
    Plan(PlanArgs),
    /// Recommend ready-now owned picks per map/mode.
    Maps(MapsArgs),
    /// Cross-reference the active event rotation with the meta catalog.
    Active(ActiveArgs),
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

    /// Maximum recommendations to show (0 shows all).
    #[arg(long, default_value_t = 15)]
    top: usize,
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
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Env(error) => write!(f, "{error}"),
            Self::Data(error) => write!(f, "{error}"),
            Self::Io { path, source } => write!(f, "I/O error for '{path}': {source}"),
            Self::InvalidInput(message) => write!(f, "invalid input: {message}"),
            Self::MissingApiKey(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for CliError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Env(error) => Some(error),
            Self::Data(error) => Some(error),
            Self::Io { source, .. } => Some(source),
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

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    run(cli).await?;
    Ok(())
}

async fn run(cli: Cli) -> Result<(), CliError> {
    let Some(command) = cli.command else {
        println!("bs workspace ready");
        return Ok(());
    };
    match command {
        Commands::Plan(args) => run_plan(args).await,
        Commands::Maps(args) => run_maps(args).await,
        Commands::Active(args) => run_active(args).await,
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

    let config = UpgradeConfig {
        coin_weight: args.coin_weight,
        pp_weight: args.pp_weight,
        owned_coins: args.coins,
        owned_pp: args.pp,
        include_buffies: !args.no_buffies,
    };
    let all_recommendations = bs_core::rank_upgrades(&loaded.profile, &meta, &config)?;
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

    if let Some(mode_filter) = &args.mode {
        let needle = mode_filter.trim();
        selected_maps.retain(|map| map.mode.eq_ignore_ascii_case(needle));
    }

    let filtered_meta = MetaCatalog {
        brawlers: meta.brawlers.clone(),
        maps: selected_maps,
    };

    let recommendations =
        bs_core::recommend_by_map_mode(&loaded.profile, &filtered_meta, args.top)?;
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

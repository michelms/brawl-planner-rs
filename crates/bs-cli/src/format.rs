//! Pure output renderers for table, JSON, and Markdown formats.

use bs_core::{
    MapPool, MapRecommendation, ModeRankedSummary, RankedReadinessSummary, UpgradeRecommendation,
    UpgradeStepKind, UpgradeStrategy,
};
use clap::ValueEnum;
use serde::Serialize;

/// Output format selected by `--format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    Table,
    Json,
    Md,
}

/// Player trophy summary shown in reports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TrophySummary {
    pub brawlers_owned: usize,
    pub trophies: Option<u32>,
    pub highest_trophies: Option<u32>,
}

/// Structured upgrade plan report.
#[derive(Debug, Clone, Serialize)]
pub struct PlanReport {
    pub player_tag: String,
    pub player_name: String,
    pub trophy_summary: TrophySummary,
    pub meta_path: String,
    pub budget_coins: Option<u32>,
    pub budget_pp: Option<u32>,
    pub coin_weight: f64,
    pub pp_weight: f64,
    pub include_buffies: bool,
    pub include_unrated: bool,
    pub unrated_count: usize,
    pub total_owned_steps: usize,
    pub strategy: UpgradeStrategy,
    pub ranked_summary: RankedReadinessSummary,
    pub recommendations: Vec<UpgradeRecommendation>,
}

/// One map recommendation, optionally tagged with live-event state.
#[derive(Debug, Clone, Serialize)]
pub struct MapReportEntry {
    #[serde(flatten)]
    pub recommendation: MapRecommendation,
    pub active_event: Option<bool>,
}

/// Structured map recommendations report.
#[derive(Debug, Clone, Serialize)]
pub struct MapsReport {
    pub player_tag: String,
    pub player_name: String,
    pub meta_path: String,
    pub active_only: bool,
    pub mode_filter: Option<String>,
    pub pool: MapPool,
    pub mode_summaries: Vec<ModeRankedSummary>,
    pub maps: Vec<MapReportEntry>,
}

/// One active rotation event cross-referenced with the meta catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActiveEventEntry {
    pub mode: String,
    pub map_name: String,
    pub start_time: String,
    pub end_time: String,
    pub in_meta: bool,
}

/// Structured active-events report.
#[derive(Debug, Clone, Serialize)]
pub struct ActiveEventsReport {
    pub meta_path: String,
    pub events: Vec<ActiveEventEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Align {
    Left,
    Right,
}

fn single_line(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            other => other,
        })
        .collect()
}

fn escape_md(value: &str) -> String {
    single_line(value).replace('|', "\\|")
}

fn pad_cell(value: &str, width: usize, align: Align) -> String {
    let value = single_line(value);
    let len = value.chars().count();
    let padding = width.saturating_sub(len);
    match align {
        Align::Left => format!("{value}{}", " ".repeat(padding)),
        Align::Right => format!("{}{value}", " ".repeat(padding)),
    }
}

fn render_table(headers: &[&str], rows: &[Vec<String>], aligns: &[Align]) -> String {
    let mut widths: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (index, cell) in row.iter().enumerate() {
            if let Some(width) = widths.get_mut(index) {
                *width = (*width).max(cell.chars().count());
            }
        }
    }

    let header_line = headers
        .iter()
        .enumerate()
        .map(|(index, header)| {
            let width = widths.get(index).copied().unwrap_or(header.chars().count());
            pad_cell(header, width, Align::Left)
        })
        .collect::<Vec<_>>()
        .join("  ");

    let separator_line = widths
        .iter()
        .map(|width| "-".repeat(*width))
        .collect::<Vec<_>>()
        .join("  ");

    let mut out = String::new();
    out.push_str(&header_line);
    out.push('\n');
    out.push_str(&separator_line);
    out.push('\n');

    for row in rows {
        let line = (0..headers.len())
            .map(|index| {
                let cell = row.get(index).map(String::as_str).unwrap_or("");
                let width = widths.get(index).copied().unwrap_or(0);
                let align = aligns.get(index).copied().unwrap_or(Align::Left);
                pad_cell(cell, width, align)
            })
            .collect::<Vec<_>>()
            .join("  ");
        out.push_str(line.trim_end());
        out.push('\n');
    }

    out
}

fn md_table(headers: &[&str], rows: &[Vec<String>], aligns: &[Align]) -> String {
    let mut out = String::new();
    out.push_str("| ");
    out.push_str(&headers.join(" | "));
    out.push_str(" |\n");

    out.push_str("| ");
    let separators = aligns
        .iter()
        .map(|align| match align {
            Align::Left => "---",
            Align::Right => "---:",
        })
        .collect::<Vec<_>>()
        .join(" | ");
    out.push_str(&separators);
    out.push_str(" |\n");

    for row in rows {
        let cells = row.iter().map(|cell| escape_md(cell)).collect::<Vec<_>>();
        out.push_str("| ");
        out.push_str(&cells.join(" | "));
        out.push_str(" |\n");
    }

    out
}

fn md_message_table(message: &str) -> String {
    md_table(&["Result"], &[vec![message.to_string()]], &[Align::Left])
}

fn render_json<T: Serialize>(value: &T) -> String {
    match serde_json::to_string_pretty(value) {
        Ok(mut rendered) => {
            rendered.push('\n');
            rendered
        }
        Err(error) => {
            let message = error.to_string().replace('\\', "\\\\").replace('"', "\\\"");
            format!("{{\"error\":\"serialization failed: {message}\"}}\n")
        }
    }
}

fn trophy_summary_label(summary: &TrophySummary) -> String {
    match (summary.trophies, summary.highest_trophies) {
        (Some(current), Some(best)) => format!("{current} (best {best})"),
        (Some(current), None) => current.to_string(),
        (None, Some(best)) => format!("unavailable (best {best})"),
        (None, None) => "unavailable".to_string(),
    }
}

fn budget_label(coins: Option<u32>, pp: Option<u32>) -> String {
    if coins.is_none() && pp.is_none() {
        return "not provided".to_string();
    }
    let coins = coins.map_or_else(|| "not set".to_string(), |value| value.to_string());
    let pp = pp.map_or_else(|| "not set".to_string(), |value| value.to_string());
    format!("coins={coins}, pp={pp}")
}

fn plan_status_and_marker(
    affordable_now: bool,
    budgets_passed: bool,
) -> (&'static str, &'static str) {
    if !budgets_passed {
        ("Ready", "-")
    } else if affordable_now {
        ("Ready", "[OK]")
    } else {
        ("Unlock", "[Save]")
    }
}

fn tier_label(recommendation: &UpgradeRecommendation) -> String {
    if recommendation.is_rated {
        format!("{:?}", recommendation.tier)
    } else {
        "Unrated".to_string()
    }
}

fn strategy_label(strategy: UpgradeStrategy) -> &'static str {
    match strategy {
        UpgradeStrategy::ResourceEfficiency => "resource_efficiency",
        UpgradeStrategy::RankedEfficiency => "ranked_efficiency",
    }
}

fn ranked_readiness_line(summary: &RankedReadinessSummary) -> String {
    let covered: Vec<&str> = summary
        .mode_coverage
        .iter()
        .filter(|coverage| coverage.ready_p11_count >= 1)
        .map(|coverage| coverage.mode.as_str())
        .collect();
    let covered_label = if covered.is_empty() {
        "none".to_string()
    } else {
        covered.join(", ")
    };
    format!(
        "{} / {} Power 11 · {}/{} modes covered ({})",
        summary.p11_count,
        summary.diamond_target,
        summary.modes_covered,
        summary.total_ranked_modes,
        covered_label
    )
}

fn plan_step_label(step: UpgradeStepKind) -> String {
    match step {
        UpgradeStepKind::RankedReady => "Ranked Ready (P11)".to_string(),
        other => format!("{other:?}"),
    }
}

fn reasons_label(recommendation: &UpgradeRecommendation) -> String {
    recommendation
        .reasons
        .iter()
        .map(|reason| single_line(reason))
        .filter(|reason| !reason.trim().is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn plan_footer(report: &PlanReport) -> String {
    format!(
        "Showing {} of {} owned upgrade steps ({} unrated).",
        report.recommendations.len(),
        report.total_owned_steps,
        report.unrated_count
    )
}

/// Render a [`PlanReport`] in the requested format.
pub fn render_plan(report: &PlanReport, format: OutputFormat) -> String {
    match format {
        OutputFormat::Table => render_plan_table(report),
        OutputFormat::Json => render_json(report),
        OutputFormat::Md => render_plan_md(report),
    }
}

fn render_plan_table(report: &PlanReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Player: {} (#{})\n",
        single_line(&report.player_name),
        report.player_tag
    ));
    out.push_str(&format!(
        "Trophies: {} | Brawlers owned: {}\n",
        trophy_summary_label(&report.trophy_summary),
        report.trophy_summary.brawlers_owned
    ));
    out.push_str(&format!("Meta: {}\n", single_line(&report.meta_path)));
    out.push_str(&format!("Strategy: {}\n", strategy_label(report.strategy)));
    out.push_str(&format!(
        "Ranked Readiness: {}\n",
        ranked_readiness_line(&report.ranked_summary)
    ));
    out.push_str(&format!(
        "Budget: {}\n",
        budget_label(report.budget_coins, report.budget_pp)
    ));
    out.push_str(&format!(
        "Include unrated: {}\n\n",
        if report.include_unrated { "yes" } else { "no" }
    ));

    if report.recommendations.is_empty() {
        out.push_str(
            "No upgrade recommendations: the roster is fully maxed or has no matching meta entries.\n",
        );
        out.push_str(&plan_footer(report));
        out.push('\n');
        return out;
    }

    let budgets_passed = report.budget_coins.is_some() || report.budget_pp.is_some();
    let headers = [
        "#", "Brawler", "Tier", "Step", "Reasons", "Power", "Coins", "PP", "ROI", "Status",
        "Budget",
    ];
    let aligns = [
        Align::Right,
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Left,
        Align::Left,
    ];

    let rows = report
        .recommendations
        .iter()
        .enumerate()
        .map(|(index, recommendation)| {
            let (status, marker) =
                plan_status_and_marker(recommendation.affordable_now, budgets_passed);
            vec![
                (index + 1).to_string(),
                recommendation.brawler_name.clone(),
                tier_label(recommendation),
                plan_step_label(recommendation.step),
                reasons_label(recommendation),
                format!(
                    "{}->{}",
                    recommendation.current_power, recommendation.target_power
                ),
                recommendation.coin_cost.to_string(),
                recommendation.pp_cost.to_string(),
                format!("{:.6}", recommendation.roi_score),
                status.to_string(),
                marker.to_string(),
            ]
        })
        .collect::<Vec<_>>();

    out.push_str(&render_table(&headers, &rows, &aligns));
    out.push('\n');
    out.push_str(&plan_footer(report));
    out.push('\n');
    if budgets_passed {
        out.push_str("Budget markers: [OK] affordable now, [Save] exceeds provided budget.\n");
    }
    out
}

fn render_plan_md(report: &PlanReport) -> String {
    let mut out = String::new();
    out.push_str("# Upgrade Plan\n\n");
    out.push_str(&format!(
        "- **Player:** {} (`#{}`)\n",
        escape_md(&report.player_name),
        report.player_tag
    ));
    out.push_str(&format!(
        "- **Trophies:** {} (brawlers owned: {})\n",
        trophy_summary_label(&report.trophy_summary),
        report.trophy_summary.brawlers_owned
    ));
    out.push_str(&format!("- **Meta:** `{}`\n", report.meta_path));
    out.push_str(&format!(
        "- **Strategy:** {}\n",
        strategy_label(report.strategy)
    ));
    out.push_str(&format!(
        "- **Ranked Readiness:** {}\n",
        ranked_readiness_line(&report.ranked_summary)
    ));
    out.push_str(&format!(
        "- **Budget:** {}\n",
        budget_label(report.budget_coins, report.budget_pp)
    ));
    out.push_str(&format!(
        "- **Weights:** coin={}, pp={}, include_buffies={}, include_unrated={}\n\n",
        report.coin_weight, report.pp_weight, report.include_buffies, report.include_unrated
    ));

    if report.recommendations.is_empty() {
        out.push_str(&md_message_table(
            "No upgrade recommendations: the roster is fully maxed or has no matching meta entries.",
        ));
        out.push('\n');
        out.push_str(&plan_footer(report));
        out.push('\n');
        return out;
    }

    let budgets_passed = report.budget_coins.is_some() || report.budget_pp.is_some();
    let headers = [
        "#", "Brawler", "Tier", "Step", "Reasons", "Power", "Coins", "PP", "ROI", "Status",
        "Budget",
    ];
    let aligns = [
        Align::Right,
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Left,
        Align::Left,
    ];

    let rows = report
        .recommendations
        .iter()
        .enumerate()
        .map(|(index, recommendation)| {
            let (status, marker) =
                plan_status_and_marker(recommendation.affordable_now, budgets_passed);
            vec![
                (index + 1).to_string(),
                recommendation.brawler_name.clone(),
                tier_label(recommendation),
                plan_step_label(recommendation.step),
                reasons_label(recommendation),
                format!(
                    "{}->{}",
                    recommendation.current_power, recommendation.target_power
                ),
                recommendation.coin_cost.to_string(),
                recommendation.pp_cost.to_string(),
                format!("{:.6}", recommendation.roi_score),
                status.to_string(),
                marker.to_string(),
            ]
        })
        .collect::<Vec<_>>();

    out.push_str(&md_table(&headers, &rows, &aligns));
    out.push('\n');
    out.push_str(&plan_footer(report));
    out.push('\n');
    out
}

fn active_event_suffix(active_event: Option<bool>) -> &'static str {
    match active_event {
        Some(true) => " [LIVE]",
        Some(false) => " [not live]",
        None => "",
    }
}

/// Render a [`MapsReport`] in the requested format.
pub fn render_maps(report: &MapsReport, format: OutputFormat) -> String {
    match format {
        OutputFormat::Table => render_maps_table(report),
        OutputFormat::Json => render_json(report),
        OutputFormat::Md => render_maps_md(report),
    }
}

fn pool_label(pool: MapPool) -> &'static str {
    match pool {
        MapPool::All => "all",
        MapPool::Ranked => "ranked",
    }
}

fn maps_filter_labels(report: &MapsReport) -> (String, String) {
    let active = if report.active_only { "yes" } else { "no" };
    let mode = report
        .mode_filter
        .as_deref()
        .map_or_else(|| "(none)".to_string(), single_line);
    (active.to_string(), mode)
}

fn map_rows(entry: &MapReportEntry) -> Vec<Vec<String>> {
    let recommendation = &entry.recommendation;
    let mut rows = recommendation
        .picks
        .iter()
        .enumerate()
        .map(|(index, pick)| {
            vec![
                (index + 1).to_string(),
                pick.brawler_name.clone(),
                format!("{:?}", pick.my_tier),
                pick.power_level.to_string(),
                format!("{:.3}", pick.fit_score),
                format!("{:.3}", pick.readiness),
                format!("{:.3}", pick.account_fit),
                "Ready".to_string(),
            ]
        })
        .collect::<Vec<_>>();

    if let Some(target) = &recommendation.upgrade_target {
        rows.push(vec![
            "-".to_string(),
            target.brawler_name.clone(),
            format!("{:?}", target.my_tier),
            target.power_level.to_string(),
            format!("{:.3}", target.fit_score),
            format!("{:.3}", target.readiness),
            format!("{:.3}", target.account_fit),
            "Unlock".to_string(),
        ]);
    }

    rows
}

fn render_maps_table(report: &MapsReport) -> String {
    let mut out = String::new();
    let (active, mode) = maps_filter_labels(report);
    out.push_str(&format!(
        "Player: {} (#{})\n",
        single_line(&report.player_name),
        report.player_tag
    ));
    out.push_str(&format!("Meta: {}\n", single_line(&report.meta_path)));
    out.push_str(&format!(
        "Filters: active_only={active}, mode={mode}, pool={}\n\n",
        pool_label(report.pool)
    ));

    if report.maps.is_empty() {
        out.push_str("No map recommendations match the current filters or catalog.\n");
        return out;
    }

    let headers = [
        "#",
        "Brawler",
        "My Tier",
        "Power",
        "Fit",
        "Readiness",
        "Account Fit",
        "Status",
    ];
    let aligns = [
        Align::Right,
        Align::Left,
        Align::Left,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Left,
    ];

    for entry in &report.maps {
        let recommendation = &entry.recommendation;
        out.push_str(&format!(
            "Map: {} | Mode: {}{}\n",
            single_line(&recommendation.map_name),
            single_line(&recommendation.mode),
            active_event_suffix(entry.active_event)
        ));
        let rows = map_rows(entry);
        if rows.is_empty() {
            out.push_str("  No owned meta picks for this map.\n");
        } else {
            out.push_str(&render_table(&headers, &rows, &aligns));
        }
        for warning in &recommendation.underleveled_warnings {
            out.push_str(&format!(
                "  Underleveled top pick: {}\n",
                single_line(&warning.message)
            ));
        }
        out.push('\n');
    }

    out
}

fn render_maps_md(report: &MapsReport) -> String {
    let mut out = String::new();
    let (active, mode) = maps_filter_labels(report);
    out.push_str("# Map Recommendations\n\n");
    out.push_str(&format!(
        "- **Player:** {} (`#{}`)\n",
        escape_md(&report.player_name),
        report.player_tag
    ));
    out.push_str(&format!("- **Meta:** `{}`\n", report.meta_path));
    out.push_str(&format!("- **Active only:** {active}\n"));
    out.push_str(&format!("- **Mode filter:** {mode}\n"));
    out.push_str(&format!("- **Pool:** {}\n\n", pool_label(report.pool)));

    if report.maps.is_empty() {
        out.push_str(&md_message_table(
            "No map recommendations match the current filters or catalog.",
        ));
        return out;
    }

    let headers = [
        "#",
        "Brawler",
        "My Tier",
        "Power",
        "Fit",
        "Readiness",
        "Account Fit",
        "Status",
    ];
    let aligns = [
        Align::Right,
        Align::Left,
        Align::Left,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Right,
        Align::Left,
    ];

    for entry in &report.maps {
        let recommendation = &entry.recommendation;
        out.push_str(&format!(
            "## {} (`{}`){}\n\n",
            escape_md(&recommendation.map_name),
            escape_md(&recommendation.mode),
            active_event_suffix(entry.active_event)
        ));
        let rows = map_rows(entry);
        if rows.is_empty() {
            out.push_str("_No owned meta picks for this map._\n\n");
        } else {
            out.push_str(&md_table(&headers, &rows, &aligns));
            out.push('\n');
        }
        for warning in &recommendation.underleveled_warnings {
            out.push_str(&format!(
                "- **Underleveled top pick:** {}\n",
                single_line(&warning.message)
            ));
        }
        if !recommendation.underleveled_warnings.is_empty() {
            out.push('\n');
        }
    }

    out
}

/// Render an [`ActiveEventsReport`] in the requested format.
pub fn render_active(report: &ActiveEventsReport, format: OutputFormat) -> String {
    match format {
        OutputFormat::Table => render_active_table(report),
        OutputFormat::Json => render_json(report),
        OutputFormat::Md => render_active_md(report),
    }
}

fn render_active_table(report: &ActiveEventsReport) -> String {
    let mut out = String::new();
    out.push_str(&format!("Meta: {}\n\n", single_line(&report.meta_path)));

    if report.events.is_empty() {
        out.push_str("No active events returned by the rotation source.\n");
        return out;
    }

    let headers = ["Mode", "Map", "Start", "End", "In Meta"];
    let aligns = [
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Left,
    ];
    let rows = report
        .events
        .iter()
        .map(|event| {
            vec![
                event.mode.clone(),
                event.map_name.clone(),
                event.start_time.clone(),
                event.end_time.clone(),
                event.in_meta.to_string(),
            ]
        })
        .collect::<Vec<_>>();

    out.push_str(&render_table(&headers, &rows, &aligns));
    out
}

fn render_active_md(report: &ActiveEventsReport) -> String {
    let mut out = String::new();
    out.push_str("# Active Events\n\n");
    out.push_str(&format!("- **Meta:** `{}`\n\n", report.meta_path));

    if report.events.is_empty() {
        out.push_str(&md_message_table(
            "No active events returned by the rotation source.",
        ));
        return out;
    }

    let headers = ["Mode", "Map", "Start", "End", "In Meta"];
    let aligns = [
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Left,
        Align::Left,
    ];
    let rows = report
        .events
        .iter()
        .map(|event| {
            vec![
                event.mode.clone(),
                event.map_name.clone(),
                event.start_time.clone(),
                event.end_time.clone(),
                event.in_meta.to_string(),
            ]
        })
        .collect::<Vec<_>>();

    out.push_str(&md_table(&headers, &rows, &aligns));
    out
}

#[cfg(test)]
mod tests {
    use bs_core::{
        AccountPick, MapRecommendation, MetaTier, ModeCoverage, RankedReadinessSummary,
        UpgradeRecommendation, UpgradeStepKind, UpgradeStrategy,
    };

    use super::*;

    fn sample_recommendation(
        name: &str,
        affordable_now: bool,
        roi_score: f64,
        is_rated: bool,
    ) -> UpgradeRecommendation {
        UpgradeRecommendation {
            brawler_name: name.to_string(),
            brawler_id: if is_rated { 42 } else { 7 },
            tier: MetaTier::S,
            is_rated,
            step: UpgradeStepKind::PowerTo7Gadget,
            current_power: 6,
            target_power: 7,
            coin_cost: 1_480,
            pp_cost: 210,
            weighted_cost: 1_900.0,
            meta_score: 0.95,
            mode_coverage: 2,
            milestone_gain: 0.9,
            roi_score,
            affordable_now,
            reasons: Vec::new(),
            ranked_maps_strong: 0,
        }
    }

    fn sample_ranked_summary() -> RankedReadinessSummary {
        RankedReadinessSummary {
            p11_count: 2,
            diamond_target: 12,
            modes_covered: 1,
            total_ranked_modes: 2,
            mode_coverage: vec![
                ModeCoverage {
                    mode: "bounty".to_string(),
                    ready_p11_count: 0,
                    total_ranked_maps: 4,
                },
                ModeCoverage {
                    mode: "gemGrab".to_string(),
                    ready_p11_count: 1,
                    total_ranked_maps: 4,
                },
            ],
        }
    }

    fn sample_plan() -> PlanReport {
        PlanReport {
            player_tag: "2PP0".to_string(),
            player_name: "Pipe | Tester".to_string(),
            trophy_summary: TrophySummary {
                brawlers_owned: 3,
                trophies: Some(42_000),
                highest_trophies: Some(45_000),
            },
            meta_path: "content/meta.toml".to_string(),
            budget_coins: Some(3_000),
            budget_pp: Some(500),
            coin_weight: 1.0,
            pp_weight: 2.0,
            include_buffies: true,
            include_unrated: true,
            unrated_count: 1,
            total_owned_steps: 2,
            strategy: UpgradeStrategy::ResourceEfficiency,
            ranked_summary: sample_ranked_summary(),
            recommendations: vec![
                sample_recommendation("Spike", true, 0.001234, true),
                sample_recommendation("Shelly | Alt", false, 0.000456, false),
            ],
        }
    }

    fn sample_maps() -> MapsReport {
        MapsReport {
            player_tag: "2PP0".to_string(),
            player_name: "Tester".to_string(),
            meta_path: "content/meta.toml".to_string(),
            active_only: false,
            mode_filter: Some("gemGrab".to_string()),
            pool: MapPool::Ranked,
            mode_summaries: Vec::new(),
            maps: vec![MapReportEntry {
                recommendation: MapRecommendation {
                    map_name: "Hard Rock Mine".to_string(),
                    mode: "gemGrab".to_string(),
                    in_ranked: false,
                    picks: vec![AccountPick {
                        brawler_name: "Spike".to_string(),
                        brawler_id: 42,
                        power_level: 11,
                        fit_score: 0.9,
                        readiness: 1.0,
                        account_fit: 0.9,
                        my_tier: MetaTier::S,
                    }],
                    upgrade_target: Some(AccountPick {
                        brawler_name: "Kenji".to_string(),
                        brawler_id: 43,
                        power_level: 5,
                        fit_score: 0.92,
                        readiness: 1.0,
                        account_fit: 0.92,
                        my_tier: MetaTier::S,
                    }),
                    underleveled_warnings: Vec::new(),
                    unowned_top_picks: Vec::new(),
                },
                active_event: Some(true),
            }],
        }
    }

    fn sample_active() -> ActiveEventsReport {
        ActiveEventsReport {
            meta_path: "content/meta.toml".to_string(),
            events: vec![
                ActiveEventEntry {
                    mode: "gemGrab".to_string(),
                    map_name: "Hard Rock Mine".to_string(),
                    start_time: "2026-12-27T00:00:00Z".to_string(),
                    end_time: "2026-12-28T00:00:00Z".to_string(),
                    in_meta: true,
                },
                ActiveEventEntry {
                    mode: "knockout".to_string(),
                    map_name: "Unknown Map".to_string(),
                    start_time: "2026-12-27T00:00:00Z".to_string(),
                    end_time: "2026-12-28T00:00:00Z".to_string(),
                    in_meta: false,
                },
            ],
        }
    }

    #[test]
    fn renders_plan_in_all_formats() {
        let report = sample_plan();

        let table = render_plan(&report, OutputFormat::Table);
        assert!(table.contains("Coins"));
        assert!(table.contains("PP"));
        assert!(table.contains("ROI"));
        assert!(table.contains("[OK]"));
        assert!(table.contains("[Save]"));
        assert!(table.contains("Ready"));
        assert!(table.contains("Unlock"));
        assert!(table.contains("Unrated"));
        assert!(table.contains("Showing 2 of 2 owned upgrade steps"));

        let json = render_plan(&report, OutputFormat::Json);
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed["player_tag"], "2PP0");
        assert_eq!(parsed["recommendations"].as_array().map(Vec::len), Some(2));
        assert_eq!(parsed["budget_coins"], 3000);
        assert_eq!(parsed["recommendations"][1]["brawler_id"], 7);
        assert_eq!(parsed["recommendations"][1]["is_rated"], false);
        assert_eq!(parsed["total_owned_steps"], 2);
        assert_eq!(parsed["unrated_count"], 1);

        let md = render_plan(&report, OutputFormat::Md);
        assert!(md.contains("# Upgrade Plan"));
        assert!(md.contains('|'));
        assert!(md.contains("Unrated"));
        assert!(md.contains("Showing 2 of 2 owned upgrade steps"));
        assert!(md.contains("Pipe \\| Tester"));
        assert!(md.contains("Shelly \\| Alt"));
    }

    #[test]
    fn renders_ranked_strategy_plan_with_readiness_reasons_and_step() {
        let mut report = sample_plan();
        report.strategy = UpgradeStrategy::RankedEfficiency;
        report.ranked_summary.p11_count = 4;
        report.recommendations[0].step = UpgradeStepKind::RankedReady;
        report.recommendations[0].reasons = vec![
            "S-Tier meta".to_string(),
            "Strong on 8/24 Ranked maps".to_string(),
        ];
        report.recommendations[0].ranked_maps_strong = 8;

        let table = render_plan(&report, OutputFormat::Table);
        assert!(table.contains("Strategy: ranked_efficiency"));
        assert!(table.contains("Ranked Readiness: 4 / 12 Power 11"));
        assert!(table.contains("1/2 modes covered (gemGrab)"));
        assert!(table.contains("Ranked Ready (P11)"));
        assert!(table.contains("S-Tier meta · Strong on 8/24 Ranked maps"));

        let md = render_plan(&report, OutputFormat::Md);
        assert!(md.contains("- **Strategy:** ranked_efficiency"));
        assert!(md.contains("- **Ranked Readiness:** 4 / 12 Power 11"));
        assert!(md.contains("Ranked Ready (P11)"));
        assert!(md.contains("S-Tier meta · Strong on 8/24 Ranked maps"));

        let json = render_plan(&report, OutputFormat::Json);
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed["strategy"], "ranked_efficiency");
        assert_eq!(parsed["ranked_summary"]["p11_count"], 4);
        assert_eq!(parsed["ranked_summary"]["diamond_target"], 12);
        assert_eq!(
            parsed["ranked_summary"]["mode_coverage"][1]["ready_p11_count"],
            1
        );
        assert_eq!(parsed["recommendations"][0]["step"], "RankedReady");
        assert_eq!(
            parsed["recommendations"][0]["reasons"][1],
            "Strong on 8/24 Ranked maps"
        );
        assert_eq!(parsed["recommendations"][0]["ranked_maps_strong"], 8);
    }

    #[test]
    fn renders_maps_in_all_formats() {
        let report = sample_maps();

        let table = render_maps(&report, OutputFormat::Table);
        assert!(table.contains("Fit"));
        assert!(table.contains("My Tier"));
        assert!(table.contains("Ready"));
        assert!(table.contains("Unlock"));
        assert!(table.contains("[LIVE]"));
        assert!(table.contains("pool=ranked"));

        let json = render_maps(&report, OutputFormat::Json);
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed["pool"], "ranked");
        assert_eq!(parsed["mode_summaries"].as_array().map(Vec::len), Some(0));
        assert_eq!(parsed["maps"][0]["map_name"], "Hard Rock Mine");
        assert_eq!(parsed["maps"][0]["active_event"], true);
        assert_eq!(parsed["maps"][0]["picks"][0]["brawler_name"], "Spike");
        assert_eq!(parsed["maps"][0]["picks"][0]["brawler_id"], 42);
        assert_eq!(parsed["maps"][0]["picks"][0]["my_tier"], "S");

        let md = render_maps(&report, OutputFormat::Md);
        assert!(md.contains("## Hard Rock Mine"));
        assert!(md.contains('|'));
        assert!(md.contains("| My Tier |"));
        assert!(md.contains("Unlock"));
        assert!(md.contains("- **Pool:** ranked"));
    }

    #[test]
    fn renders_ranked_warnings_beneath_map() {
        let mut report = sample_maps();
        let recommendation = &mut report.maps[0].recommendation;
        recommendation.underleveled_warnings = vec![bs_core::UnderleveledWarning {
            brawler_name: "Sniper".to_string(),
            meta_tier: MetaTier::S,
            map_fit_score: 0.95,
            current_power: 10,
            current_account_fit: 0.0,
            potential_account_fit: 0.95,
            beats_current_best_by: 0.15,
            ranked_ineligible: true,
            message: "Sniper is top meta on Hard Rock Mine (95% fit) but Power 10 — upgrade to Power 11 to unlock for Ranked.".to_string(),
        }];

        let table = render_maps(&report, OutputFormat::Table);
        assert!(table.contains("Underleveled top pick: Sniper is top meta on Hard Rock Mine"));
        assert!(table.contains("Power 11 to unlock for Ranked."));

        let md = render_maps(&report, OutputFormat::Md);
        assert!(md.contains("- **Underleveled top pick:** Sniper is top meta on Hard Rock Mine"));
        assert!(md.contains("Power 11 to unlock for Ranked."));

        let json = render_maps(&report, OutputFormat::Json);
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(
            parsed["maps"][0]["underleveled_warnings"][0]["brawler_name"],
            "Sniper"
        );
        assert_eq!(
            parsed["maps"][0]["underleveled_warnings"][0]["ranked_ineligible"],
            true
        );
    }

    #[test]
    fn renders_active_events_in_all_formats() {
        let report = sample_active();

        let table = render_active(&report, OutputFormat::Table);
        assert!(table.contains("Hard Rock Mine"));
        assert!(table.contains("true"));
        assert!(table.contains("false"));

        let json = render_active(&report, OutputFormat::Json);
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(parsed["events"][0]["in_meta"], true);
        assert_eq!(parsed["events"][1]["in_meta"], false);

        let md = render_active(&report, OutputFormat::Md);
        assert!(md.contains("# Active Events"));
        assert!(md.contains('|'));
        assert!(md.contains("Unknown Map"));
    }

    #[test]
    fn empty_reports_render_gracefully_for_all_formats() {
        let empty_plan = PlanReport {
            recommendations: Vec::new(),
            ..sample_plan()
        };
        for format in [OutputFormat::Table, OutputFormat::Json, OutputFormat::Md] {
            let rendered = render_plan(&empty_plan, format);
            assert!(!rendered.is_empty());
            if format == OutputFormat::Json {
                let parsed: serde_json::Value =
                    serde_json::from_str(&rendered).expect("valid empty plan JSON");
                assert_eq!(parsed["recommendations"].as_array().map(Vec::len), Some(0));
            }
            if format == OutputFormat::Md {
                assert!(rendered.contains('|'));
            }
        }

        let empty_maps = MapsReport {
            maps: Vec::new(),
            ..sample_maps()
        };
        for format in [OutputFormat::Table, OutputFormat::Json, OutputFormat::Md] {
            let rendered = render_maps(&empty_maps, format);
            assert!(!rendered.is_empty());
            if format == OutputFormat::Json {
                let parsed: serde_json::Value =
                    serde_json::from_str(&rendered).expect("valid empty maps JSON");
                assert_eq!(parsed["maps"].as_array().map(Vec::len), Some(0));
            }
            if format == OutputFormat::Md {
                assert!(rendered.contains('|'));
            }
        }

        let empty_active = ActiveEventsReport {
            meta_path: "content/meta.toml".to_string(),
            events: Vec::new(),
        };
        for format in [OutputFormat::Table, OutputFormat::Json, OutputFormat::Md] {
            let rendered = render_active(&empty_active, format);
            assert!(!rendered.is_empty());
            if format == OutputFormat::Json {
                let parsed: serde_json::Value =
                    serde_json::from_str(&rendered).expect("valid empty active JSON");
                assert_eq!(parsed["events"].as_array().map(Vec::len), Some(0));
            }
            if format == OutputFormat::Md {
                assert!(rendered.contains('|'));
            }
        }
    }
}

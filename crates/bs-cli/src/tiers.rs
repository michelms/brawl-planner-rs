use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use bs_core::{MetaTier, validate_meta_catalog};
use bs_data::{load_meta_catalog, normalize_brawler_name};

use crate::CliError;

const SOURCE_HEADER_PREFIX: &str = "# Meta tiers source:";

static APPLY_TIERS_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const TIER_DISPLAY_ORDER: [MetaTier; 5] = [
    MetaTier::S,
    MetaTier::A,
    MetaTier::B,
    MetaTier::C,
    MetaTier::D,
];

struct ParsedTierInput {
    assignments: BTreeMap<String, MetaTier>,
    folded_labels: BTreeSet<String>,
}

fn tier_name(tier: MetaTier) -> &'static str {
    match tier {
        MetaTier::S => "S",
        MetaTier::A => "A",
        MetaTier::B => "B",
        MetaTier::C => "C",
        MetaTier::D => "D",
    }
}

fn tier_score_map_line() -> String {
    TIER_DISPLAY_ORDER
        .iter()
        .map(|tier| format!("{} -> {:.2}", tier_name(*tier), tier.base_score()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn validate_date(raw: &str) -> Result<(), CliError> {
    let bytes = raw.as_bytes();
    let shape_ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[..4].iter().all(|byte| byte.is_ascii_digit())
        && bytes[5..7].iter().all(|byte| byte.is_ascii_digit())
        && bytes[8..10].iter().all(|byte| byte.is_ascii_digit());
    if !shape_ok {
        return Err(invalid_date_error(raw));
    }

    let month = u32::from(bytes[5] - b'0') * 10 + u32::from(bytes[6] - b'0');
    let day = u32::from(bytes[8] - b'0') * 10 + u32::from(bytes[9] - b'0');
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(invalid_date_error(raw));
    }
    Ok(())
}

fn invalid_date_error(raw: &str) -> CliError {
    CliError::InvalidInput(format!(
        "invalid --date '{raw}': expected YYYY-MM-DD with month 1..=12 and day 1..=31"
    ))
}

fn parse_tier_label(raw: &str) -> Option<(MetaTier, String)> {
    let mut tokens = raw.split_whitespace();
    let first = tokens.next()?;
    if let Some(second) = tokens.next()
        && (!second.eq_ignore_ascii_case("tier") || tokens.next().is_some())
    {
        return None;
    }
    let label = first.to_ascii_uppercase();
    let tier = match label.as_str() {
        "S" | "S+" => MetaTier::S,
        "A" | "A+" | "A-" => MetaTier::A,
        "B" | "B+" | "B-" => MetaTier::B,
        "C" | "C+" | "C-" => MetaTier::C,
        "D" | "D+" | "D-" | "E" | "F" => MetaTier::D,
        _ => return None,
    };
    Some((tier, label))
}

fn assign_name_list(
    names: &str,
    tier: MetaTier,
    line_no: usize,
    assignments: &mut BTreeMap<String, MetaTier>,
) -> Result<(), CliError> {
    for raw_name in names.split(',') {
        let token = raw_name.trim();
        if token.is_empty() {
            continue;
        }
        let normalized = normalize_brawler_name(token);
        if normalized.is_empty() {
            continue;
        }
        if assignments.contains_key(&normalized) {
            return Err(CliError::InvalidInput(format!(
                "line {line_no}: duplicate brawler assignment in --input: '{normalized}'"
            )));
        }
        assignments.insert(normalized, tier);
    }
    Ok(())
}

fn parse_tier_input(contents: &str) -> Result<ParsedTierInput, CliError> {
    let mut assignments = BTreeMap::new();
    let mut folded_labels = BTreeSet::new();
    let mut current_tier: Option<MetaTier> = None;

    for (index, raw_line) in contents.lines().enumerate() {
        let line_no = index + 1;
        let code = raw_line
            .split_once('#')
            .map_or(raw_line, |(before, _)| before)
            .trim();
        if code.is_empty() {
            continue;
        }

        if let Some((left, right)) = code.split_once(':') {
            let Some((tier, label)) = parse_tier_label(left) else {
                return Err(CliError::InvalidInput(format!(
                    "line {line_no}: unrecognized tier label '{}'",
                    left.trim()
                )));
            };
            let canonical = tier_name(tier);
            if label != canonical {
                folded_labels.insert(format!("{label} -> {canonical}"));
            }
            current_tier = Some(tier);
            let names = right.trim();
            if !names.is_empty() {
                assign_name_list(names, tier, line_no, &mut assignments)?;
            }
            continue;
        }

        let Some(tier) = current_tier else {
            return Err(CliError::InvalidInput(format!(
                "line {line_no}: brawler '{code}' appears before any tier header"
            )));
        };
        assign_name_list(code, tier, line_no, &mut assignments)?;
    }

    Ok(ParsedTierInput {
        assignments,
        folded_labels,
    })
}

fn split_inline_comment(line: &str) -> (&str, Option<&str>) {
    let mut in_string = false;
    let mut escaped = false;
    for (index, ch) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return (&line[..index], Some(&line[index..]));
        }
    }
    (line, None)
}

fn parse_key_value_line(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (key, value) = trimmed.split_once('=')?;
    let key = key.trim();
    if key.is_empty()
        || !key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return None;
    }
    Some((key, value))
}

fn parse_quoted_value(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let mut chars = trimmed.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => {
                let escaped = chars.next()?;
                match escaped {
                    '\\' => out.push('\\'),
                    '"' => out.push('"'),
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
    None
}

fn leading_whitespace(line: &str) -> &str {
    let trimmed = line.trim_start();
    let len = line.len().saturating_sub(trimmed.len());
    &line[..len]
}

fn is_table_header(line: &str) -> bool {
    let trimmed = line.trim();
    (trimmed.starts_with("[[") && trimmed.ends_with("]]"))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
}

fn find_brawler_name(lines: &[String]) -> Option<String> {
    for line in lines {
        let (code, _) = split_inline_comment(line);
        let Some((key, value)) = parse_key_value_line(code) else {
            continue;
        };
        if key == "name" {
            return parse_quoted_value(value).map(|name| normalize_brawler_name(&name));
        }
    }
    None
}

fn rewrite_meta_toml(
    existing: &str,
    source: &str,
    date: &str,
    assignments: &BTreeMap<String, MetaTier>,
) -> String {
    let header = format!("{SOURCE_HEADER_PREFIX} {source} ({date})");
    let filtered: Vec<String> = existing
        .split('\n')
        .filter(|line| !line.trim_start().starts_with(SOURCE_HEADER_PREFIX))
        .map(str::to_string)
        .collect();

    let mut rewritten = Vec::new();
    let mut index = 0;
    while index < filtered.len() {
        if filtered[index].trim() != "[[brawlers]]" {
            rewritten.push(filtered[index].clone());
            index += 1;
            continue;
        }

        let mut block_end = index + 1;
        while block_end < filtered.len() && !is_table_header(&filtered[block_end]) {
            block_end += 1;
        }

        let mut content_end = block_end;
        while content_end > index + 1 {
            let trimmed = filtered[content_end - 1].trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                content_end -= 1;
            } else {
                break;
            }
        }

        let name = find_brawler_name(&filtered[index..content_end]);
        let target_tier = name
            .as_ref()
            .and_then(|name| assignments.get(name).copied());
        let Some(target_tier) = target_tier else {
            rewritten.extend(filtered[index..block_end].iter().cloned());
            index = block_end;
            continue;
        };

        let mut seen_tier = false;
        let mut seen_score = false;
        let mut seen_rated = false;
        for line in &filtered[index..content_end] {
            let (code, suffix) = split_inline_comment(line);
            let indent = leading_whitespace(line);
            if let Some((key, _)) = parse_key_value_line(code) {
                let replacement = match key {
                    "tier" => {
                        seen_tier = true;
                        Some(format!("{indent}tier = \"{}\"", tier_name(target_tier)))
                    }
                    "score" => {
                        seen_score = true;
                        Some(format!("{indent}score = {:.2}", target_tier.base_score()))
                    }
                    "rated" => {
                        seen_rated = true;
                        Some(format!("{indent}rated = true"))
                    }
                    _ => None,
                };
                if let Some(replacement) = replacement {
                    match suffix {
                        Some(comment) => rewritten.push(format!("{replacement} {comment}")),
                        None => rewritten.push(replacement),
                    }
                    continue;
                }
            }
            rewritten.push(line.clone());
        }

        if !seen_tier {
            rewritten.push(format!("tier = \"{}\"", tier_name(target_tier)));
        }
        if !seen_score {
            rewritten.push(format!("score = {:.2}", target_tier.base_score()));
        }
        if !seen_rated {
            rewritten.push("rated = true".to_string());
        }
        rewritten.extend(filtered[content_end..block_end].iter().cloned());
        index = block_end;
    }

    let mut output_lines = Vec::with_capacity(rewritten.len() + 1);
    output_lines.push(header);
    output_lines.extend(rewritten);
    output_lines.join("\n")
}

fn join_or_none(values: &BTreeSet<String>) -> String {
    if values.is_empty() {
        "(none)".to_string()
    } else {
        values.iter().cloned().collect::<Vec<_>>().join(", ")
    }
}

fn atomic_write_validated_meta(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("meta.toml");

    for _ in 0..64 {
        let sequence = APPLY_TIERS_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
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

                if let Err(error) = write_result {
                    let _ = fs::remove_file(&temp_path);
                    return Err(error);
                }

                let validation_result = load_meta_catalog(&temp_path)
                    .map_err(CliError::from)
                    .and_then(|catalog| validate_meta_catalog(&catalog).map_err(CliError::from));
                if let Err(error) = validation_result {
                    let _ = fs::remove_file(&temp_path);
                    return Err(error);
                }

                let rename_result = fs::rename(&temp_path, path).map_err(|source| CliError::Io {
                    path: path.display().to_string(),
                    source,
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

fn read_text(path: &Path) -> Result<String, CliError> {
    fs::read_to_string(path).map_err(|source| CliError::Io {
        path: path.display().to_string(),
        source,
    })
}

pub(crate) fn run_apply_tiers(
    meta_path: &Path,
    input_path: &Path,
    source: &str,
    date: &str,
    write: bool,
) -> Result<(), CliError> {
    validate_date(date)?;
    let source: String = source
        .trim()
        .chars()
        .map(|ch| if ch == '\r' || ch == '\n' { ' ' } else { ch })
        .collect();
    if source.trim().is_empty() {
        return Err(CliError::InvalidInput(
            "--source must not be empty".to_string(),
        ));
    }
    let source = source.trim();

    let catalog = load_meta_catalog(meta_path)?;
    let existing_contents = read_text(meta_path)?;
    let input_contents = read_text(input_path)?;
    let parsed = parse_tier_input(&input_contents)?;

    let meta_by_name: BTreeMap<&str, &bs_core::BrawlerMeta> = catalog
        .brawlers
        .iter()
        .map(|brawler| (brawler.name.as_str(), brawler))
        .collect();

    let mut updated_count = 0_usize;
    let mut already_matching_count = 0_usize;
    let mut unrecognized_in_input = BTreeSet::new();
    for (name, target_tier) in &parsed.assignments {
        match meta_by_name.get(name.as_str()) {
            Some(existing) => {
                let target_score = target_tier.base_score();
                if existing.rated
                    && existing.tier == *target_tier
                    && (existing.score - target_score).abs() < 1e-9
                {
                    already_matching_count += 1;
                } else {
                    updated_count += 1;
                }
            }
            None => {
                unrecognized_in_input.insert(name.clone());
            }
        }
    }

    let mut still_unrated_in_meta = BTreeSet::new();
    for brawler in &catalog.brawlers {
        let rated_after = brawler.rated || parsed.assignments.contains_key(&brawler.name);
        if !rated_after {
            still_unrated_in_meta.insert(brawler.name.clone());
        }
    }

    let rewritten = rewrite_meta_toml(&existing_contents, source, date, &parsed.assignments);
    if write {
        atomic_write_validated_meta(meta_path, rewritten.as_bytes())?;
    }

    println!("tier_score_map: {}", tier_score_map_line());
    println!("remapped_labels: {}", join_or_none(&parsed.folded_labels));
    println!("updated_count: {updated_count}");
    println!("already_matching_count: {already_matching_count}");
    println!(
        "still_unrated_in_meta: {}",
        join_or_none(&still_unrated_in_meta)
    );
    println!(
        "unrecognized_in_input: {}",
        join_or_none(&unrecognized_in_input)
    );

    Ok(())
}

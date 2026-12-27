//! Wire DTOs for official Brawl Stars API responses and mapping into `bs-core`.

use serde::{Deserialize, Serialize};

use bs_core::{AccountBrawler, BuffieState, PlayerProfile};

/// Wire representation of a player profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayerDto {
    pub tag: String,
    pub name: String,
    pub trophies: u32,
    pub highest_trophies: u32,
    pub fame: u32,
    #[serde(default)]
    pub fame_tier_name: Option<String>,
    #[serde(default)]
    pub ranked_elo: Option<u32>,
    #[serde(default)]
    pub ranked_rank: Option<u32>,
    #[serde(default)]
    pub ranked_rank_name: Option<String>,
    pub brawlers: Vec<PlayerBrawlerDto>,
}

/// Wire representation of one owned brawler.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayerBrawlerDto {
    pub id: u32,
    pub name: String,
    pub power: u8,
    pub trophies: u32,
    pub highest_trophies: u32,
    pub gadgets: Vec<NamedItemDto>,
    pub star_powers: Vec<NamedItemDto>,
    pub gears: Vec<NamedItemDto>,
    #[serde(default)]
    pub hyper_charges: Vec<NamedItemDto>,
    #[serde(default)]
    pub buffies: BuffiesDto,
    #[serde(default)]
    pub prestige_level: Option<u32>,
    #[serde(default)]
    pub skin: Option<NamedItemDto>,
}

/// 2026 buffie availability flags for a brawler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BuffiesDto {
    #[serde(default)]
    pub gadget: bool,
    #[serde(default)]
    pub star_power: bool,
    #[serde(default)]
    pub hyper_charge: bool,
}

/// Generic `{ id, name }` wire item used for abilities, gears, and skins.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NamedItemDto {
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default)]
    pub name: String,
}

/// Minimal wire item for the `/brawlers` list endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BrawlerInfoDto {
    pub id: u32,
    pub name: String,
}

/// Wrapper returned by the `/brawlers` list endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BrawlersListDto {
    pub items: Vec<BrawlerInfoDto>,
}

/// Event metadata inside an event-rotation entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventInfoDto {
    pub id: u32,
    pub mode: String,
    pub map: String,
}

/// One entry from the `/events/rotation` endpoint.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventRotationItemDto {
    pub event: EventInfoDto,
    pub start_time: String,
    pub end_time: String,
}

/// One active time window for a grouped map/mode event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct EventWindowDto {
    pub start_time: String,
    pub end_time: String,
}

/// A map/mode event with all of its active time windows collected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GroupedEventDto {
    pub mode: String,
    pub map_name: String,
    pub windows: Vec<EventWindowDto>,
}

/// Group duplicate `(mode, map_name)` rotation entries case-insensitively,
/// collecting every active `(start_time, end_time)` window in encounter order.
pub fn deduplicate_events(events: &[EventRotationItemDto]) -> Vec<GroupedEventDto> {
    let mut grouped: Vec<GroupedEventDto> = Vec::new();

    for item in events {
        let window = EventWindowDto {
            start_time: item.start_time.clone(),
            end_time: item.end_time.clone(),
        };
        let existing = grouped.iter_mut().find(|entry| {
            entry.mode.eq_ignore_ascii_case(&item.event.mode)
                && entry.map_name.eq_ignore_ascii_case(&item.event.map)
        });

        if let Some(entry) = existing {
            entry.windows.push(window);
        } else {
            grouped.push(GroupedEventDto {
                mode: item.event.mode.clone(),
                map_name: item.event.map.clone(),
                windows: vec![window],
            });
        }
    }

    grouped
}

/// Normalize a brawler name to canonical Title Case.
///
/// `bs-core` performs verbatim (case-sensitive) lookups against catalog names,
/// while the official API returns uppercase names such as `"SHELLY"` and
/// `"EL PRIMO"`. This helper aligns API names with the Title Case names used in
/// workspace meta catalogs (for example `"Shelly"` and `"El Primo"`), including
/// hyphenated and punctuation-bearing names such as `"8-BIT"` and `"MR. P"`.
pub fn normalize_brawler_name(raw: &str) -> String {
    let mut normalized = String::with_capacity(raw.len());
    let mut start_of_word = true;

    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_alphabetic() {
                if start_of_word {
                    normalized.push(ch.to_ascii_uppercase());
                } else {
                    normalized.push(ch.to_ascii_lowercase());
                }
            } else {
                normalized.push(ch);
            }
            start_of_word = false;
        } else {
            normalized.push(ch);
            start_of_word = true;
        }
    }

    normalized
}

fn gear_count(gears: &[NamedItemDto]) -> u8 {
    let capped = gears.len().min(usize::from(bs_core::MAX_GEARS));
    u8::try_from(capped).unwrap_or(0)
}

fn buffie_count(buffies: &BuffiesDto) -> u8 {
    u8::from(buffies.gadget) + u8::from(buffies.star_power) + u8::from(buffies.hyper_charge)
}

impl PlayerDto {
    /// Map wire data into the pure domain `PlayerProfile`.
    pub fn to_profile(&self) -> PlayerProfile {
        let player_tag = match bs_core::normalize_player_tag(&self.tag) {
            Ok(normalized) => normalized,
            Err(_) => self.tag.trim().trim_start_matches('#').to_ascii_uppercase(),
        };

        let brawlers = self
            .brawlers
            .iter()
            .map(|brawler| AccountBrawler {
                name: normalize_brawler_name(&brawler.name),
                id: u64::from(brawler.id),
                power_level: brawler.power,
                owned_gadget: !brawler.gadgets.is_empty(),
                owned_star_power: !brawler.star_powers.is_empty(),
                owned_gears: gear_count(&brawler.gears),
                owned_hypercharge: !brawler.hyper_charges.is_empty(),
                buffies: BuffieState::new(buffie_count(&brawler.buffies)),
            })
            .collect();

        PlayerProfile {
            player_tag,
            name: self.name.clone(),
            brawlers,
        }
    }
}

impl From<PlayerDto> for PlayerProfile {
    fn from(dto: PlayerDto) -> Self {
        dto.to_profile()
    }
}

impl From<&PlayerDto> for PlayerProfile {
    fn from(dto: &PlayerDto) -> Self {
        dto.to_profile()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_brawler_names_to_title_case() {
        assert_eq!(normalize_brawler_name("SHELLY"), "Shelly");
        assert_eq!(normalize_brawler_name("EL PRIMO"), "El Primo");
        assert_eq!(normalize_brawler_name("MR. P"), "Mr. P");
        assert_eq!(normalize_brawler_name("8-BIT"), "8-Bit");
        assert_eq!(normalize_brawler_name("R-T"), "R-T");
        assert_eq!(normalize_brawler_name("LARRY & LAWRIE"), "Larry & Lawrie");
        assert_eq!(normalize_brawler_name("  Shelly  "), "Shelly");
    }

    #[test]
    fn deduplicates_rotation_events_case_insensitively_with_windows() {
        let events = vec![
            EventRotationItemDto {
                event: EventInfoDto {
                    id: 1,
                    mode: "knockout5V5".to_string(),
                    map: "Crescendo".to_string(),
                },
                start_time: "2026-12-27T10:00:00Z".to_string(),
                end_time: "2026-12-27T12:00:00Z".to_string(),
            },
            EventRotationItemDto {
                event: EventInfoDto {
                    id: 2,
                    mode: "KNOCKOUT5V5".to_string(),
                    map: "crescendo".to_string(),
                },
                start_time: "2026-12-27T12:00:00Z".to_string(),
                end_time: "2026-12-27T14:00:00Z".to_string(),
            },
            EventRotationItemDto {
                event: EventInfoDto {
                    id: 3,
                    mode: "gemGrab".to_string(),
                    map: "Hard Rock Mine".to_string(),
                },
                start_time: "2026-12-27T10:00:00Z".to_string(),
                end_time: "2026-12-27T12:00:00Z".to_string(),
            },
        ];

        let grouped = deduplicate_events(&events);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].mode, "knockout5V5");
        assert_eq!(grouped[0].map_name, "Crescendo");
        assert_eq!(grouped[0].windows.len(), 2);
        assert_eq!(grouped[0].windows[0].start_time, "2026-12-27T10:00:00Z");
        assert_eq!(grouped[0].windows[1].end_time, "2026-12-27T14:00:00Z");
        assert_eq!(grouped[1].mode, "gemGrab");
        assert_eq!(grouped[1].windows.len(), 1);
    }

    #[test]
    fn maps_buffies_and_hypercharge_counts() {
        let dto = PlayerDto {
            tag: "#2pp0".to_string(),
            name: "Tester".to_string(),
            brawlers: vec![PlayerBrawlerDto {
                id: 7,
                name: "SPIKE".to_string(),
                power: 11,
                gadgets: vec![NamedItemDto::default()],
                star_powers: vec![NamedItemDto::default()],
                gears: vec![NamedItemDto::default(), NamedItemDto::default()],
                hyper_charges: vec![NamedItemDto::default()],
                buffies: BuffiesDto {
                    gadget: true,
                    star_power: false,
                    hyper_charge: true,
                },
                ..PlayerBrawlerDto::default()
            }],
            ..PlayerDto::default()
        };

        let profile = dto.to_profile();
        assert_eq!(profile.player_tag, "2PP0");
        assert_eq!(profile.brawlers.len(), 1);
        let brawler = &profile.brawlers[0];
        assert_eq!(brawler.name, "Spike");
        assert_eq!(brawler.id, 7);
        assert_eq!(brawler.power_level, 11);
        assert!(brawler.owned_gadget);
        assert!(brawler.owned_star_power);
        assert_eq!(brawler.owned_gears, 2);
        assert!(brawler.owned_hypercharge);
        assert_eq!(brawler.buffies.owned_count(), 2);
    }
}

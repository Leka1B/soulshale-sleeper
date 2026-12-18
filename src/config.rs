//! Settings, default config values, TOML parsing/validation and ignored-player persistence.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use crate::model::PlayerId;
use soulshale_plugin::Uuid as RawUuid;

/// Message formatting mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Legacy,
    Native,
}

/// Configured texts. Empty strings suppress the message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Messages {
    pub sleep_info: String,
    pub night_skip: Vec<String>,
    pub ignored: String,
    pub sleep_help_list: String,
    pub no_permission: String,
    pub player_not_found: String,
    pub self_ignore_off: String,
    pub self_ignore_on: String,
    pub other_ignore_off: String,
    pub other_ignore_on: String,
    pub other_already_ignored: String,
    pub invalid_state: String,
    pub config_reloaded: String,
    pub only_players: String,
    pub vote_title: String,
    pub vote_yes: String,
    pub vote_no: String,
    pub voted_yes: String,
    pub voted_no: String,
    pub no_vote: String,
    pub already_yes: String,
    pub already_no: String,
    pub vote_not_enabled: String,
    pub list_votes: String,
    pub skip_by_vote: String,
    pub vote_timed_out: String,
}

impl Default for Messages {
    fn default() -> Self {
        Self {
            sleep_info:
                "&aSleep > &7%percent% (%count%) out of a minimum of %percent_needed% sleeping."
                    .to_owned(),
            night_skip: vec![
                "&aSleep > &7At least %percent_needed% of online users sleeping (%count%), skipping the night."
                    .to_owned(),
            ],
            ignored: "&cSleep > &7You are still being ignored for sleep calculations!".to_owned(),
            sleep_help_list: "&cInvalid command, valid subcommands are: ".to_owned(),
            no_permission: "&cYou don't have permission for that.".to_owned(),
            player_not_found: "&c%player% not found.".to_owned(),
            self_ignore_off: "&aYou are no longer ignored from sleeping.".to_owned(),
            self_ignore_on: "&cYou are now ignored from sleeping.".to_owned(),
            other_ignore_off: "&a%player% is no longer ignored from sleeping.".to_owned(),
            other_ignore_on: "&c%player% is now ignored from sleeping.".to_owned(),
            other_already_ignored: "&c%player% is already ignored from sleeping.".to_owned(),
            invalid_state: "&c%input% is not TRUE or FALSE.".to_owned(),
            config_reloaded: "&aSleep config reloaded.".to_owned(),
            only_players: "&cThis command can only be run by players.".to_owned(),
            vote_title: "&aSleep > &7Vote below on skipping the night:".to_owned(),
            vote_yes: "&a&lYes".to_owned(),
            vote_no: "&c&lNo".to_owned(),
            voted_yes: "&aYou voted to skip the night.".to_owned(),
            voted_no: "&aYou voted not to skip the night.".to_owned(),
            no_vote: "&cYour world isn't voting on a night skip.".to_owned(),
            already_yes: "&cYou have already voted yes.".to_owned(),
            already_no: "&cYou have already voted no.".to_owned(),
            vote_not_enabled: "&cVoting is not enabled.".to_owned(),
            list_votes: "&7Votes: &aYes: &7%yes% &cNo: &7%no%".to_owned(),
            skip_by_vote: "&aSleep > &7The vote has decided to skip the night!".to_owned(),
            vote_timed_out: "&aSleep > &cThe vote ended without skipping the night.".to_owned(),
        }
    }
}

/// Runtime settings, parsed once and replaced atomically on reload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub format: Format,
    pub use_animation: bool,
    pub skip_percentage: i64,
    pub skip_speed: i64,
    pub delay_sleep: bool,
    pub delay_seconds: i64,
    pub actionbar_messages: bool,
    pub persistent_sleep_info: bool,
    pub persistence_time: i64,
    pub day_time: i64,
    pub night_time: i64,
    pub broadcast_sleep_info: bool,
    pub vote_skip: bool,
    pub yes_multiplier: i64,
    pub no_multiplier: i64,
    pub skip_vote_percent: i64,
    pub block_beds_after_voting: bool,
    pub bossbar_vote_count: bool,
    pub actionbar_vote_count: bool,
    pub send_votes_on_start: bool,
    pub start_without_sleep: bool,
    pub max_vote_time: i64,
    pub limited_vote_time: bool,
    pub automatic_start: bool,
    pub messages: Messages,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            format: Format::Legacy,
            use_animation: true,
            skip_percentage: 25,
            skip_speed: 100,
            delay_sleep: false,
            delay_seconds: 4,
            actionbar_messages: false,
            persistent_sleep_info: false,
            persistence_time: 30,
            day_time: 0,
            night_time: 12542,
            broadcast_sleep_info: false,
            vote_skip: false,
            yes_multiplier: 1,
            no_multiplier: 1,
            skip_vote_percent: 50,
            block_beds_after_voting: false,
            bossbar_vote_count: true,
            actionbar_vote_count: false,
            send_votes_on_start: true,
            start_without_sleep: false,
            max_vote_time: 60,
            limited_vote_time: false,
            automatic_start: false,
            messages: Messages::default(),
        }
    }
}

/// Result of parsing a config file.
#[derive(Debug)]
pub struct Parsed {
    pub settings: Settings,
    pub warnings: Vec<String>,
}

/// Parses a TOML config. `strict` rejects out-of-range values (reload); otherwise they warn
/// and fall back to their defaults (startup). Wrong types always warn and use the default.
#[allow(
    clippy::too_many_lines,
    reason = "one linear mapping from TOML keys to Settings keeps the schema auditable"
)]
pub fn parse(text: &str, strict: bool) -> Result<Parsed, String> {
    let value: toml::Value = toml::from_str(text).map_err(|e| format!("invalid TOML: {e}"))?;
    let table = value
        .as_table()
        .ok_or_else(|| "config root is not a table".to_owned())?;
    let mut parsed = Parsed {
        settings: Settings::default(),
        warnings: Vec::new(),
    };
    let s = &mut parsed.settings;

    s.format = match table.get("format") {
        None => s.format,
        Some(toml::Value::String(v)) if v.eq_ignore_ascii_case("legacy") => Format::Legacy,
        Some(toml::Value::String(v)) if v.eq_ignore_ascii_case("native") => Format::Native,
        Some(toml::Value::String(v)) => {
            parsed.warnings.push(format!(
                "format = {v:?} is not legacy or native, using legacy"
            ));
            Format::Legacy
        }
        Some(_) => {
            parsed
                .warnings
                .push("format has the wrong type, using legacy".to_owned());
            Format::Legacy
        }
    };

    s.use_animation = read_bool(
        table,
        "use_animation",
        s.use_animation,
        &mut parsed.warnings,
    );
    s.skip_percentage = read_int(
        table,
        "skip_percentage",
        s.skip_percentage,
        0,
        100,
        strict,
        &mut parsed.warnings,
    )?;
    s.skip_speed = read_int(
        table,
        "skip_speed",
        s.skip_speed,
        1,
        i64::MAX,
        strict,
        &mut parsed.warnings,
    )?;
    s.delay_sleep = read_bool(table, "delay_sleep", s.delay_sleep, &mut parsed.warnings);
    s.delay_seconds = read_int(
        table,
        "delay_seconds",
        s.delay_seconds,
        0,
        i64::MAX / 20,
        strict,
        &mut parsed.warnings,
    )?;
    s.actionbar_messages = read_bool(
        table,
        "actionbar_messages",
        s.actionbar_messages,
        &mut parsed.warnings,
    );
    s.persistent_sleep_info = read_bool(
        table,
        "persistent_sleep_info",
        s.persistent_sleep_info,
        &mut parsed.warnings,
    );
    s.persistence_time = read_int(
        table,
        "persistence_time",
        s.persistence_time,
        0,
        i64::MAX / 20,
        strict,
        &mut parsed.warnings,
    )?;
    s.day_time = read_int(
        table,
        "day_time",
        s.day_time,
        0,
        24_000,
        strict,
        &mut parsed.warnings,
    )?;
    s.night_time = read_int(
        table,
        "night_time",
        s.night_time,
        0,
        24_000,
        strict,
        &mut parsed.warnings,
    )?;
    s.broadcast_sleep_info = read_bool(
        table,
        "broadcast_sleep_info",
        s.broadcast_sleep_info,
        &mut parsed.warnings,
    );
    s.vote_skip = read_bool(table, "vote_skip", s.vote_skip, &mut parsed.warnings);
    s.yes_multiplier = read_int(
        table,
        "yes_multiplier",
        s.yes_multiplier,
        i64::MIN,
        i64::MAX,
        strict,
        &mut parsed.warnings,
    )?;
    s.no_multiplier = read_int(
        table,
        "no_multiplier",
        s.no_multiplier,
        i64::MIN,
        i64::MAX,
        strict,
        &mut parsed.warnings,
    )?;
    s.skip_vote_percent = read_int(
        table,
        "skip_vote_percent",
        s.skip_vote_percent,
        0,
        100,
        strict,
        &mut parsed.warnings,
    )?;
    s.block_beds_after_voting = read_bool(
        table,
        "block_beds_after_voting",
        s.block_beds_after_voting,
        &mut parsed.warnings,
    );
    s.bossbar_vote_count = read_bool(
        table,
        "bossbar_vote_count",
        s.bossbar_vote_count,
        &mut parsed.warnings,
    );
    s.actionbar_vote_count = read_bool(
        table,
        "actionbar_vote_count",
        s.actionbar_vote_count,
        &mut parsed.warnings,
    );
    s.send_votes_on_start = read_bool(
        table,
        "send_votes_on_start",
        s.send_votes_on_start,
        &mut parsed.warnings,
    );
    s.start_without_sleep = read_bool(
        table,
        "start_without_sleep",
        s.start_without_sleep,
        &mut parsed.warnings,
    );
    s.max_vote_time = read_int(
        table,
        "max_vote_time",
        s.max_vote_time,
        0,
        i64::MAX / 20,
        strict,
        &mut parsed.warnings,
    )?;
    s.limited_vote_time = read_bool(
        table,
        "limited_vote_time",
        s.limited_vote_time,
        &mut parsed.warnings,
    );
    s.automatic_start = read_bool(
        table,
        "automatic_start",
        s.automatic_start,
        &mut parsed.warnings,
    );

    match table.get("messages") {
        None => {}
        Some(toml::Value::Table(messages)) => {
            let defaults = Messages::default();
            let m = &mut s.messages;
            read_message(
                messages,
                "sleep_info",
                &defaults.sleep_info,
                &mut m.sleep_info,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "ignored",
                &defaults.ignored,
                &mut m.ignored,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "sleep_help_list",
                &defaults.sleep_help_list,
                &mut m.sleep_help_list,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "no_permission",
                &defaults.no_permission,
                &mut m.no_permission,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "player_not_found",
                &defaults.player_not_found,
                &mut m.player_not_found,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "self_ignore_off",
                &defaults.self_ignore_off,
                &mut m.self_ignore_off,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "self_ignore_on",
                &defaults.self_ignore_on,
                &mut m.self_ignore_on,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "other_ignore_off",
                &defaults.other_ignore_off,
                &mut m.other_ignore_off,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "other_ignore_on",
                &defaults.other_ignore_on,
                &mut m.other_ignore_on,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "other_already_ignored",
                &defaults.other_already_ignored,
                &mut m.other_already_ignored,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "invalid_state",
                &defaults.invalid_state,
                &mut m.invalid_state,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "config_reloaded",
                &defaults.config_reloaded,
                &mut m.config_reloaded,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "only_players",
                &defaults.only_players,
                &mut m.only_players,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "vote_title",
                &defaults.vote_title,
                &mut m.vote_title,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "vote_yes",
                &defaults.vote_yes,
                &mut m.vote_yes,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "vote_no",
                &defaults.vote_no,
                &mut m.vote_no,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "voted_yes",
                &defaults.voted_yes,
                &mut m.voted_yes,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "voted_no",
                &defaults.voted_no,
                &mut m.voted_no,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "no_vote",
                &defaults.no_vote,
                &mut m.no_vote,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "already_yes",
                &defaults.already_yes,
                &mut m.already_yes,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "already_no",
                &defaults.already_no,
                &mut m.already_no,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "vote_not_enabled",
                &defaults.vote_not_enabled,
                &mut m.vote_not_enabled,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "list_votes",
                &defaults.list_votes,
                &mut m.list_votes,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "skip_by_vote",
                &defaults.skip_by_vote,
                &mut m.skip_by_vote,
                &mut parsed.warnings,
            );
            read_message(
                messages,
                "vote_timed_out",
                &defaults.vote_timed_out,
                &mut m.vote_timed_out,
                &mut parsed.warnings,
            );
            match messages.get("night_skip") {
                None => {}
                Some(toml::Value::Array(items)) => {
                    let mut list = Vec::with_capacity(items.len());
                    for item in items {
                        match item {
                            toml::Value::String(s) => list.push(s.clone()),
                            _ => parsed.warnings.push(
                                "messages.night_skip contains a non-string entry, ignoring it"
                                    .to_owned(),
                            ),
                        }
                    }
                    if list.is_empty() {
                        parsed
                            .warnings
                            .push("messages.night_skip is empty, using the default".to_owned());
                    } else {
                        m.night_skip = list;
                    }
                }
                Some(toml::Value::String(s)) => {
                    m.night_skip = vec![s.clone()];
                }
                Some(_) => {
                    parsed.warnings.push(
                        "messages.night_skip has the wrong type, using the default".to_owned(),
                    );
                }
            }
        }
        Some(_) => {
            parsed
                .warnings
                .push("messages has the wrong type, using defaults".to_owned());
        }
    }

    Ok(parsed)
}

fn read_bool(
    table: &toml::map::Map<String, toml::Value>,
    key: &str,
    default: bool,
    warnings: &mut Vec<String>,
) -> bool {
    match table.get(key) {
        None => default,
        Some(toml::Value::Boolean(v)) => *v,
        Some(_) => {
            warnings.push(format!("{key} has the wrong type, using {default}"));
            default
        }
    }
}

fn read_int(
    table: &toml::map::Map<String, toml::Value>,
    key: &str,
    default: i64,
    min: i64,
    max: i64,
    strict: bool,
    warnings: &mut Vec<String>,
) -> Result<i64, String> {
    match table.get(key) {
        None => Ok(default),
        Some(toml::Value::Integer(v)) if (min..=max).contains(v) => Ok(*v),
        Some(toml::Value::Integer(v)) => {
            let message = format!("{key} = {v} is out of range ({min} to {max}), using {default}");
            if strict {
                Err(message)
            } else {
                warnings.push(message);
                Ok(default)
            }
        }
        Some(_) => {
            warnings.push(format!("{key} has the wrong type, using {default}"));
            Ok(default)
        }
    }
}

fn read_message(
    table: &toml::map::Map<String, toml::Value>,
    key: &str,
    _default: &str,
    out: &mut String,
    warnings: &mut Vec<String>,
) {
    match table.get(key) {
        None => {}
        Some(toml::Value::String(v)) => v.clone_into(out),
        Some(_) => {
            warnings.push(format!("messages.{key} has the wrong type, using default"));
        }
    }
}

/// Parses canonical dashed UUIDs from `text`, returning the valid ones and warning lines.
pub fn parse_ignored(text: &str) -> (HashSet<PlayerId>, Vec<String>) {
    let mut set = HashSet::new();
    let mut warnings = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match parse_uuid(line) {
            Some(uuid) => {
                set.insert(uuid);
            }
            None => warnings.push(format!(
                "ignored.txt line {} is not a UUID: {line}",
                index + 1
            )),
        }
    }
    (set, warnings)
}

/// Writes ignored UUIDs atomically (temp file in the same directory, then rename).
pub fn save_ignored(dir: &Path, ignored: &HashSet<PlayerId>) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let path = dir.join("ignored.txt");
    let tmp = dir.join("ignored.txt.tmp");
    let mut text = String::new();
    let mut lines: Vec<PlayerId> = ignored.iter().copied().collect();
    lines.sort_unstable_by_key(|u| (u.0.hi, u.0.lo));
    for uuid in lines {
        let line = format_uuid(uuid);
        let _ = writeln!(text, "{line}");
    }
    fs::write(&tmp, text)?;
    if let Err(error) = fs::rename(&tmp, &path) {
        if path.exists() {
            fs::remove_file(&path)?;
            fs::rename(&tmp, &path)?;
        } else {
            return Err(error);
        }
    }
    Ok(())
}

/// Formats a UUID in canonical dashed lowercase form.
pub fn format_uuid(uuid: PlayerId) -> String {
    let v = uuid.0.to_u128();
    format!(
        "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        (v >> 96) & 0xffff_ffff,
        (v >> 80) & 0xffff,
        (v >> 64) & 0xffff,
        (v >> 48) & 0xffff,
        v & 0xffff_ffff_ffff
    )
}

/// Parses a UUID with or without dashes; returns `None` for anything else.
pub fn parse_uuid(text: &str) -> Option<PlayerId> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u128::from_str_radix(&hex, 16)
        .ok()
        .map(|v| PlayerId(RawUuid::from_u128(v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_shipped_config() {
        let parsed = parse(include_str!("../config.toml"), true).expect("valid shipped config");
        assert_eq!(parsed.settings, Settings::default());
        assert!(parsed.warnings.is_empty(), "{:?}", parsed.warnings);
    }

    #[test]
    fn missing_keys_use_defaults() {
        let parsed = parse("", true).expect("empty config");
        assert_eq!(parsed.settings, Settings::default());
    }

    #[test]
    fn mapping_maps_original_names() {
        let text = r#"
format = "native"
use_animation = false
skip_percentage = 40
skip_speed = 150
delay_sleep = true
delay_seconds = 2
actionbar_messages = true
persistent_sleep_info = true
persistence_time = 10
day_time = 1000
night_time = 13000
broadcast_sleep_info = true
vote_skip = true
yes_multiplier = 2
no_multiplier = 3
skip_vote_percent = 60
block_beds_after_voting = true
bossbar_vote_count = false
actionbar_vote_count = true
send_votes_on_start = false
start_without_sleep = true
max_vote_time = 30
limited_vote_time = true
automatic_start = true
[messages]
sleep_info = "one"
night_skip = ["a", "b"]
ignored = "two"
"#;
        let parsed = parse(text, true).expect("valid");
        let s = parsed.settings;
        assert_eq!(s.format, Format::Native);
        assert!(!s.use_animation);
        assert_eq!(s.skip_percentage, 40);
        assert_eq!(s.skip_speed, 150);
        assert!(s.delay_sleep);
        assert_eq!(s.delay_seconds, 2);
        assert!(s.actionbar_messages);
        assert!(s.persistent_sleep_info);
        assert_eq!(s.persistence_time, 10);
        assert_eq!(s.day_time, 1000);
        assert_eq!(s.night_time, 13000);
        assert!(s.broadcast_sleep_info);
        assert!(s.vote_skip);
        assert_eq!(s.yes_multiplier, 2);
        assert_eq!(s.no_multiplier, 3);
        assert_eq!(s.skip_vote_percent, 60);
        assert!(s.block_beds_after_voting);
        assert!(!s.bossbar_vote_count);
        assert!(s.actionbar_vote_count);
        assert!(!s.send_votes_on_start);
        assert!(s.start_without_sleep);
        assert_eq!(s.max_vote_time, 30);
        assert!(s.limited_vote_time);
        assert!(s.automatic_start);
        assert_eq!(s.messages.sleep_info, "one");
        assert_eq!(s.messages.night_skip, vec!["a", "b"]);
        assert_eq!(s.messages.ignored, "two");
        assert_eq!(s.messages.no_permission, Messages::default().no_permission);
    }

    #[test]
    fn bad_types_warn_and_default() {
        let parsed = parse(
            "skip_percentage = \"lots\"\nuse_animation = 1\nformat = \"weird\"\n[messages]\nsleep_info = 4\n",
            false,
        )
        .expect("parse");
        assert_eq!(parsed.settings, Settings::default());
        assert_eq!(parsed.warnings.len(), 4);
    }

    #[test]
    fn out_of_range_startup_defaults_and_reload_rejects() {
        let text = "skip_percentage = 150\nskip_speed = 0\n";
        let startup = parse(text, false).expect("startup");
        assert_eq!(startup.settings, Settings::default());
        assert_eq!(startup.warnings.len(), 2);
        assert!(parse(text, true).is_err());
    }

    #[test]
    fn malformed_toml_fails() {
        assert!(parse("skip_percentage = [", true).is_err());
        assert!(parse("skip_percentage = [", false).is_err());
    }

    #[test]
    fn night_skip_accepts_string_or_array() {
        let one = parse("[messages]\nnight_skip = \"solo\"", true).expect("string");
        assert_eq!(one.settings.messages.night_skip, vec!["solo"]);
        let bad = parse("[messages]\nnight_skip = 5", true).expect("wrong type");
        assert_eq!(
            bad.settings.messages.night_skip,
            Messages::default().night_skip
        );
        assert_eq!(bad.warnings.len(), 1);
    }

    #[test]
    fn uuid_roundtrip_and_ignored_parsing() {
        let uuid = PlayerId(RawUuid::from_u128(
            0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
        ));
        assert_eq!(format_uuid(uuid), "01234567-89ab-cdef-fedc-ba9876543210");
        assert_eq!(
            parse_uuid("01234567-89ab-cdef-fedc-ba9876543210"),
            Some(uuid)
        );
        assert_eq!(parse_uuid("0123456789abcdeffedcba9876543210"), Some(uuid));
        assert_eq!(parse_uuid("nope"), None);
        let (set, warnings) = parse_ignored("01234567-89ab-cdef-fedc-ba9876543210\nnot-a-uuid\n\n");
        assert_eq!(set.len(), 1);
        assert!(set.contains(&uuid));
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn ignored_write_is_atomic_and_sorted() {
        let dir =
            std::env::temp_dir().join(format!("soulshale-sleeper-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut set = HashSet::new();
        let b = PlayerId(RawUuid::from_u128(2));
        let a = PlayerId(RawUuid::from_u128(1));
        set.insert(b);
        set.insert(a);
        save_ignored(&dir, &set).expect("save");
        let text = fs::read_to_string(dir.join("ignored.txt")).expect("read");
        assert_eq!(
            text,
            "00000000-0000-0000-0000-000000000001\n00000000-0000-0000-0000-000000000002\n"
        );
        assert!(!dir.join("ignored.txt.tmp").exists());
        let (loaded, warnings) = parse_ignored(&text);
        assert_eq!(loaded, set);
        assert_eq!(warnings.len(), 0);
        let _ = fs::remove_dir_all(&dir);
    }
}

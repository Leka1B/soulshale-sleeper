//! State types and pure transitions. All host interaction goes through [`Host`].

use std::collections::{HashMap, HashSet};

use soulshale_plugin::{Result, Text, abi};
use soulshale_plugin::{Uuid as RawUuid, WorldHandle as RawWorld};

/// A player UUID; the ABI record does not implement `Eq`/`Hash`, so map keys wrap it.
#[derive(Clone, Copy, Debug)]
pub struct PlayerId(pub RawUuid);

impl PlayerId {
    pub fn raw(self) -> RawUuid {
        self.0
    }
}

impl PartialEq for PlayerId {
    fn eq(&self, other: &Self) -> bool {
        self.0.hi == other.0.hi && self.0.lo == other.0.lo
    }
}

impl Eq for PlayerId {}

impl std::hash::Hash for PlayerId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.0.hi);
        state.write_u64(self.0.lo);
    }
}

/// A world handle with generation; hashable by its two numbers.
#[derive(Clone, Copy, Debug)]
pub struct WorldId(pub RawWorld);

impl WorldId {
    pub fn raw(self) -> RawWorld {
        self.0
    }
}

impl PartialEq for WorldId {
    fn eq(&self, other: &Self) -> bool {
        self.0.index == other.0.index && self.0.generation == other.0.generation
    }
}

impl Eq for WorldId {}

impl std::hash::Hash for WorldId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u32(self.0.index);
        state.write_u32(self.0.generation);
    }
}

use crate::config::Settings;
use crate::render::{self, to_text};

pub const TICKS_PER_SECOND: u64 = 20;
pub const NON_ANIMATED_DELAY: u64 = 120;
pub const CLEANUP_DELAY: u64 = 20;

/// One online player as reported by the host at startup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnlinePlayer {
    pub uuid: PlayerId,
    pub world: WorldId,
    pub game_mode: u32,
}

/// How a message reaches a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Chat,
    ActionBar,
}

/// Boss bar operations the model requests from the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BarOp {
    Create {
        key: String,
        name: Text,
    },
    Rename {
        key: String,
        name: Text,
    },
    Show {
        key: String,
        player: PlayerId,
        shown: bool,
    },
    Remove {
        key: String,
    },
}

/// Game and persistence boundary used by the state machine.
pub trait Host {
    fn world_time(&self, world: WorldId) -> Result<i64>;
    fn set_world_time(&self, world: WorldId, time: i64) -> Result<()>;
    fn clear_weather(&self, world: WorldId) -> Result<()>;
    fn worlds(&self) -> Result<Vec<WorldId>>;
    fn world_name(&self, world: WorldId) -> Option<String>;
    fn online_players(&self) -> Result<Vec<OnlinePlayer>>;
    fn online_name(&self, player: PlayerId) -> Option<String>;
    fn online_uuid_by_name(&self, name: &str) -> Option<PlayerId>;
    fn online_names(&self) -> Vec<String>;
    fn has_permission(&self, player: PlayerId, node: &str) -> bool;
    fn send(&self, player: PlayerId, text: Text, delivery: Delivery) -> Result<()>;
    fn bar(&self, op: BarOp) -> Result<()>;
    /// Reads and parses `config.toml`; `strict` rejects out-of-range values.
    fn load_settings(&self, strict: bool) -> std::result::Result<Settings, String>;
    /// Reads `ignored.txt`, logging warnings for malformed lines and read failures other than a missing file.
    fn load_ignored(&self) -> HashSet<PlayerId>;
    /// Atomically writes `ignored.txt`, returning an error message on failure.
    fn save_ignored(&self, ignored: &HashSet<PlayerId>) -> std::result::Result<(), String>;
    fn log_warn(&self, message: &str);
}

/// Which command source ran a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    Player(PlayerId),
    Console,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presence {
    pub world: WorldId,
    pub game_mode: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingSleep {
    pub player: PlayerId,
    pub world: WorldId,
    pub due: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatestSleep {
    pub player: PlayerId,
    pub expires: u64,
    pub next_resend: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vote {
    pub yes: HashSet<PlayerId>,
    pub no: HashSet<PlayerId>,
    pub remaining_ticks: Option<u32>,
    pub next_actionbar_tick: Option<u64>,
    pub bar_key: Option<String>,
    pub bar_yes: u32,
    pub bar_no: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkipRun {
    pub animated: bool,
    pub due_tick: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorldState {
    pub eligible: u32,
    pub sleepers: Vec<PlayerId>,
    pub skip: Option<SkipRun>,
    pub recently_skipped_until: Option<u64>,
    pub latest_sleep: Option<Box<LatestSleep>>,
    pub vote: Option<Vote>,
    pub auto_voted_night: bool,
}

impl WorldState {
    fn is_empty(&self) -> bool {
        self.eligible == 0
            && self.sleepers.is_empty()
            && self.skip.is_none()
            && self.recently_skipped_until.is_none()
            && self.latest_sleep.is_none()
            && self.vote.is_none()
            && !self.auto_voted_night
    }

    fn skipping(&self) -> bool {
        self.skip.is_some()
    }

    fn recently_skipped(&self) -> bool {
        self.recently_skipped_until.is_some()
    }
}

/// The plugin state machine.
#[derive(Debug)]
pub struct Model {
    pub settings: Settings,
    pub ignored: HashSet<PlayerId>,
    pub presence: HashMap<PlayerId, Presence>,
    pub worlds: HashMap<WorldId, WorldState>,
    pub pending: Vec<PendingSleep>,
    pub debug_players: HashSet<PlayerId>,
    pub scratch: String,
    pub now: u64,
    pending_rest: Vec<PendingSleep>,
    tick_worlds: Vec<WorldId>,
    tick_votes: Vec<WorldId>,
    next_bar_id: u64,
}

impl Model {
    pub fn new(settings: Settings, ignored: HashSet<PlayerId>) -> Self {
        Self {
            settings,
            ignored,
            presence: HashMap::new(),
            worlds: HashMap::new(),
            pending: Vec::new(),
            debug_players: HashSet::new(),
            scratch: String::new(),
            now: 0,
            pending_rest: Vec::new(),
            tick_worlds: Vec::with_capacity(8),
            tick_votes: Vec::with_capacity(4),
            next_bar_id: 1,
        }
    }

    /// Loads settings and ignored players from the host and builds presence. An invalid config
    /// fails plugin startup.
    pub fn init(&mut self, host: &impl Host) -> std::result::Result<(), String> {
        self.settings = host.load_settings(false)?;
        self.ignored = host.load_ignored();
        let online = host.online_players().map_err(|e| {
            format!(
                "reading online players: {}",
                e.message().unwrap_or("unknown error")
            )
        })?;
        for player in online {
            self.presence.insert(
                player.uuid,
                Presence {
                    world: player.world,
                    game_mode: player.game_mode,
                },
            );
            if self.is_eligible(player.uuid) {
                self.world_mut(player.world).eligible += 1;
            }
        }
        Ok(())
    }

    pub fn world_mut(&mut self, world: WorldId) -> &mut WorldState {
        self.worlds.entry(world).or_default()
    }

    pub fn world(&self, world: WorldId) -> Option<&WorldState> {
        self.worlds.get(&world)
    }

    pub(crate) fn cleanup_world(&mut self, world: WorldId) {
        if self.worlds.get(&world).is_some_and(WorldState::is_empty) {
            self.worlds.remove(&world);
        }
    }

    fn is_eligible(&self, player: PlayerId) -> bool {
        !self.ignored.contains(&player)
            && self
                .presence
                .get(&player)
                .is_some_and(|p| Self::eligible_mode(p.game_mode))
    }

    fn eligible_mode(mode: u32) -> bool {
        mode != abi::game_mode::CREATIVE && mode != abi::game_mode::SPECTATOR
    }

    fn world_players(&self, world: WorldId) -> Vec<PlayerId> {
        self.presence
            .iter()
            .filter(|(_, p)| p.world == world)
            .map(|(u, _)| *u)
            .collect()
    }

    /// Recomputes eligibility deltas for a presence change.
    fn set_presence(&mut self, player: PlayerId, new: Option<Presence>) {
        let old = self.presence.remove(&player);
        if let Some(old) = old {
            let was_eligible =
                !self.ignored.contains(&player) && Self::eligible_mode(old.game_mode);
            if was_eligible && let Some(ws) = self.worlds.get_mut(&old.world) {
                ws.eligible = ws.eligible.saturating_sub(1);
            }
            self.cleanup_world(old.world);
        }
        if let Some(new) = new {
            self.presence.insert(player, new);
            if self.is_eligible(player) {
                self.world_mut(new.world).eligible += 1;
            }
        }
    }

    fn remove_sleeper(&mut self, world: WorldId, player: PlayerId) -> bool {
        if let Some(ws) = self.worlds.get_mut(&world)
            && let Some(pos) = ws.sleepers.iter().position(|u| *u == player)
        {
            ws.sleepers.remove(pos);
            if ws.sleepers.is_empty() {
                ws.latest_sleep = None;
            }
            return true;
        }
        false
    }

    fn remove_pending_for(&mut self, player: PlayerId) {
        self.pending.retain(|p| p.player != player);
    }

    fn remove_vote(&mut self, world: WorldId, player: PlayerId) {
        if let Some(ws) = self.worlds.get_mut(&world)
            && let Some(vote) = ws.vote.as_mut()
        {
            vote.yes.remove(&player);
            vote.no.remove(&player);
        }
    }

    /// Sends a rendered message. Empty messages are skipped.
    pub(crate) fn send_rendered(
        &self,
        host: &impl Host,
        player: PlayerId,
        rendered: &str,
        route: Route,
    ) {
        let delivery = match route {
            Route::Gameplay => {
                if self.settings.actionbar_messages {
                    Delivery::ActionBar
                } else {
                    Delivery::Chat
                }
            }
            Route::Chat => Delivery::Chat,
            Route::ActionBar => Delivery::ActionBar,
        };
        if let Some(text) = to_text(rendered, self.settings.format) {
            let _ = host.send(player, text, delivery);
        }
    }

    fn broadcast_world(&self, host: &impl Host, world: WorldId, rendered: &str, route: Route) {
        for player in self.world_players(world) {
            self.send_rendered(host, player, rendered, route);
        }
    }

    fn broadcast_debug(&self, host: &impl Host, message: &str) {
        if self.debug_players.is_empty() {
            return;
        }
        let text = debug_text(message);
        for player in &self.debug_players {
            if self.presence.contains_key(player) {
                let _ = host.send(*player, text.clone(), Delivery::Chat);
            }
        }
    }

    fn send_debug(&self, host: &impl Host, player: PlayerId, message: &str) {
        if self.debug_players.contains(&player) {
            let _ = host.send(player, debug_text(message), Delivery::Chat);
        }
    }

    // ---- presence events -------------------------------------------------

    pub fn on_join(&mut self, host: &impl Host, player: PlayerId, world: WorldId, game_mode: u32) {
        self.set_presence(player, Some(Presence { world, game_mode }));
        let ignored_notice = if self.ignored.contains(&player) {
            let (count, eligible) = self
                .worlds
                .get(&world)
                .map_or((0, 0), |ws| (ws.sleepers.len(), ws.eligible));
            let pct = format!(
                "{}%",
                render::format_percent(u32::try_from(count).unwrap_or(u32::MAX), eligible)
            );
            let cnt = count.to_string();
            let needed = render::count_needed(eligible, self.settings.skip_percentage).to_string();
            let pct_needed = format!("{}%", self.settings.skip_percentage);
            let name = host.online_name(player).unwrap_or_default();
            let mut out = String::new();
            render::render(
                &self.settings.messages.ignored,
                &[
                    ("percent", &pct),
                    ("count", &cnt),
                    ("percent_needed", &pct_needed),
                    ("count_needed", &needed),
                    ("player", &name),
                ],
                &mut out,
            );
            Some(out)
        } else {
            None
        };
        if let Some(notice) = ignored_notice {
            self.send_rendered(host, player, &notice, Route::Gameplay);
        }
        if self.settings.bossbar_vote_count
            && let Some(key) = self
                .worlds
                .get(&world)
                .and_then(|ws| ws.vote.as_ref())
                .and_then(|v| v.bar_key.clone())
        {
            let _ = host.bar(BarOp::Show {
                key,
                player,
                shown: true,
            });
        }
    }

    pub fn on_leave(&mut self, host: &impl Host, player: PlayerId) {
        let old = self.presence.get(&player).copied();
        if let Some(old) = old {
            self.remove_sleeper(old.world, player);
            self.remove_vote(old.world, player);
            if let Some(key) = self
                .worlds
                .get(&old.world)
                .and_then(|ws| ws.vote.as_ref())
                .and_then(|v| v.bar_key.clone())
            {
                let _ = host.bar(BarOp::Show {
                    key,
                    player,
                    shown: false,
                });
            }
        }
        self.remove_pending_for(player);
        self.set_presence(player, None);
    }

    pub fn on_change_world(&mut self, host: &impl Host, player: PlayerId, new_world: WorldId) {
        let Some(old) = self.presence.get(&player).copied() else {
            if let Ok(info) = Self::player_game_mode(host, player) {
                self.set_presence(
                    player,
                    Some(Presence {
                        world: new_world,
                        game_mode: info,
                    }),
                );
                self.show_world_bar(host, new_world, player);
            }
            return;
        };
        if old.world == new_world {
            return;
        }
        self.remove_sleeper(old.world, player);
        self.remove_pending_for(player);
        self.remove_vote(old.world, player);
        if let Some(key) = self
            .worlds
            .get(&old.world)
            .and_then(|ws| ws.vote.as_ref())
            .and_then(|v| v.bar_key.clone())
        {
            let _ = host.bar(BarOp::Show {
                key,
                player,
                shown: false,
            });
        }
        self.set_presence(
            player,
            Some(Presence {
                world: new_world,
                game_mode: old.game_mode,
            }),
        );
        self.show_world_bar(host, new_world, player);
    }

    fn player_game_mode(host: &impl Host, player: PlayerId) -> Result<u32> {
        Ok(host
            .online_players()?
            .into_iter()
            .find(|p| p.uuid == player)
            .map_or(abi::game_mode::SURVIVAL, |p| p.game_mode))
    }

    fn show_world_bar(&self, host: &impl Host, world: WorldId, player: PlayerId) {
        if let Some(key) = self
            .worlds
            .get(&world)
            .and_then(|ws| ws.vote.as_ref())
            .and_then(|v| v.bar_key.clone())
        {
            let _ = host.bar(BarOp::Show {
                key,
                player,
                shown: true,
            });
        }
    }

    pub fn on_game_mode_change(&mut self, player: PlayerId, to: u32) {
        let Some(old) = self.presence.get(&player).copied() else {
            return;
        };
        if old.game_mode == to {
            return;
        }
        let was = !self.ignored.contains(&player) && Self::eligible_mode(old.game_mode);
        let now = !self.ignored.contains(&player) && Self::eligible_mode(to);
        if was && !now {
            if let Some(ws) = self.worlds.get_mut(&old.world) {
                ws.eligible = ws.eligible.saturating_sub(1);
            }
            self.remove_vote(old.world, player);
        } else if !was && now {
            self.world_mut(old.world).eligible += 1;
        }
        self.presence.insert(
            player,
            Presence {
                world: old.world,
                game_mode: to,
            },
        );
        self.cleanup_world(old.world);
    }

    pub fn on_world_unload(&mut self, host: &impl Host, world: WorldId) {
        self.pending.retain(|p| p.world != world);
        self.presence.retain(|_, p| p.world != world);
        if let Some(ws) = self.worlds.remove(&world)
            && let Some(key) = ws.vote.and_then(|v| v.bar_key)
        {
            let _ = host.bar(BarOp::Remove { key });
        }
    }

    // ---- sleep -----------------------------------------------------------

    fn in_day_window(&self, time: i64) -> bool {
        in_day_window(time, self.settings.day_time)
    }

    fn is_night(&self, time: i64) -> bool {
        let t = time.rem_euclid(24_000);
        t >= self.settings.night_time.rem_euclid(24_000)
    }

    pub fn on_bed_enter(&mut self, host: &impl Host, player: PlayerId, world: WorldId) -> bool {
        if !self.presence.contains_key(&player) {
            return false;
        }
        if self.settings.vote_skip
            && self.settings.block_beds_after_voting
            && self
                .worlds
                .get(&world)
                .and_then(|ws| ws.vote.as_ref())
                .is_some_and(|v| v.yes.contains(&player) || v.no.contains(&player))
        {
            self.vote_yes(host, player, self.now, Route::Gameplay);
            return true;
        }
        if self.ignored.contains(&player) {
            return false;
        }
        // Only one pending entry per player.
        self.pending.retain(|p| p.player != player);
        let delay = if self.settings.delay_sleep {
            ticks(self.settings.delay_seconds)
        } else {
            0
        };
        self.pending.push(PendingSleep {
            player,
            world,
            due: self.now.saturating_add(delay),
        });
        if delay == 0 {
            self.complete_pending(host, self.now);
        }
        false
    }

    /// Whether a vanilla time skip must be cancelled. Only the night-sleep skip is ours.
    pub fn cancels_time_skip(reason: u32) -> bool {
        reason == abi::events::time_skip_reason::NIGHT_SKIP
    }

    pub fn on_bed_leave(&mut self, host: &impl Host, player: PlayerId, world: WorldId) {
        self.remove_pending_for(player);
        let counted = self.remove_sleeper(world, player);
        if !counted {
            return;
        }
        if self
            .worlds
            .get(&world)
            .is_some_and(WorldState::recently_skipped)
        {
            return;
        }
        self.send_sleep_info(host, player, world, Route::Gameplay);
    }

    /// Removes the player from sleepers when toggled ignored.
    fn drop_sleeper_on_ignore(&mut self, player: PlayerId) {
        let Some(p) = self.presence.get(&player).copied() else {
            return;
        };
        self.remove_sleeper(p.world, player);
        self.remove_pending_for(player);
    }

    fn complete_pending(&mut self, host: &impl Host, now: u64) {
        let mut rest = std::mem::take(&mut self.pending_rest);
        rest.clear();
        let mut pending = std::mem::take(&mut self.pending);
        for p in pending.drain(..) {
            if p.due > now {
                rest.push(p);
                continue;
            }
            let valid = self
                .presence
                .get(&p.player)
                .is_some_and(|pres| pres.world == p.world)
                && !self.ignored.contains(&p.player);
            if !valid {
                continue;
            }
            let Ok(time) = host.world_time(p.world) else {
                rest.push(p);
                continue;
            };
            if self.in_day_window(time) {
                continue;
            }
            let _ = self.count_sleeper(host, p.player, p.world, now);
        }
        self.pending = rest;
        self.pending_rest = pending;
    }

    fn count_sleeper(
        &mut self,
        host: &impl Host,
        player: PlayerId,
        world: WorldId,
        now: u64,
    ) -> bool {
        if self.ignored.contains(&player) {
            return false;
        }
        if !self.presence.get(&player).is_some_and(|p| p.world == world) {
            return false;
        }
        {
            let ws = self.world_mut(world);
            if ws.sleepers.contains(&player) {
                return false;
            }
            ws.sleepers.push(player);
            ws.latest_sleep = None;
        }
        let info = self.render_sleep_info(host, player, world);
        let (count, eligible) = self
            .worlds
            .get(&world)
            .map_or((1, 0), |ws| (ws.sleepers.len(), ws.eligible));

        if self.settings.persistent_sleep_info && self.settings.actionbar_messages {
            let expires = now.saturating_add(ticks(self.settings.persistence_time));
            let ws = self.world_mut(world);
            ws.latest_sleep = Some(Box::new(LatestSleep {
                player,
                expires,
                next_resend: now.saturating_add(TICKS_PER_SECOND),
            }));
        }

        if self.settings.broadcast_sleep_info {
            self.broadcast_world(host, world, &info, Route::Gameplay);
        } else {
            self.send_rendered(host, player, &info, Route::Gameplay);
        }
        self.send_debug(host, player, "Checking if should skip....");
        let eff = eligible.max(1);
        let ratio = format!("{} / {}", u32::try_from(count).unwrap_or(u32::MAX), eff);
        self.send_debug(host, player, &format!("sleeping/onlineplayers : {ratio}"));

        if self.settings.vote_skip
            && self.is_eligible(player)
            && !self
                .worlds
                .get(&world)
                .is_some_and(|ws| ws.skipping() || ws.recently_skipped())
        {
            self.start_vote_for_player(host, player, now);
            self.vote_yes(host, player, now, Route::Gameplay);
        }

        if self.should_skip(count, eligible)
            && !self
                .worlds
                .get(&world)
                .is_some_and(|ws| ws.skipping() || ws.recently_skipped())
        {
            self.broadcast_debug(host, "Skipping...");
            self.announce_night_skip(host, player, world);
            self.initiate_skip(host, world, now);
        }
        true
    }

    fn should_skip(&self, sleepers: usize, eligible: u32) -> bool {
        let eff = i128::from(eligible.max(1));
        let s = i128::try_from(sleepers).unwrap_or(i128::MAX);
        s * 100 >= i128::from(self.settings.skip_percentage) * eff
    }

    fn render_sleep_info(&mut self, host: &impl Host, player: PlayerId, world: WorldId) -> String {
        let (sleepers, eligible) = self
            .worlds
            .get(&world)
            .map_or((0usize, 0u32), |ws| (ws.sleepers.len(), ws.eligible));
        let count = u32::try_from(sleepers).unwrap_or(u32::MAX);
        let pct = format!("{}%", render::format_percent(count, eligible));
        let cnt = sleepers.to_string();
        let pct_needed = format!("{}%", self.settings.skip_percentage);
        let needed = render::count_needed(eligible, self.settings.skip_percentage).to_string();
        let name = host.online_name(player).unwrap_or_default();
        let template = self.settings.messages.sleep_info.clone();
        render::render(
            &template,
            &[
                ("percent", &pct),
                ("count", &cnt),
                ("percent_needed", &pct_needed),
                ("count_needed", &needed),
                ("player", &name),
            ],
            &mut self.scratch,
        );
        self.scratch.clone()
    }

    fn send_sleep_info(
        &mut self,
        host: &impl Host,
        player: PlayerId,
        world: WorldId,
        route: Route,
    ) {
        let info = self.render_sleep_info(host, player, world);
        self.send_rendered(host, player, &info, route);
    }

    fn announce_night_skip(&mut self, host: &impl Host, player: PlayerId, world: WorldId) {
        if self.settings.messages.night_skip.is_empty() {
            return;
        }
        let (sleepers, eligible) = self
            .worlds
            .get(&world)
            .map_or((0usize, 0u32), |ws| (ws.sleepers.len(), ws.eligible));
        let count = u32::try_from(sleepers).unwrap_or(u32::MAX);
        let pct = format!("{}%", render::format_percent(count, eligible));
        let cnt = sleepers.to_string();
        let pct_needed = format!("{}%", self.settings.skip_percentage);
        let needed = render::count_needed(eligible, self.settings.skip_percentage).to_string();
        let name = host.online_name(player).unwrap_or_default();
        let len = self.settings.messages.night_skip.len();
        let idx = usize::try_from(self.now % u64::try_from(len).unwrap_or(1)).unwrap_or(0) % len;
        let template = self.settings.messages.night_skip[idx].clone();
        render::render(
            &template,
            &[
                ("percent", &pct),
                ("count", &cnt),
                ("percent_needed", &pct_needed),
                ("count_needed", &needed),
                ("player", &name),
            ],
            &mut self.scratch,
        );
        let rendered = self.scratch.clone();
        self.broadcast_world(host, world, &rendered, Route::Gameplay);
    }

    fn initiate_skip(&mut self, host: &impl Host, world: WorldId, now: u64) {
        if self
            .worlds
            .get(&world)
            .is_some_and(|ws| ws.skipping() || ws.recently_skipped())
        {
            return;
        }
        let animated = self.settings.use_animation;
        self.end_vote(host, world);
        let ws = self.world_mut(world);
        ws.sleepers.clear();
        ws.latest_sleep = None;
        ws.skip = Some(SkipRun {
            animated,
            due_tick: if animated {
                None
            } else {
                Some(now.saturating_add(NON_ANIMATED_DELAY))
            },
        });
    }

    // ---- voting ----------------------------------------------------------

    fn list_votes_rendered(&mut self, world: WorldId) -> String {
        let (yes, no) = self
            .worlds
            .get(&world)
            .and_then(|ws| ws.vote.as_ref())
            .map_or((0, 0), |v| (v.yes.len(), v.no.len()));
        let yes_s = yes.to_string();
        let no_s = no.to_string();
        let template = self.settings.messages.list_votes.clone();
        render::render(
            &template,
            &[("yes", &yes_s), ("no", &no_s)],
            &mut self.scratch,
        );
        self.scratch.clone()
    }

    fn send_vote_menu(&mut self, host: &impl Host, player: PlayerId) {
        let title = self.settings.messages.vote_title.clone();
        if let Some(text) = to_text(&title, self.settings.format) {
            let _ = host.send(player, text, Delivery::Chat);
        }
        let yes = render::click_button(
            &self.settings.messages.vote_yes,
            self.settings.format,
            "/sleep yes",
        );
        let _ = host.send(player, yes, Delivery::Chat);
        let no = render::click_button(
            &self.settings.messages.vote_no,
            self.settings.format,
            "/sleep no",
        );
        let _ = host.send(player, no, Delivery::Chat);
    }

    fn start_vote_for_player(&mut self, host: &impl Host, player: PlayerId, now: u64) {
        let Some(world) = self.presence.get(&player).map(|p| p.world) else {
            return;
        };
        if !self.is_eligible(player)
            || self
                .worlds
                .get(&world)
                .is_some_and(|ws| ws.skipping() || ws.recently_skipped())
        {
            return;
        }
        let Ok(time) = host.world_time(world) else {
            return;
        };
        if !self.is_night(time) {
            return;
        }
        let voting = self.worlds.get(&world).is_some_and(|ws| ws.vote.is_some());
        if voting {
            self.send_vote_menu(host, player);
        } else {
            self.start_vote(host, world, now, false);
            if self.settings.send_votes_on_start
                && self.worlds.get(&world).is_some_and(|ws| ws.vote.is_some())
            {
                for p in self.world_players(world) {
                    self.send_vote_menu(host, p);
                }
            }
        }
    }

    fn start_vote(&mut self, host: &impl Host, world: WorldId, now: u64, automatic: bool) {
        if self
            .worlds
            .get(&world)
            .is_some_and(|ws| ws.vote.is_some() || ws.skipping() || ws.recently_skipped())
        {
            return;
        }
        let remaining = if self.settings.limited_vote_time {
            Some(u32::try_from(ticks(self.settings.max_vote_time)).unwrap_or(u32::MAX))
        } else {
            None
        };
        let next_actionbar = if self.settings.actionbar_vote_count {
            Some(now.saturating_add(TICKS_PER_SECOND))
        } else {
            None
        };
        let ws = self.world_mut(world);
        ws.vote = Some(Vote {
            yes: HashSet::new(),
            no: HashSet::new(),
            remaining_ticks: remaining,
            next_actionbar_tick: next_actionbar,
            bar_key: None,
            bar_yes: 0,
            bar_no: 0,
        });
        if automatic {
            ws.auto_voted_night = true;
        }
        self.sync_vote_bar(host, world);
        if automatic && self.settings.send_votes_on_start {
            for p in self.world_players(world) {
                self.send_vote_menu(host, p);
            }
        }
    }

    fn end_vote(&mut self, host: &impl Host, world: WorldId) {
        let Some(ws) = self.worlds.get_mut(&world) else {
            return;
        };
        let Some(vote) = ws.vote.take() else {
            return;
        };
        if let Some(key) = vote.bar_key {
            let _ = host.bar(BarOp::Remove { key });
        }
        self.cleanup_world(world);
    }

    fn ensure_vote_bar(&mut self, host: &impl Host, world: WorldId) {
        let enabled = self.settings.bossbar_vote_count;
        let Some(vote) = self.worlds.get_mut(&world).and_then(|ws| ws.vote.as_mut()) else {
            return;
        };
        if !enabled {
            if let Some(key) = vote.bar_key.take() {
                let _ = host.bar(BarOp::Remove { key });
            }
            return;
        }
        let (yes, no) = (
            u32::try_from(vote.yes.len()).unwrap_or(u32::MAX),
            u32::try_from(vote.no.len()).unwrap_or(u32::MAX),
        );
        let needs_title = vote.bar_yes != yes || vote.bar_no != no;
        if vote.bar_key.is_none() {
            let key = format!("vote_{}", self.next_bar_id);
            self.next_bar_id = self.next_bar_id.wrapping_add(1);
            let title = self.list_votes_rendered(world);
            let name = to_text(&title, self.settings.format).unwrap_or_else(|| Text::plain(""));
            let _ = host.bar(BarOp::Create {
                key: key.clone(),
                name,
            });
            if let Some(vote) = self.worlds.get_mut(&world).and_then(|ws| ws.vote.as_mut()) {
                vote.bar_key = Some(key.clone());
                vote.bar_yes = yes;
                vote.bar_no = no;
            }
            for player in self.world_players(world) {
                let _ = host.bar(BarOp::Show {
                    key: key.clone(),
                    player,
                    shown: true,
                });
            }
            return;
        }
        if needs_title {
            let title = self.list_votes_rendered(world);
            let key = self
                .worlds
                .get(&world)
                .and_then(|ws| ws.vote.as_ref())
                .and_then(|v| v.bar_key.clone());
            if let Some(key) = key {
                let name = to_text(&title, self.settings.format).unwrap_or_else(|| Text::plain(""));
                let _ = host.bar(BarOp::Rename {
                    key: key.clone(),
                    name,
                });
                if let Some(vote) = self.worlds.get_mut(&world).and_then(|ws| ws.vote.as_mut()) {
                    vote.bar_yes = yes;
                    vote.bar_no = no;
                }
            }
        }
    }

    fn sync_vote_bar(&mut self, host: &impl Host, world: WorldId) {
        self.ensure_vote_bar(host, world);
    }

    pub fn vote_yes(&mut self, host: &impl Host, player: PlayerId, now: u64, route: Route) {
        if !host.has_permission(player, "sleeper.vote") {
            let m = self.settings.messages.no_permission.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        if !self.settings.vote_skip {
            let m = self.settings.messages.vote_not_enabled.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        let Some(world) = self.presence.get(&player).map(|p| p.world) else {
            return;
        };
        if !self.is_eligible(player) {
            let m = self.settings.messages.no_vote.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        if self.settings.start_without_sleep
            && !self.worlds.get(&world).is_some_and(|ws| ws.vote.is_some())
        {
            self.start_vote_for_player(host, player, now);
        }
        let voting = self.worlds.get(&world).and_then(|ws| ws.vote.as_ref());
        let Some(vote) = voting else {
            let m = self.settings.messages.no_vote.clone();
            self.send_rendered(host, player, &m, route);
            return;
        };
        if vote.yes.contains(&player) {
            let m = self.settings.messages.already_yes.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        {
            let ws = self.world_mut(world);
            if let Some(vote) = ws.vote.as_mut() {
                vote.no.remove(&player);
                vote.yes.insert(player);
            }
        }
        let m = self.settings.messages.voted_yes.clone();
        self.send_rendered(host, player, &m, route);
        self.show_votes(host, player, route);
        self.sync_vote_bar(host, world);
    }

    pub fn vote_no(&mut self, host: &impl Host, player: PlayerId, now: u64, route: Route) {
        if !host.has_permission(player, "sleeper.vote") {
            let m = self.settings.messages.no_permission.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        if !self.settings.vote_skip {
            let m = self.settings.messages.vote_not_enabled.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        let Some(world) = self.presence.get(&player).map(|p| p.world) else {
            return;
        };
        if !self.is_eligible(player) {
            let m = self.settings.messages.no_vote.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        if self.settings.start_without_sleep
            && !self.worlds.get(&world).is_some_and(|ws| ws.vote.is_some())
        {
            self.start_vote_for_player(host, player, now);
        }
        let voting = self.worlds.get(&world).and_then(|ws| ws.vote.as_ref());
        let Some(vote) = voting else {
            let m = self.settings.messages.no_vote.clone();
            self.send_rendered(host, player, &m, route);
            return;
        };
        if vote.no.contains(&player) {
            let m = self.settings.messages.already_no.clone();
            self.send_rendered(host, player, &m, route);
            return;
        }
        {
            let ws = self.world_mut(world);
            if let Some(vote) = ws.vote.as_mut() {
                vote.yes.remove(&player);
                vote.no.insert(player);
            }
        }
        let m = self.settings.messages.voted_no.clone();
        self.send_rendered(host, player, &m, route);
        self.show_votes(host, player, route);
        self.sync_vote_bar(host, world);
    }

    pub fn show_votes(&mut self, host: &impl Host, player: PlayerId, route: Route) {
        let Some(world) = self.presence.get(&player).map(|p| p.world) else {
            return;
        };
        let rendered = self.list_votes_rendered(world);
        self.send_rendered(host, player, &rendered, route);
    }

    fn end_vote_notify(&mut self, host: &impl Host, world: WorldId, message: &str) {
        self.broadcast_world(host, world, message, Route::Gameplay);
        self.end_vote(host, world);
    }

    // ---- tick ------------------------------------------------------------

    #[allow(
        clippy::too_many_lines,
        reason = "one ordered tick pipeline mirrors plan section 5.1 for auditability"
    )]
    pub fn tick(&mut self, host: &impl Host, now: u64) {
        self.now = now;
        let periodic = self.has_periodic_state();
        let auto_due = self.settings.automatic_start
            && self.settings.vote_skip
            && now.is_multiple_of(TICKS_PER_SECOND);
        if !periodic && !auto_due {
            return;
        }

        // 2. Expire cleanup deadlines.
        let mut worlds = std::mem::take(&mut self.tick_worlds);
        worlds.clear();
        worlds.extend(self.worlds.keys().copied());
        for world in &worlds {
            let expired = self
                .worlds
                .get(world)
                .and_then(|ws| ws.recently_skipped_until)
                .is_some_and(|until| until <= now);
            if expired {
                if let Some(ws) = self.worlds.get_mut(world) {
                    ws.recently_skipped_until = None;
                    ws.sleepers.clear();
                    ws.latest_sleep = None;
                }
                self.cleanup_world(*world);
            }
        }

        // 3. Non-animated skip deadlines.
        for world in &worlds {
            let due = self
                .worlds
                .get(world)
                .and_then(|ws| ws.skip.as_ref())
                .and_then(|s| s.due_tick)
                .is_some_and(|due| due <= now);
            if due {
                let _ = host.set_world_time(*world, self.settings.day_time);
                let _ = host.clear_weather(*world);
                if let Some(ws) = self.worlds.get_mut(world) {
                    ws.skip = None;
                    ws.sleepers.clear();
                    ws.latest_sleep = None;
                    ws.recently_skipped_until = Some(now.saturating_add(CLEANUP_DELAY));
                }
                self.broadcast_debug(host, "Did delayed time set.");
            }
        }

        // 4. Animated skips.
        for world in &worlds {
            let animated = self
                .worlds
                .get(world)
                .and_then(|ws| ws.skip.as_ref())
                .is_some_and(|s| s.animated);
            if !animated {
                continue;
            }
            let Ok(current) = host.world_time(*world) else {
                continue;
            };
            let target = self.settings.day_time.rem_euclid(24_000);
            let current_mod = current.rem_euclid(24_000);
            let distance = (target - current_mod).rem_euclid(24_000);
            let _ = host.clear_weather(*world);
            if distance == 0 || self.settings.skip_speed >= distance {
                let _ = host.set_world_time(*world, self.settings.day_time);
                if let Some(ws) = self.worlds.get_mut(world) {
                    ws.skip = None;
                    ws.sleepers.clear();
                    ws.latest_sleep = None;
                    ws.recently_skipped_until = Some(now.saturating_add(CLEANUP_DELAY));
                }
                self.broadcast_debug(
                    host,
                    "Looks like it's time < dayTime+2000, stop the animation.",
                );
            } else {
                let step = self.settings.skip_speed.max(1);
                let _ = host.set_world_time(*world, current.saturating_add(step));
            }
        }

        // 5. Day-window cleanup of sleepers/latest/auto marker.
        for world in &worlds {
            let needs = self.worlds.get(world).is_some_and(|ws| {
                !ws.sleepers.is_empty() || ws.latest_sleep.is_some() || ws.auto_voted_night
            });
            if !needs {
                continue;
            }
            let Ok(time) = host.world_time(*world) else {
                continue;
            };
            if self.in_day_window(time) {
                if let Some(ws) = self.worlds.get_mut(world) {
                    ws.sleepers.clear();
                    ws.latest_sleep = None;
                    ws.auto_voted_night = false;
                }
                self.cleanup_world(*world);
            }
        }

        // 6. Pending sleeps.
        self.complete_pending(host, now);

        // 7. Votes.
        let mut voting_worlds = std::mem::take(&mut self.tick_votes);
        voting_worlds.clear();
        voting_worlds.extend(
            self.worlds
                .iter()
                .filter(|(_, ws)| ws.vote.is_some())
                .map(|(w, _)| *w),
        );
        for world in voting_worlds.drain(..) {
            if !self.settings.vote_skip {
                self.end_vote(host, world);
                continue;
            }
            if self
                .worlds
                .get(&world)
                .is_some_and(|ws| ws.skipping() || ws.recently_skipped())
            {
                self.end_vote(host, world);
                continue;
            }
            let Ok(time) = host.world_time(world) else {
                continue;
            };
            // timeout
            let mut timed_out = false;
            if let Some(ws) = self.worlds.get_mut(&world)
                && let Some(vote) = ws.vote.as_mut()
                && let Some(remaining) = vote.remaining_ticks.as_mut()
            {
                *remaining = remaining.saturating_sub(1);
                if *remaining == 0 {
                    timed_out = true;
                }
            }
            if timed_out {
                let m = self.settings.messages.vote_timed_out.clone();
                self.end_vote_notify(host, world, &m);
                continue;
            }
            // day end
            if self.in_day_window(time) {
                self.end_vote(host, world);
                continue;
            }
            // threshold
            if self.vote_passes(world) {
                self.initiate_skip(host, world, now);
                let m = self.settings.messages.skip_by_vote.clone();
                self.broadcast_world(host, world, &m, Route::Gameplay);
                continue;
            }
            // bar + actionbar
            self.sync_vote_bar(host, world);
            let actionbar_due = self
                .worlds
                .get(&world)
                .and_then(|ws| ws.vote.as_ref())
                .and_then(|v| v.next_actionbar_tick)
                .is_some_and(|next| now >= next);
            if actionbar_due && self.settings.actionbar_vote_count {
                let rendered = self.list_votes_rendered(world);
                for player in self.world_players(world) {
                    if let Some(text) = to_text(&rendered, self.settings.format) {
                        let _ = host.send(player, text, Delivery::ActionBar);
                    }
                }
                if let Some(ws) = self.worlds.get_mut(&world)
                    && let Some(vote) = ws.vote.as_mut()
                {
                    vote.next_actionbar_tick = Some(now.saturating_add(TICKS_PER_SECOND));
                }
            } else if let Some(ws) = self.worlds.get_mut(&world)
                && let Some(vote) = ws.vote.as_mut()
                && self.settings.actionbar_vote_count
                && vote.next_actionbar_tick.is_none()
            {
                vote.next_actionbar_tick = Some(now.saturating_add(TICKS_PER_SECOND));
            }
        }

        // 8. Automatic voting every 20 ticks.
        if auto_due && let Ok(loaded) = host.worlds() {
            for world in loaded {
                let Ok(time) = host.world_time(world) else {
                    continue;
                };
                if !self.is_night(time) {
                    continue;
                }
                let eligible_to_start = self.worlds.get(&world).is_none_or(|ws| {
                    ws.vote.is_none()
                        && !ws.auto_voted_night
                        && !ws.skipping()
                        && !ws.recently_skipped()
                });
                if eligible_to_start {
                    self.start_vote(host, world, now, true);
                }
            }
        }

        // 9. Persistent sleep messages.
        for &world in &worlds {
            let keep = self.settings.persistent_sleep_info && self.settings.actionbar_messages;
            if !keep {
                if let Some(ws) = self.worlds.get_mut(&world) {
                    ws.latest_sleep = None;
                }
                self.cleanup_world(world);
                continue;
            }
            let (expired, due) = match self
                .worlds
                .get(&world)
                .and_then(|ws| ws.latest_sleep.as_ref())
            {
                None => continue,
                Some(latest) => (now >= latest.expires, now >= latest.next_resend),
            };
            if expired {
                if let Some(ws) = self.worlds.get_mut(&world) {
                    ws.latest_sleep = None;
                }
                self.cleanup_world(world);
                continue;
            }
            if !due {
                continue;
            }
            let Some(latest_player) = self
                .worlds
                .get(&world)
                .and_then(|ws| ws.latest_sleep.as_ref())
                .map(|l| l.player)
            else {
                continue;
            };
            let (empty, render_player) =
                self.worlds.get(&world).map_or((true, latest_player), |ws| {
                    let render_player = if ws.sleepers.contains(&latest_player) {
                        latest_player
                    } else {
                        ws.sleepers.first().copied().unwrap_or(latest_player)
                    };
                    (ws.sleepers.is_empty(), render_player)
                });
            if empty {
                if let Some(ws) = self.worlds.get_mut(&world) {
                    ws.latest_sleep = None;
                }
                self.cleanup_world(world);
                continue;
            }
            let rendered = self.render_sleep_info(host, render_player, world);
            if self.settings.broadcast_sleep_info {
                self.broadcast_world(host, world, &rendered, Route::Gameplay);
            } else {
                let sleepers: Vec<PlayerId> = self
                    .worlds
                    .get(&world)
                    .map(|ws| ws.sleepers.clone())
                    .unwrap_or_default();
                for player in sleepers {
                    self.send_rendered(host, player, &rendered, Route::Gameplay);
                }
            }
            if let Some(ws) = self.worlds.get_mut(&world)
                && let Some(latest) = ws.latest_sleep.as_mut()
            {
                latest.next_resend = now.saturating_add(TICKS_PER_SECOND);
            }
        }
        self.tick_worlds = worlds;
        self.tick_votes = voting_worlds;
    }

    fn has_periodic_state(&self) -> bool {
        !self.pending.is_empty()
            || self.worlds.values().any(|ws| {
                ws.skip.is_some()
                    || ws.recently_skipped_until.is_some()
                    || ws.latest_sleep.is_some()
                    || ws.vote.is_some()
                    || !ws.sleepers.is_empty()
            })
    }

    fn vote_passes(&self, world: WorldId) -> bool {
        let Some(ws) = self.worlds.get(&world) else {
            return false;
        };
        let Some(vote) = ws.vote.as_ref() else {
            return false;
        };
        let eligible = i128::from(ws.eligible.max(1));
        let yes = i128::try_from(vote.yes.len()).unwrap_or(i128::MAX);
        let no = i128::try_from(vote.no.len()).unwrap_or(i128::MAX);
        let score = yes * i128::from(self.settings.yes_multiplier)
            - no * i128::from(self.settings.no_multiplier);
        score * 100 >= i128::from(self.settings.skip_vote_percent) * eligible
    }

    // ---- ignored ---------------------------------------------------------

    pub fn set_ignored(
        &mut self,
        host: &impl Host,
        player: PlayerId,
        value: bool,
    ) -> std::result::Result<(), String> {
        let was = self.ignored.contains(&player);
        if was == value {
            return Ok(());
        }
        let mut next = self.ignored.clone();
        if value {
            next.insert(player);
        } else {
            next.remove(&player);
        }
        host.save_ignored(&next)?;
        self.ignored = next;
        if value {
            if let Some(p) = self.presence.get(&player).copied()
                && Self::eligible_mode(p.game_mode)
                && let Some(ws) = self.worlds.get_mut(&p.world)
            {
                ws.eligible = ws.eligible.saturating_sub(1);
            }
            self.drop_sleeper_on_ignore(player);
            if let Some(p) = self.presence.get(&player).copied() {
                self.remove_vote(p.world, player);
                self.cleanup_world(p.world);
            }
        } else if let Some(p) = self.presence.get(&player).copied()
            && Self::eligible_mode(p.game_mode)
        {
            self.world_mut(p.world).eligible += 1;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Gameplay,
    Chat,
    ActionBar,
}

fn ticks(seconds: i64) -> u64 {
    u64::try_from(seconds.max(0))
        .unwrap_or(0)
        .saturating_mul(TICKS_PER_SECOND)
}

pub fn in_day_window(time: i64, day_time: i64) -> bool {
    let t = time.rem_euclid(24_000);
    let d = day_time.rem_euclid(24_000);
    (t - d).rem_euclid(24_000) < 2000
}

fn debug_text(message: &str) -> Text {
    Text::mini(&format!("<yellow>DEBUG: <gray>{message}"))
}

#[cfg(test)]
mod tests;

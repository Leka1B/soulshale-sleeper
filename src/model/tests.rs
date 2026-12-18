use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use soulshale_plugin::{Sender, Text, abi};

use super::*;
use crate::commands;
use crate::config::{Format, Settings};

type RawWorld = soulshale_plugin::WorldHandle;
type RawUuid = soulshale_plugin::Uuid;

struct FakeHost {
    times: RefCell<HashMap<WorldId, i64>>,
    weather_cleared: RefCell<Vec<WorldId>>,
    time_sets: RefCell<Vec<(WorldId, i64)>>,
    loaded_worlds: RefCell<Vec<WorldId>>,
    world_names: RefCell<HashMap<WorldId, String>>,
    players: RefCell<HashMap<PlayerId, (WorldId, u32, String)>>,
    perms: RefCell<HashMap<PlayerId, HashSet<String>>>,
    sent: RefCell<Vec<(PlayerId, String, Delivery)>>,
    bars: RefCell<Vec<BarOp>>,
    settings: RefCell<Result<Settings, String>>,
    ignored_load: RefCell<HashSet<PlayerId>>,
    saved_ignored: RefCell<Option<HashSet<PlayerId>>>,
    save_error: RefCell<Option<String>>,
    warnings: RefCell<Vec<String>>,
    quiet: std::cell::Cell<bool>,
}

impl Default for FakeHost {
    fn default() -> Self {
        Self {
            times: RefCell::new(HashMap::new()),
            weather_cleared: RefCell::new(Vec::new()),
            time_sets: RefCell::new(Vec::new()),
            loaded_worlds: RefCell::new(Vec::new()),
            world_names: RefCell::new(HashMap::new()),
            players: RefCell::new(HashMap::new()),
            perms: RefCell::new(HashMap::new()),
            sent: RefCell::new(Vec::new()),
            bars: RefCell::new(Vec::new()),
            settings: RefCell::new(Ok(Settings::default())),
            ignored_load: RefCell::new(HashSet::new()),
            saved_ignored: RefCell::new(None),
            save_error: RefCell::new(None),
            warnings: RefCell::new(Vec::new()),
            quiet: std::cell::Cell::new(false),
        }
    }
}

impl FakeHost {
    fn new() -> Self {
        Self::default()
    }

    fn set_time(&self, world: WorldId, time: i64) {
        self.times.borrow_mut().insert(world, time);
    }

    fn time(&self, world: WorldId) -> i64 {
        *self.times.borrow().get(&world).unwrap_or(&0)
    }

    fn add_player(&self, player: PlayerId, world: WorldId, mode: u32, name: &str) {
        self.players
            .borrow_mut()
            .insert(player, (world, mode, name.to_owned()));
    }

    fn grant(&self, player: PlayerId, node: &str) {
        self.perms
            .borrow_mut()
            .entry(player)
            .or_default()
            .insert(node.to_owned());
    }

    fn sent(&self) -> Vec<(PlayerId, String, Delivery)> {
        self.sent.borrow().clone()
    }

    fn bars(&self) -> Vec<BarOp> {
        self.bars.borrow().clone()
    }

    fn warnings(&self) -> Vec<String> {
        self.warnings.borrow().clone()
    }

    fn set_loaded_worlds(&self, worlds: &[WorldId]) {
        *self.loaded_worlds.borrow_mut() = worlds.to_vec();
    }
}

impl Host for FakeHost {
    fn world_time(&self, world: WorldId) -> Result<i64> {
        Ok(self.time(world))
    }

    fn set_world_time(&self, world: WorldId, time: i64) -> Result<()> {
        self.times.borrow_mut().insert(world, time);
        if !self.quiet.get() {
            self.time_sets.borrow_mut().push((world, time));
        }
        Ok(())
    }

    fn clear_weather(&self, world: WorldId) -> Result<()> {
        if !self.quiet.get() {
            self.weather_cleared.borrow_mut().push(world);
        }
        Ok(())
    }

    fn worlds(&self) -> Result<Vec<WorldId>> {
        Ok(self.loaded_worlds.borrow().clone())
    }

    fn world_name(&self, world: WorldId) -> Option<String> {
        self.world_names.borrow().get(&world).cloned()
    }

    fn online_players(&self) -> Result<Vec<OnlinePlayer>> {
        Ok(self
            .players
            .borrow()
            .iter()
            .map(|(id, (world, mode, _))| OnlinePlayer {
                uuid: *id,
                world: *world,
                game_mode: *mode,
            })
            .collect())
    }

    fn online_name(&self, player: PlayerId) -> Option<String> {
        self.players
            .borrow()
            .get(&player)
            .map(|(_, _, name)| name.clone())
    }

    fn online_uuid_by_name(&self, name: &str) -> Option<PlayerId> {
        self.players
            .borrow()
            .iter()
            .find(|(_, (_, _, n))| n.eq_ignore_ascii_case(name))
            .map(|(id, _)| *id)
    }

    fn online_names(&self) -> Vec<String> {
        self.players
            .borrow()
            .values()
            .map(|(_, _, name)| name.clone())
            .collect()
    }

    fn has_permission(&self, player: PlayerId, node: &str) -> bool {
        self.perms
            .borrow()
            .get(&player)
            .is_some_and(|set| set.contains(node))
    }

    fn send(&self, player: PlayerId, text: Text, delivery: Delivery) -> Result<()> {
        self.sent
            .borrow_mut()
            .push((player, text.as_str().to_owned(), delivery));
        Ok(())
    }

    fn bar(&self, op: BarOp) -> Result<()> {
        self.bars.borrow_mut().push(op);
        Ok(())
    }

    fn load_settings(&self, _strict: bool) -> std::result::Result<Settings, String> {
        self.settings.borrow().clone()
    }

    fn load_ignored(&self) -> HashSet<PlayerId> {
        self.ignored_load.borrow().clone()
    }

    fn save_ignored(&self, ignored: &HashSet<PlayerId>) -> std::result::Result<(), String> {
        if let Some(error) = self.save_error.borrow().as_ref() {
            return Err(error.clone());
        }
        *self.saved_ignored.borrow_mut() = Some(ignored.clone());
        Ok(())
    }

    fn log_warn(&self, message: &str) {
        self.warnings.borrow_mut().push(message.to_owned());
    }
}

fn pid(n: u128) -> PlayerId {
    PlayerId(RawUuid::from_u128(n))
}

fn wid(index: u32) -> WorldId {
    WorldId(RawWorld {
        index,
        generation: 1,
    })
}

fn world_host() -> (FakeHost, WorldId) {
    let host = FakeHost::new();
    let w = wid(1);
    host.set_time(w, 13_000);
    host.world_names.borrow_mut().insert(w, "world".to_owned());
    host.set_loaded_worlds(&[w]);
    (host, w)
}

fn model_with(tweak: impl FnOnce(&mut Settings)) -> Model {
    let mut settings = Settings::default();
    tweak(&mut settings);
    let mut model = Model::new(settings, HashSet::new());
    model.now = 100;
    model
}

fn join(
    host: &FakeHost,
    model: &mut Model,
    id: u128,
    world: WorldId,
    mode: u32,
    name: &str,
) -> PlayerId {
    let p = pid(id);
    host.add_player(p, world, mode, name);
    model.on_join(host, p, world, mode);
    p
}

fn survival() -> u32 {
    abi::game_mode::SURVIVAL
}

fn creative() -> u32 {
    abi::game_mode::CREATIVE
}

fn spectator() -> u32 {
    abi::game_mode::SPECTATOR
}

#[test]
fn init_loads_settings_ignored_and_presence() {
    let host = FakeHost::new();
    let w = wid(1);
    host.set_time(w, 13_000);
    let ignored = pid(9);
    host.ignored_load.borrow_mut().insert(ignored);
    host.add_player(pid(1), w, survival(), "A");
    host.add_player(pid(2), w, creative(), "B");
    host.add_player(ignored, w, survival(), "I");
    let settings = Settings {
        skip_percentage: 40,
        ..Settings::default()
    };
    *host.settings.borrow_mut() = Ok(settings);
    let mut model = Model::new(Settings::default(), HashSet::new());
    model.init(&host).expect("init");
    assert_eq!(model.settings.skip_percentage, 40);
    assert!(model.ignored.contains(&ignored));
    assert_eq!(model.presence.len(), 3);
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 1);
}

#[test]
fn init_rejects_malformed_settings() {
    let host = FakeHost::new();
    *host.settings.borrow_mut() = Err("invalid TOML".to_owned());
    let mut model = Model::new(Settings::default(), HashSet::new());
    assert!(model.init(&host).is_err());
}

#[test]
fn sleep_threshold_equality_and_one_below() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 25);
    // Equality: 1 of 4 is exactly 25%.
    let p1 = join(&host, &mut model, 1, w, survival(), "A");
    let _p2 = join(&host, &mut model, 2, w, survival(), "B");
    let _p3 = join(&host, &mut model, 3, w, survival(), "C");
    let _p4 = join(&host, &mut model, 4, w, survival(), "D");
    assert!(!model.on_bed_enter(&host, p1, w));
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());
    assert_eq!(model.now, 100);

    // One below: 1 of 5 is 20%, 2 of 5 is 40%.
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 25;
        s.use_animation = false;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    let _c = join(&host, &mut model, 3, w, survival(), "C");
    let _d = join(&host, &mut model, 4, w, survival(), "D");
    let _e = join(&host, &mut model, 5, w, survival(), "E");
    model.on_bed_enter(&host, a, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_none());
    model.on_bed_enter(&host, b, w);
    let ws = model.world(w).expect("state");
    let skip = ws.skip.as_ref().expect("skip");
    assert!(!skip.animated);
    assert_eq!(skip.due_tick, Some(220));
    assert!(ws.sleepers.is_empty(), "skip initiation clears sleepers");
}

#[test]
fn zero_eligible_counts_as_one_for_skip() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 100);
    // Only a creative player online: denominator is 0, treated as 1.
    let p = join(&host, &mut model, 1, w, creative(), "A");
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 0);
    model.on_bed_enter(&host, p, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());
    assert!(host.sent().iter().any(|(_, t, _)| t.contains("100%")));
}

#[test]
fn creative_and_spectator_excluded_from_eligible() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 100);
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, creative(), "B");
    let _c = join(&host, &mut model, 3, w, spectator(), "C");
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 1);
    model.on_bed_enter(&host, a, w);
    // Only A's bed entry counts; 1 of 1 eligible is 100%, so a skip starts.
    let sent = host.sent();
    let text = sent.last().expect("message").1.clone();
    assert!(text.contains("100%"), "{text}");
    assert!(text.contains("(1)"), "{text}");
    let ws = model.world(w).expect("state");
    assert!(ws.skip.is_some());
}

#[test]
fn ignored_bed_enter_is_silent() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 100);
    let a = join(&host, &mut model, 1, w, survival(), "A");
    model.set_ignored(&host, a, true).expect("save ignored");
    let before = host.sent().len();
    assert!(!model.on_bed_enter(&host, a, w));
    assert_eq!(host.sent().len(), before);
    assert!(model.world(w).is_none_or(|ws| ws.sleepers.is_empty()));
}

#[test]
fn duplicate_bed_enter_counts_once() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 100);
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    model.on_bed_enter(&host, a, w);
    let after_first = host.sent().len();
    model.on_bed_enter(&host, a, w);
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 1);
    assert_eq!(host.sent().len(), after_first);
}

#[test]
fn delayed_sleep_leave_before_and_after_delay() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.delay_sleep = true;
        s.delay_seconds = 2;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");

    // Leave before the deadline cancels the pending sleep.
    model.now = 100;
    model.on_bed_enter(&host, a, w);
    assert_eq!(model.pending.len(), 1);
    assert_eq!(model.pending[0].due, 140);
    model.tick(&host, 139);
    assert!(model.world(w).is_none_or(|ws| ws.sleepers.is_empty()));
    model.on_bed_leave(&host, a, w);
    assert_eq!(model.pending.len(), 0);
    model.tick(&host, 140);
    assert!(model.world(w).is_none_or(|ws| ws.sleepers.is_empty()));

    // Complete after the delay and report corrected count on leave.
    model.now = 200;
    model.on_bed_enter(&host, b, w);
    model.tick(&host, 240);
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 1);
    let sent_before = host.sent().len();
    model.on_bed_leave(&host, b, w);
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 0);
    let sent = host.sent();
    assert_eq!(sent.len(), sent_before + 1);
    let message = &sent.last().expect("leave message").1;
    assert!(message.contains("0%"), "{message}");
    assert!(message.contains("(0)"), "{message}");
}

#[test]
fn day_window_clears_and_rejects_pending() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.delay_sleep = true;
        s.delay_seconds = 1;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    model.on_bed_enter(&host, a, w);
    host.set_time(w, 500);
    model.tick(&host, 120);
    assert_eq!(model.pending.len(), 0);
    assert!(model.world(w).is_none_or(|ws| ws.sleepers.is_empty()));

    // Counted sleepers are cleared when the world is observed in daytime.
    model.now = 200;
    model.on_bed_enter(&host, a, w);
    host.set_time(w, 13_000);
    // Pending still exists; tick at due 220 counts at night.
    model.tick(&host, 220);
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 1);
    host.set_time(w, 100);
    model.tick(&host, 221);
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 0);
}

#[test]
fn world_change_and_quit_remove_pending_and_sleepers() {
    let (host, w) = world_host();
    let w2 = wid(2);
    host.set_time(w2, 13_000);
    host.world_names
        .borrow_mut()
        .insert(w2, "nether".to_owned());
    host.set_loaded_worlds(&[w, w2]);
    let mut model = model_with(|s| s.skip_percentage = 100);
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    let _c = join(&host, &mut model, 3, w2, survival(), "C");
    model.on_bed_enter(&host, a, w);
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 2);
    model.on_change_world(&host, a, w2);
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 1);
    assert_eq!(model.world(w2).map_or(0, |ws| ws.eligible), 2);
    assert!(model.world(w).is_none_or(|ws| ws.sleepers.is_empty()));

    model.on_bed_enter(&host, a, w2);
    assert_eq!(model.world(w2).map_or(0, |ws| ws.sleepers.len()), 1);
    model.on_leave(&host, a);
    assert_eq!(model.world(w2).map_or(0, |ws| ws.eligible), 1);
    assert!(model.world(w2).is_none_or(|ws| ws.sleepers.is_empty()));
}

#[test]
fn game_mode_change_adjusts_eligible() {
    let (host, w) = world_host();
    let mut model = model_with(|_| {});
    let a = join(&host, &mut model, 1, w, survival(), "A");
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 1);
    model.on_game_mode_change(a, creative());
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 0);
    model.on_game_mode_change(a, survival());
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 1);
    model.on_game_mode_change(a, spectator());
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 0);
}

#[test]
fn animation_reaches_exact_target_with_wrap() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.skip_speed = 100;
        s.day_time = 0;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.set_time(w, 23_000);
    model.on_bed_enter(&host, a, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());

    let mut now = model.now;
    for _ in 0..9 {
        now += 1;
        model.tick(&host, now);
        assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());
    }
    assert_eq!(host.time(w), 23_900);
    now += 1;
    model.tick(&host, now);
    assert_eq!(host.time(w), 0);
    let ws = model.world(w).expect("state");
    assert!(ws.skip.is_none());
    assert_eq!(ws.recently_skipped_until, Some(now + 20));
    assert!(!host.weather_cleared.borrow().is_empty());
}

#[test]
fn animation_speed_over_2000_does_not_overshoot() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.skip_speed = 5000;
        s.day_time = 0;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.set_time(w, 13_000);
    model.on_bed_enter(&host, a, w);
    model.tick(&host, 101);
    assert_eq!(host.time(w), 18_000);
    model.tick(&host, 102);
    assert_eq!(host.time(w), 23_000);
    model.tick(&host, 103);
    assert_eq!(host.time(w), 0);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_none());
}

#[test]
fn non_animated_delay_and_cleanup_and_recent_block() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 50;
        s.use_animation = false;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    model.now = 100;
    model.on_bed_enter(&host, a, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());
    model.tick(&host, 219);
    assert_eq!(host.time(w), 13_000);
    model.tick(&host, 220);
    assert_eq!(host.time(w), 0);
    let ws = model.world(w).expect("state");
    assert!(ws.skip.is_none());
    assert_eq!(ws.sleepers.len(), 0);
    assert_eq!(ws.recently_skipped_until, Some(240));

    // Recently skipped blocks a new skip.
    host.set_time(w, 13_000);
    model.on_bed_enter(&host, b, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_none());
    model.tick(&host, 239);
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 1);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_none());
    model.tick(&host, 240);
    let ws = model.world(w).expect("state");
    assert!(ws.recently_skipped_until.is_none());
    assert_eq!(ws.sleepers.len(), 0);
}

#[test]
fn unload_cancels_skip_and_vote_bar() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.use_animation = false;
        s.vote_skip = true;
        s.send_votes_on_start = false;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    model.on_bed_enter(&host, a, w);
    assert!(model.world(w).is_some());
    model.on_world_unload(&host, w);
    assert!(model.world(w).is_none());
    assert_eq!(model.presence.len(), 0);
    assert!(
        host.bars()
            .last()
            .is_some_and(|op| matches!(op, BarOp::Remove { key } if key == "vote_1"))
    );
    model.tick(&host, 220);
    assert_eq!(host.time_sets.borrow().len(), 0);
}

#[test]
fn reload_mid_skip_keeps_animation_mode() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.skip_speed = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.set_time(w, 23_950);
    model.on_bed_enter(&host, a, w);
    model.settings.use_animation = false;
    model.tick(&host, 101);
    // Still animated: 23_950 + 100 reaches target exactly on this tick.
    assert_eq!(host.time(w), 0);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_none());
}

#[test]
fn time_skip_routing_only_cancels_night_skip() {
    assert!(Model::cancels_time_skip(
        abi::events::time_skip_reason::NIGHT_SKIP
    ));
    assert!(!Model::cancels_time_skip(
        abi::events::time_skip_reason::COMMAND
    ));
    assert!(!Model::cancels_time_skip(
        abi::events::time_skip_reason::CUSTOM
    ));
}

#[test]
fn vote_disabled_gate() {
    let (host, w) = world_host();
    let mut model = model_with(|_| {});
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    let sent = host.sent();
    let last = sent.last().expect("message");
    assert!(last.1.contains("Voting is not enabled"), "{}", last.1);
}

#[test]
fn steady_state_ticks_allocate_nothing() {
    let (host, w) = world_host();
    let mut model = model_with(|_| {});
    let _a = join(&host, &mut model, 1, w, survival(), "A");
    crate::alloc_probe::reset();
    model.tick(&host, 20);
    assert_eq!(crate::alloc_probe::count(), 0, "idle tick");

    let (host, w) = world_host();
    host.set_time(w, 13_000);
    let mut model = model_with(|s| s.skip_percentage = 100);
    let a = join(&host, &mut model, 1, w, survival(), "A");
    model.on_bed_enter(&host, a, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());
    host.quiet.set(true);
    crate::alloc_probe::reset();
    model.tick(&host, 20);
    assert_eq!(crate::alloc_probe::count(), 0, "animated skip tick");

    let (host, w) = world_host();
    host.set_time(w, 13_000);
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    model.start_vote(&host, w, 100, false);
    model.vote_yes(&host, a, 100, Route::Gameplay);
    host.quiet.set(true);
    model.tick(&host, 120);
    crate::alloc_probe::reset();
    model.tick(&host, 121);
    assert_eq!(crate::alloc_probe::count(), 0, "active vote tick");
}

#[test]
fn reload_disabling_vote_skip_clears_auto_vote_marker() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.automatic_start = true;
        s.vote_skip = true;
        s.limited_vote_time = true;
        s.max_vote_time = 1;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
    });
    let _a = join(&host, &mut model, 1, w, survival(), "A");
    host.set_time(w, 13_000);
    model.tick(&host, 0);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
    assert!(model.world(w).is_some_and(|ws| ws.auto_voted_night));

    *host.settings.borrow_mut() = Ok(Settings {
        automatic_start: true,
        vote_skip: false,
        ..Settings::default()
    });
    assert!(
        model
            .command_reload(&host, Actor::Console)
            .contains("reloaded")
    );
    model.tick(&host, 1);
    assert!(!model.world(w).is_some_and(|ws| ws.auto_voted_night));
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());

    *host.settings.borrow_mut() = Ok(Settings {
        automatic_start: true,
        vote_skip: true,
        limited_vote_time: true,
        max_vote_time: 1,
        skip_vote_percent: 100,
        skip_percentage: 100,
        ..Settings::default()
    });
    assert!(
        model
            .command_reload(&host, Actor::Console)
            .contains("reloaded")
    );
    model.tick(&host, 20);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
}

#[test]
fn vote_cannot_restart_active_or_recent_skip() {
    let (host, w) = world_host();
    host.set_time(w, 13_000);
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.use_animation = true;
        s.skip_speed = 100;
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 0;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.vote");
    model.on_bed_enter(&host, a, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());
    model.vote_yes(&host, a, 101, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    model.tick(&host, 101);
    assert_eq!(host.time(w), 13_100);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());

    host.set_time(w, 23_900);
    model.tick(&host, 102);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_none());
    assert!(
        model
            .world(w)
            .is_some_and(|ws| ws.recently_skipped_until.is_some())
    );
    model.vote_yes(&host, a, 103, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
}

#[test]
fn reload_disabling_vote_ends_active_vote() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.vote");
    host.grant(a, "sleeper.reload");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());

    *host.settings.borrow_mut() = Ok(Settings {
        vote_skip: false,
        ..Settings::default()
    });
    assert!(
        model
            .command_reload(&host, Actor::Player(a))
            .contains("reloaded")
    );
    model.tick(&host, 101);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    assert!(
        host.bars()
            .iter()
            .any(|op| matches!(op, BarOp::Remove { key } if key == "vote_1"))
    );
}

#[test]
fn sleeper_starts_vote_menu_and_yes() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.skip_percentage = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    host.grant(b, "sleeper.vote");
    model.on_bed_enter(&host, a, w);
    let ws = model.world(w).expect("state");
    let vote = ws.vote.as_ref().expect("vote");
    assert!(vote.yes.contains(&a));
    assert_eq!(vote.bar_key.as_deref(), Some("vote_1"));
    let sent = host.sent();
    let a_messages: Vec<&str> = sent
        .iter()
        .filter(|(p, _, _)| *p == a)
        .map(|(_, t, _)| t.as_str())
        .collect();
    let b_messages: Vec<&str> = sent
        .iter()
        .filter(|(p, _, _)| *p == b)
        .map(|(_, t, _)| t.as_str())
        .collect();
    assert_eq!(
        a_messages
            .iter()
            .filter(|m| m.contains("Vote below"))
            .count(),
        1
    );
    assert_eq!(
        a_messages
            .iter()
            .filter(|m| m.contains("/sleep yes"))
            .count(),
        1
    );
    assert_eq!(
        a_messages
            .iter()
            .filter(|m| m.contains("/sleep no"))
            .count(),
        1
    );
    assert!(a_messages.iter().any(|m| m.contains("You voted to skip")));
    assert_eq!(
        b_messages
            .iter()
            .filter(|m| m.contains("Vote below"))
            .count(),
        1
    );
    assert_eq!(
        b_messages
            .iter()
            .filter(|m| m.contains("/sleep no"))
            .count(),
        1
    );
    let bars = host.bars();
    assert!(
        bars.iter()
            .any(|op| matches!(op, BarOp::Create { key, .. } if key == "vote_1"))
    );
    assert!(
        bars.iter()
            .filter(|op| matches!(op, BarOp::Show { shown: true, .. }))
            .count()
            >= 2
    );
}

#[test]
fn vote_night_only_and_start_without_sleep() {
    let (host, w) = world_host();
    host.set_time(w, 500);
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    let sent = host.sent();
    assert!(sent.last().expect("msg").1.contains("isn't voting"));
    host.set_time(w, 13_000);
    model.vote_yes(&host, a, 101, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
}

#[test]
fn vote_permission_enabled_duplicate_switch() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_percentage = 100;
        s.skip_vote_percent = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");

    // Permission failure.
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    assert!(host.sent().last().expect("msg").1.contains("permission"));

    host.grant(a, "sleeper.vote");
    // Start and vote yes.
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(
        model
            .world(w)
            .and_then(|ws| ws.vote.as_ref())
            .is_some_and(|v| v.yes.contains(&a))
    );
    // Duplicate yes.
    model.vote_yes(&host, a, 101, Route::Gameplay);
    assert!(
        host.sent()
            .last()
            .expect("msg")
            .1
            .contains("already voted yes")
    );
    // Switch to no.
    model.vote_no(&host, a, 102, Route::Gameplay);
    let ws = model.world(w).expect("state");
    let vote = ws.vote.as_ref().expect("vote");
    assert!(vote.no.contains(&a));
    assert!(!vote.yes.contains(&a));
    assert!(
        host.sent()
            .iter()
            .any(|(_, t, _)| t.contains("voted not to skip"))
    );
    // Duplicate no.
    model.vote_no(&host, a, 103, Route::Gameplay);
    assert!(
        host.sent()
            .last()
            .expect("msg")
            .1
            .contains("already voted no")
    );
}

#[test]
fn vote_threshold_multiples_and_skip_ends_vote() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 50;
        s.yes_multiplier = 2;
        s.no_multiplier = 1;
        s.skip_percentage = 100;
        s.send_votes_on_start = false;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    let _c = join(&host, &mut model, 3, w, survival(), "C");
    let _d = join(&host, &mut model, 4, w, survival(), "D");
    host.grant(a, "sleeper.vote");
    host.grant(b, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
    model.tick(&host, 101);
    // Score = 2*1 = 2, 2*100 >= 50*4 => 200 >= 200: skip starts.
    let ws = model.world(w).expect("state");
    assert!(ws.vote.is_none());
    assert!(ws.skip.is_some());
    let bars = host.bars();
    assert!(
        bars.iter()
            .any(|op| matches!(op, BarOp::Remove { key } if key == "vote_1"))
    );
    let sent = host.sent();
    assert!(sent.iter().any(|(_, t, _)| t.contains("decided to skip")));
}

#[test]
fn vote_negative_score_and_zero_percent() {
    let (host, w) = world_host();
    // Negative score: 1 yes vs 1 no with no_multiplier 3 => -2, not passing.
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 0;
        s.yes_multiplier = 1;
        s.no_multiplier = 3;
        s.skip_percentage = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    host.grant(b, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    model.vote_no(&host, b, 100, Route::Gameplay);
    model.tick(&host, 101);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());

    // Zero percent passes even with no votes.
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 0;
        s.skip_percentage = 100;
    });
    let _a = join(&host, &mut model, 1, w, survival(), "A");
    model.start_vote(&host, w, 100, false);
    model.tick(&host, 101);
    let ws = model.world(w).expect("state");
    assert!(ws.vote.is_none());
    assert!(ws.skip.is_some());
}

#[test]
fn vote_timeout_and_no_automatic_restart() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.automatic_start = true;
        s.limited_vote_time = true;
        s.max_vote_time = 1;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
    });
    let _a = join(&host, &mut model, 1, w, survival(), "A");
    model.now = 0;
    model.tick(&host, 0);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
    assert!(model.world(w).is_some_and(|ws| ws.auto_voted_night));
    for now in 1..20 {
        model.tick(&host, now);
        assert!(
            model.world(w).and_then(|ws| ws.vote.as_ref()).is_some(),
            "tick {now}"
        );
    }
    model.tick(&host, 20);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    assert!(
        host.sent()
            .iter()
            .any(|(_, t, _)| t.contains("ended without skipping"))
    );
    // 20 ticks later, no automatic restart this night.
    model.tick(&host, 40);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    // Day window clears the marker; next night automatic starts again.
    host.set_time(w, 500);
    model.tick(&host, 60);
    assert!(!model.world(w).is_some_and(|ws| ws.auto_voted_night));
    host.set_time(w, 13_000);
    model.tick(&host, 80);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
}

#[test]
fn vote_day_window_ends_silently_and_quit_removes_vote() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
    model.on_leave(&host, a);
    let ws = model.world(w).expect("state");
    let vote = ws.vote.as_ref().expect("vote remains");
    assert!(!vote.yes.contains(&a));
    assert!(
        host.bars()
            .iter()
            .any(|op| matches!(op, BarOp::Show { player, shown: false, .. } if *player == a))
    );
    let _ = b;

    host.set_time(w, 500);
    model.tick(&host, 101);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    assert!(
        !host
            .sent()
            .iter()
            .any(|(_, t, _)| t.contains("timed out") || t.contains("ended without"))
    );
}

#[test]
fn blocked_beds_cancel_and_cast_yes() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.block_beds_after_voting = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    host.grant(b, "sleeper.vote");
    model.vote_no(&host, a, 100, Route::Gameplay);
    // A voted no: bed enter is cancelled and switches to yes.
    assert!(model.on_bed_enter(&host, a, w));
    let ws = model.world(w).expect("state");
    let vote = ws.vote.as_ref().expect("vote");
    assert!(vote.yes.contains(&a));
    assert_eq!(ws.sleepers.len(), 0);
    // B has not voted: bed entry counts normally.
    assert!(!model.on_bed_enter(&host, b, w));
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 1);
}

#[test]
fn two_world_bars_are_isolated() {
    let (host, w1) = world_host();
    let w2 = wid(2);
    host.set_time(w2, 13_000);
    host.world_names
        .borrow_mut()
        .insert(w2, "nether".to_owned());
    host.set_loaded_worlds(&[w1, w2]);
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
        s.send_votes_on_start = false;
    });
    let a = join(&host, &mut model, 1, w1, survival(), "A");
    let _a2 = join(&host, &mut model, 3, w1, survival(), "A2");
    let b = join(&host, &mut model, 2, w2, survival(), "B");
    let _b2 = join(&host, &mut model, 4, w2, survival(), "B2");
    host.grant(a, "sleeper.vote");
    host.grant(b, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    model.vote_yes(&host, b, 100, Route::Gameplay);
    let bars = host.bars();
    assert!(
        bars.iter()
            .any(|op| matches!(op, BarOp::Create { key, .. } if key == "vote_1"))
    );
    assert!(
        bars.iter()
            .any(|op| matches!(op, BarOp::Create { key, .. } if key == "vote_2"))
    );
    assert!(bars.iter().any(|op| matches!(op, BarOp::Show { key, player, shown: true } if key == "vote_1" && *player == a)));
    assert!(bars.iter().any(|op| matches!(op, BarOp::Show { key, player, shown: true } if key == "vote_2" && *player == b)));
    // Day in world 1 ends only its vote and removes only its bar.
    host.set_time(w1, 500);
    model.tick(&host, 101);
    let bars = host.bars();
    assert!(
        bars.iter()
            .any(|op| matches!(op, BarOp::Remove { key } if key == "vote_1"))
    );
    assert!(
        !bars
            .iter()
            .any(|op| matches!(op, BarOp::Remove { key } if key == "vote_2"))
    );
    assert!(model.world(w1).and_then(|ws| ws.vote.as_ref()).is_none());
    assert!(model.world(w2).and_then(|ws| ws.vote.as_ref()).is_some());
}

#[test]
fn actionbar_vote_count_every_second() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
        s.actionbar_vote_count = true;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    model.now = 100;
    model.vote_yes(&host, a, 100, Route::Gameplay);
    let count_actionbars = |host: &FakeHost| {
        host.sent()
            .iter()
            .filter(|(_, _, delivery)| *delivery == Delivery::ActionBar)
            .count()
    };
    let base = count_actionbars(&host);
    model.tick(&host, 119);
    assert_eq!(count_actionbars(&host), base);
    model.tick(&host, 120);
    assert_eq!(count_actionbars(&host), base + 2);
    model.tick(&host, 139);
    assert_eq!(count_actionbars(&host), base + 2);
    model.tick(&host, 140);
    assert_eq!(count_actionbars(&host), base + 4);
}

#[test]
fn persistent_sleep_info_resends_and_expires() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.actionbar_messages = true;
        s.persistent_sleep_info = true;
        s.persistence_time = 2;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    model.now = 100;
    model.on_bed_enter(&host, a, w);
    assert!(
        host.sent()
            .iter()
            .any(|(p, _, d)| *p == a && *d == Delivery::ActionBar)
    );
    let before = host.sent().len();
    model.tick(&host, 120);
    let sent = host.sent();
    assert_eq!(sent.len(), before + 1);
    assert_eq!(sent.last().expect("resend").0, a);
    model.tick(&host, 140);
    assert_eq!(host.sent().len(), before + 1);
    let ws = model.world(w).expect("state");
    assert!(ws.latest_sleep.is_none());
    let _ = b;
}

#[test]
fn broadcast_and_actionbar_routing_and_empty_message() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.actionbar_messages = true;
        s.broadcast_sleep_info = true;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    model.on_bed_enter(&host, a, w);
    let sent = host.sent();
    let info: Vec<_> = sent
        .iter()
        .filter(|(_, t, _)| t.contains("out of a minimum"))
        .collect();
    assert_eq!(info.len(), 2);
    assert!(info.iter().all(|(_, _, d)| *d == Delivery::ActionBar));
    assert!(info.iter().any(|(p, _, _)| *p == a));
    assert!(info.iter().any(|(p, _, _)| *p == b));

    // Empty messages are skipped.
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.messages.sleep_info.clear();
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    let before = host.sent().len();
    model.on_bed_enter(&host, a, w);
    assert_eq!(host.sent().len(), before);
}

#[test]
fn join_ignored_notice_has_filled_placeholders() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 50;
        s.messages.ignored =
            "&c%player% %percent% (%count%) %percent_needed% %count_needed%".to_owned();
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    let _c = join(&host, &mut model, 3, w, survival(), "C");
    model.on_bed_enter(&host, a, w);
    model.set_ignored(&host, a, true).expect("save ignored");
    model
        .set_ignored(&host, pid(4), true)
        .expect("save ignored");
    let d = join(&host, &mut model, 4, w, survival(), "D");
    let sent = host.sent();
    let notice = sent
        .iter()
        .find(|(p, _, _)| *p == d)
        .expect("ignored notice");
    assert!(notice.1.contains("0%"), "{}", notice.1);
    assert!(notice.1.contains("(0)"), "{}", notice.1);
    assert!(notice.1.contains("50%"), "{}", notice.1);
    assert!(notice.1.contains(" 1"), "{}", notice.1);
    assert!(notice.1.contains("\"text\":\"D"), "{}", notice.1);
    let _ = b;
}

#[test]
fn commands_help_respects_permissions() {
    let (host, w) = world_host();
    let mut model = model_with(|_| {});
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let help = model.command_help(&host, Actor::Player(a));
    assert_eq!(help, "&cInvalid command, valid subcommands are: ");
    host.grant(a, "sleeper.vote");
    let help = model.command_help(&host, Actor::Player(a));
    assert!(help.contains("yes, no, votes"));
    assert!(!help.contains("reload"));
    host.grant(a, "sleeper.ignore");
    host.grant(a, "sleeper.reload");
    host.grant(a, "sleeper.data");
    let help = model.command_help(&host, Actor::Player(a));
    assert_eq!(
        help,
        "&cInvalid command, valid subcommands are: yes, no, votes, ignore, reload"
    );
    let console = model.command_help(&host, Actor::Console);
    assert!(console.contains("yes, no, votes, ignore, reload"));
}

#[test]
fn commands_ignore_self_other_state_and_not_found() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 100);
    let a = join(&host, &mut model, 1, w, survival(), "Alice");
    let b = join(&host, &mut model, 2, w, survival(), "Bob");
    host.grant(a, "sleeper.ignore");

    // Permission denial.
    let denied = model.command_ignore(&host, Actor::Player(b), None, None);
    assert!(denied.contains("permission"));
    // Console without a target.
    let only = model.command_ignore(&host, Actor::Console, None, None);
    assert!(only.contains("only be run by players"));
    // Self toggle on and off.
    let on = model.command_ignore(&host, Actor::Player(a), None, None);
    assert!(on.contains("now ignored"));
    assert!(model.ignored.contains(&a));
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 1);
    assert!(
        host.saved_ignored
            .borrow()
            .as_ref()
            .is_some_and(|set| set.contains(&a))
    );
    let off = model.command_ignore(&host, Actor::Player(a), None, None);
    assert!(off.contains("no longer ignored"));
    assert!(!model.ignored.contains(&a));
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 2);
    // Other player toggle by name.
    let on = model.command_ignore(&host, Actor::Console, Some("bob"), None);
    assert!(on.contains("Bob is now ignored"));
    assert!(model.ignored.contains(&b));
    let off = model.command_ignore(&host, Actor::Console, Some("Bob"), None);
    assert!(off.contains("Bob is no longer ignored"));
    // Explicit true, duplicate, explicit false, invalid state, not found.
    let on = model.command_ignore(&host, Actor::Console, Some("Bob"), Some("true"));
    assert!(on.contains("now ignored"));
    let dup = model.command_ignore(&host, Actor::Console, Some("Bob"), Some("TRUE"));
    assert!(dup.contains("already ignored"));
    let invalid = model.command_ignore(&host, Actor::Console, Some("Bob"), Some("maybe"));
    assert!(invalid.contains("MAYBE is not TRUE or FALSE"));
    let off = model.command_ignore(&host, Actor::Console, Some("Bob"), Some("FALSE"));
    assert!(off.contains("no longer ignored"));
    let missing = model.command_ignore(&host, Actor::Console, Some("Ghost"), None);
    assert!(missing.contains("Ghost not found"));
}

#[test]
fn ignore_removes_counted_sleeper() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 100);
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.ignore");
    model.on_bed_enter(&host, a, w);
    assert_eq!(model.world(w).map_or(0, |ws| ws.sleepers.len()), 1);
    model.command_ignore(&host, Actor::Player(a), None, None);
    assert!(model.world(w).is_none_or(|ws| ws.sleepers.is_empty()));
}

#[test]
fn commands_reload_success_and_failure_keep_old() {
    let (host, w) = world_host();
    let mut model = model_with(|s| s.skip_percentage = 25);
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.reload");
    let denied = model.command_reload(&host, Actor::Player(pid(2)));
    assert!(denied.contains("permission"));

    let new_settings = Settings {
        skip_percentage: 40,
        ..Settings::default()
    };
    *host.settings.borrow_mut() = Ok(new_settings);
    let ok = model.command_reload(&host, Actor::Player(a));
    assert!(ok.contains("reloaded"));
    assert_eq!(model.settings.skip_percentage, 40);

    *host.settings.borrow_mut() = Err("bad config".to_owned());
    let fail = model.command_reload(&host, Actor::Console);
    assert!(fail.contains("bad config"));
    assert_eq!(model.settings.skip_percentage, 40);
    assert!(host.warnings().iter().any(|w| w.contains("bad config")));
}

#[test]
fn commands_votes_and_debug() {
    let (host, w) = world_host();
    host.world_names.borrow_mut().insert(w, "world".to_owned());
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
        s.actionbar_messages = true;
    });
    let a = join(&host, &mut model, 1, w, survival(), "Alice");
    let only = model
        .command_votes(&host, Actor::Console)
        .expect("only players");
    assert!(only.contains("only be run by players"));
    let denied = model.command_votes(&host, Actor::Player(a));
    assert!(denied.is_some_and(|m| m.contains("permission")));
    host.grant(a, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    let before = host.sent().len();
    assert!(model.command_votes(&host, Actor::Player(a)).is_none());
    let sent = host.sent();
    assert_eq!(sent.len(), before + 1);
    assert_eq!(sent.last().expect("votes").2, Delivery::ActionBar);
    assert!(sent.last().expect("votes").1.contains("Votes:"));
    // debug denial and toggle/dump.
    let denied = model.command_debug(&host, Actor::Player(a));
    assert!(denied.is_err());
    host.grant(a, "sleeper.data");
    let lines = model.command_debug(&host, Actor::Player(a)).expect("debug");
    assert!(lines.iter().any(|l| l.contains("Debug enabled")));
    assert!(model.debug_players.contains(&a));
    assert!(lines.iter().any(|l| l.contains("Sleeping per world")));
    assert!(lines.iter().any(|l| l.contains("world - 0")));
    assert!(lines.iter().any(|l| l.contains("world - 1")));
    let lines = model
        .command_debug(&host, Actor::Player(a))
        .expect("debug off");
    assert!(lines.iter().any(|l| l.contains("Debug disabled")));
    assert!(!model.debug_players.contains(&a));
    let only = model
        .command_debug(&host, Actor::Console)
        .expect_err("only players");
    assert!(only.contains("only be run by players"));
}

#[test]
fn completions_filter_by_permission_and_prefix() {
    let (host, w) = world_host();
    let mut model = model_with(|_| {});
    let a = join(&host, &mut model, 1, w, survival(), "Alice");
    let _b = join(&host, &mut model, 2, w, survival(), "Bob");
    let sender = Sender::Player(a.raw());
    assert_eq!(commands::completions(&host, sender, &[], "").len(), 0);
    host.grant(a, "sleeper.vote");
    assert_eq!(
        commands::completions(&host, sender, &[], ""),
        vec!["yes", "no", "votes"]
    );
    assert_eq!(commands::completions(&host, sender, &[], "y"), vec!["yes"]);
    assert_eq!(commands::completions(&host, sender, &[], "Y"), vec!["yes"]);
    host.grant(a, "sleeper.ignore");
    host.grant(a, "sleeper.data");
    host.grant(a, "sleeper.reload");
    let all = commands::completions(&host, sender, &[], "");
    assert!(all.contains(&"ignore".to_owned()));
    assert!(all.contains(&"reload".to_owned()));
    assert!(all.contains(&"debug".to_owned()));
    let names = commands::completions(&host, sender, &["ignore"], "A");
    assert_eq!(names, vec!["Alice"]);
    let names = commands::completions(&host, sender, &["ignore"], "a");
    assert_eq!(names, vec!["Alice"]);
    let states = commands::completions(&host, sender, &["ignore", "Alice"], "T");
    assert_eq!(states, vec!["TRUE"]);
    let states = commands::completions(&host, sender, &["ignore", "Alice"], "t");
    assert_eq!(states, vec!["TRUE"]);
    let states = commands::completions(&host, sender, &["ignore", "Alice"], "f");
    assert_eq!(states, vec!["FALSE"]);
    let none = commands::completions(&host, sender, &["ignore", "Alice"], "");
    assert_eq!(none, vec!["TRUE", "FALSE"]);
}

#[test]
fn command_vote_permission_and_routing() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
        s.actionbar_messages = true;
    });
    let a = join(&host, &mut model, 1, w, survival(), "Alice");
    let only = model
        .command_vote(&host, Actor::Console, true, 100)
        .expect("only players");
    assert!(only.contains("only be run by players"));
    let only_votes = model
        .command_votes(&host, Actor::Console)
        .expect("only players");
    assert!(only_votes.contains("only be run by players"));
    let denied = model.command_vote(&host, Actor::Player(a), true, 100);
    assert!(denied.is_some_and(|m| m.contains("permission")));
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    host.grant(a, "sleeper.vote");
    assert!(
        model
            .command_vote(&host, Actor::Player(a), true, 100)
            .is_none()
    );
    let sent = host.sent();
    assert!(
        sent.iter()
            .any(|(_, t, d)| t.contains("voted to skip") && *d == Delivery::ActionBar)
    );
}

#[test]
fn on_join_shows_active_vote_bar() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    let b = join(&host, &mut model, 2, w, survival(), "B");
    let bars = host.bars();
    assert!(bars.iter().any(|op| matches!(op, BarOp::Show { key, player, shown: true } if key == "vote_1" && *player == b)));
}

#[test]
fn unload_removes_bar_and_presence() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    model.on_world_unload(&host, w);
    assert_eq!(model.presence.len(), 0);
    assert!(
        host.bars()
            .iter()
            .any(|op| matches!(op, BarOp::Remove { key } if key == "vote_1"))
    );
}

#[test]
fn native_format_message_is_json() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.format = Format::Native;
        s.skip_percentage = 100;
        s.messages.sleep_info = "<green>Sleep <gold>%count%".to_owned();
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    model.on_bed_enter(&host, a, w);
    let sent = host.sent();
    let last = sent.last().expect("message");
    assert!(last.1.starts_with('['));
    assert!(last.1.contains("Sleep "));
    assert!(last.1.contains('1'));
}

#[test]
fn world_state_fits_budget() {
    assert!(std::mem::size_of::<WorldState>() <= 256);
    assert!(std::mem::size_of::<Vote>() <= 160);
}

#[test]
fn vote_skip_with_no_eligible_players_keeps_skip_state() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 0;
        s.skip_percentage = 100;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    host.grant(a, "sleeper.vote");
    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_some());
    model.on_leave(&host, a);
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 0);
    model.tick(&host, 101);
    let ws = model.world(w).expect("skip world state");
    assert!(ws.skip.is_some());
    assert!(ws.vote.is_none());
}

#[test]
fn ineligible_players_cannot_vote_and_lose_existing_votes() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
        s.send_votes_on_start = false;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    host.grant(b, "sleeper.vote");
    model.set_ignored(&host, b, true).expect("save ignored");
    model.vote_yes(&host, b, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    assert!(
        host.sent()
            .last()
            .expect("reply")
            .1
            .contains("isn't voting")
    );

    model.vote_yes(&host, a, 100, Route::Gameplay);
    assert!(model.world(w).is_some_and(|ws| ws.vote.is_some()));

    model.set_ignored(&host, b, false).expect("save ignored");
    model.vote_yes(&host, b, 100, Route::Gameplay);
    assert!(
        model
            .world(w)
            .and_then(|ws| ws.vote.as_ref())
            .is_some_and(|v| v.yes.contains(&b))
    );

    model.set_ignored(&host, b, true).expect("save ignored");
    assert!(
        model
            .world(w)
            .and_then(|ws| ws.vote.as_ref())
            .is_some_and(|v| !v.yes.contains(&b))
    );

    model.set_ignored(&host, b, false).expect("save ignored");
    model.vote_yes(&host, b, 100, Route::Gameplay);
    model.on_game_mode_change(b, creative());
    assert!(
        model
            .world(w)
            .and_then(|ws| ws.vote.as_ref())
            .is_some_and(|v| !v.yes.contains(&b))
    );
    model.vote_yes(&host, b, 100, Route::Gameplay);
    assert!(
        model
            .world(w)
            .and_then(|ws| ws.vote.as_ref())
            .is_some_and(|v| !v.yes.contains(&b))
    );

    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_vote_percent = 100;
        s.skip_percentage = 100;
        s.send_votes_on_start = false;
    });
    let c = join(&host, &mut model, 3, w, creative(), "C");
    host.grant(c, "sleeper.vote");
    model.vote_yes(&host, c, 100, Route::Gameplay);
    assert!(model.world(w).and_then(|ws| ws.vote.as_ref()).is_none());
    assert!(
        host.sent()
            .last()
            .expect("reply")
            .1
            .contains("isn't voting")
    );
}

#[test]
fn bed_enter_during_skip_does_not_send_vote_menu_or_no_vote() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.vote_skip = true;
        s.start_without_sleep = true;
        s.skip_percentage = 50;
        s.skip_vote_percent = 0;
        s.skip_speed = 100;
        s.send_votes_on_start = true;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    host.grant(a, "sleeper.vote");
    host.grant(b, "sleeper.vote");
    model.now = 100;
    model.on_bed_enter(&host, a, w);
    assert!(model.world(w).and_then(|ws| ws.skip.as_ref()).is_some());

    let before = host.sent().len();
    model.on_bed_enter(&host, b, w);
    let sent = host.sent();
    for (_, text, _) in &sent[before..] {
        assert!(!text.contains("Vote below"), "{text}");
        assert!(!text.contains("/sleep yes"), "{text}");
        assert!(!text.contains("/sleep no"), "{text}");
        assert!(!text.contains("isn't voting"), "{text}");
    }

    let before = host.sent().len();
    model.vote_yes(&host, a, 101, Route::Gameplay);
    let sent = host.sent();
    for (_, text, _) in &sent[before..] {
        assert!(!text.contains("Vote below"), "{text}");
        assert!(!text.contains("/sleep yes"), "{text}");
        assert!(!text.contains("/sleep no"), "{text}");
    }

    host.set_time(w, 23_900);
    model.tick(&host, 102);
    assert!(
        model
            .world(w)
            .is_some_and(|ws| ws.recently_skipped_until.is_some())
    );
    host.set_time(w, 13_000);
    let c = join(&host, &mut model, 3, w, survival(), "C");
    let before = host.sent().len();
    model.on_bed_enter(&host, c, w);
    let sent = host.sent();
    for (_, text, _) in &sent[before..] {
        assert!(!text.contains("Vote below"), "{text}");
        assert!(!text.contains("/sleep yes"), "{text}");
        assert!(!text.contains("/sleep no"), "{text}");
        assert!(!text.contains("isn't voting"), "{text}");
    }
}

#[test]
fn persistent_sleep_info_re_renders_after_roster_changes() {
    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.actionbar_messages = true;
        s.persistent_sleep_info = true;
        s.persistence_time = 5;
        s.broadcast_sleep_info = true;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    model.now = 100;
    model.on_bed_enter(&host, a, w);
    assert!(
        host.sent()
            .iter()
            .any(|(_, t, _)| t.contains("50%") && t.contains("(1)"))
    );
    model.on_leave(&host, b);
    let before = host.sent().len();
    model.tick(&host, 120);
    let sent = host.sent();
    let new = &sent[before..];
    assert!(new.iter().any(|(p, t, d)| *p == a
        && *d == Delivery::ActionBar
        && t.contains("100%")
        && t.contains("(1)")));
    assert!(new.iter().all(|(_, t, _)| !t.contains("50%")));

    let (host, w) = world_host();
    let mut model = model_with(|s| {
        s.skip_percentage = 100;
        s.actionbar_messages = true;
        s.persistent_sleep_info = true;
        s.persistence_time = 5;
        s.broadcast_sleep_info = false;
    });
    let a = join(&host, &mut model, 1, w, survival(), "A");
    let b = join(&host, &mut model, 2, w, survival(), "B");
    let _c = join(&host, &mut model, 3, w, survival(), "C");
    model.now = 100;
    model.on_bed_enter(&host, a, w);
    model.on_bed_enter(&host, b, w);
    model.on_bed_leave(&host, a, w);
    let before = host.sent().len();
    model.tick(&host, 120);
    let sent = host.sent();
    let new = &sent[before..];
    assert!(new.iter().any(|(p, t, d)| *p == b
        && *d == Delivery::ActionBar
        && t.contains("33.33%")
        && t.contains("(1)")));
    assert!(new.iter().all(|(_, t, _)| !t.contains("66.67%")));
    model.on_bed_leave(&host, b, w);
    assert!(model.world(w).is_none_or(|ws| ws.latest_sleep.is_none()));
    let before = host.sent().len();
    model.tick(&host, 140);
    assert_eq!(host.sent().len(), before);
}

#[test]
fn ignore_save_failure_keeps_state_and_reports_error() {
    let (host, w) = world_host();
    let mut model = model_with(|_| {});
    let _a = join(&host, &mut model, 1, w, survival(), "A");
    let _b = join(&host, &mut model, 2, w, survival(), "B");
    *host.save_error.borrow_mut() = Some("disk full".to_owned());
    let reply = model.command_ignore(&host, Actor::Console, Some("B"), Some("TRUE"));
    assert!(reply.contains("disk full"), "{reply}");
    assert!(!model.ignored.contains(&pid(2)));
    assert_eq!(model.world(w).map_or(0, |ws| ws.eligible), 2);
    assert!(host.saved_ignored.borrow().is_none());
}

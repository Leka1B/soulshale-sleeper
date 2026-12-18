//! `/sleep` command tree, completion, and command-specific model operations.

use soulshale_plugin::prelude::*;
use soulshale_plugin::{Command, Invocation, Sender};

use crate::Sleeper;
use crate::host::NativeHost;
use crate::model::{Actor, Host, Model, PlayerId, Route};
use crate::render;

fn actor(sender: Sender) -> Actor {
    match sender {
        Sender::Player(uuid) => Actor::Player(PlayerId(uuid)),
        Sender::Console => Actor::Console,
        Sender::CommandBlock(..) | Sender::Entity(..) => Actor::Other,
    }
}

fn actor_has_permission(host: &impl Host, actor: Actor, node: &str) -> bool {
    match actor {
        Actor::Player(uuid) => host.has_permission(uuid, node),
        Actor::Console => true,
        Actor::Other => false,
    }
}

fn render_template(template: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    render::render(template, pairs, &mut out);
    out
}

fn save_ignore_failed(format: crate::config::Format, error: &str) -> String {
    match format {
        crate::config::Format::Native => format!("<red>Sleep ignore save failed: {error}"),
        crate::config::Format::Legacy => format!("&cSleep ignore save failed: {error}"),
    }
}

impl Model {
    pub fn command_help(&self, host: &impl Host, actor: Actor) -> String {
        let mut parts = Vec::new();
        if actor_has_permission(host, actor, "sleeper.vote") {
            parts.push("yes, no, votes");
        }
        if actor_has_permission(host, actor, "sleeper.ignore") {
            parts.push("ignore");
        }
        if actor_has_permission(host, actor, "sleeper.reload") {
            parts.push("reload");
        }
        format_settings_help(&self.settings.messages.sleep_help_list, &parts)
    }

    pub fn command_ignore(
        &mut self,
        host: &impl Host,
        actor: Actor,
        target: Option<&str>,
        state: Option<&str>,
    ) -> String {
        if !actor_has_permission(host, actor, "sleeper.ignore") {
            return self.settings.messages.no_permission.clone();
        }
        let (player, value, success) = match (target, state) {
            (None, _) => {
                let Actor::Player(player) = actor else {
                    return self.settings.messages.only_players.clone();
                };
                if self.ignored.contains(&player) {
                    (
                        player,
                        false,
                        self.settings.messages.self_ignore_off.clone(),
                    )
                } else {
                    (player, true, self.settings.messages.self_ignore_on.clone())
                }
            }
            (Some(target_name), None) => {
                let Some(uuid) = host.online_uuid_by_name(target_name) else {
                    return render_template(
                        &self.settings.messages.player_not_found,
                        &[("player", target_name)],
                    );
                };
                let name = host
                    .online_name(uuid)
                    .unwrap_or_else(|| target_name.to_owned());
                if self.ignored.contains(&uuid) {
                    (
                        uuid,
                        false,
                        render_template(
                            &self.settings.messages.other_ignore_off,
                            &[("player", &name)],
                        ),
                    )
                } else {
                    (
                        uuid,
                        true,
                        render_template(
                            &self.settings.messages.other_ignore_on,
                            &[("player", &name)],
                        ),
                    )
                }
            }
            (Some(target_name), Some(state)) => {
                let Some(uuid) = host.online_uuid_by_name(target_name) else {
                    return render_template(
                        &self.settings.messages.player_not_found,
                        &[("player", target_name)],
                    );
                };
                let name = host
                    .online_name(uuid)
                    .unwrap_or_else(|| target_name.to_owned());
                let state_upper = state.to_ascii_uppercase();
                if state_upper != "TRUE" && state_upper != "FALSE" {
                    return render_template(
                        &self.settings.messages.invalid_state,
                        &[("input", &state_upper)],
                    );
                }
                if state_upper == "TRUE" {
                    if self.ignored.contains(&uuid) {
                        return render_template(
                            &self.settings.messages.other_already_ignored,
                            &[("player", &name)],
                        );
                    }
                    (
                        uuid,
                        true,
                        render_template(
                            &self.settings.messages.other_ignore_on,
                            &[("player", &name)],
                        ),
                    )
                } else {
                    (
                        uuid,
                        false,
                        render_template(
                            &self.settings.messages.other_ignore_off,
                            &[("player", &name)],
                        ),
                    )
                }
            }
        };
        match self.set_ignored(host, player, value) {
            Ok(()) => success,
            Err(error) => save_ignore_failed(self.settings.format, &error),
        }
    }

    pub fn command_reload(&mut self, host: &impl Host, actor: Actor) -> String {
        if !actor_has_permission(host, actor, "sleeper.reload") {
            return self.settings.messages.no_permission.clone();
        }
        match host.load_settings(true) {
            Ok(settings) => {
                self.settings = settings;
                if !(self.settings.automatic_start && self.settings.vote_skip) {
                    for world in self.worlds.keys().copied().collect::<Vec<_>>() {
                        if let Some(ws) = self.worlds.get_mut(&world) {
                            ws.auto_voted_night = false;
                        }
                        self.cleanup_world(world);
                    }
                }
                for ws in self.worlds.values_mut() {
                    if let Some(vote) = ws.vote.as_mut() {
                        vote.bar_yes = u32::MAX;
                        vote.bar_no = u32::MAX;
                    }
                }
                self.settings.messages.config_reloaded.clone()
            }
            Err(error) => {
                host.log_warn(&format!("config reload failed: {error}"));
                match self.settings.format {
                    crate::config::Format::Native => {
                        format!("<red>Sleep config reload failed: {error}")
                    }
                    crate::config::Format::Legacy => {
                        format!("&cSleep config reload failed: {error}")
                    }
                }
            }
        }
    }

    /// Handles `/sleep yes` and `/sleep no`. Returns a chat response on permission denial.
    pub fn command_vote(
        &mut self,
        host: &impl Host,
        actor: Actor,
        yes: bool,
        now: u64,
    ) -> Option<String> {
        let Actor::Player(player) = actor else {
            return Some(self.settings.messages.only_players.clone());
        };
        if !actor_has_permission(host, actor, "sleeper.vote") {
            return Some(self.settings.messages.no_permission.clone());
        }
        if yes {
            self.vote_yes(host, player, now, Route::Gameplay);
        } else {
            self.vote_no(host, player, now, Route::Gameplay);
        }
        None
    }

    /// Handles `/sleep votes`. Returns a chat response on permission denial.
    pub fn command_votes(&mut self, host: &impl Host, actor: Actor) -> Option<String> {
        let Actor::Player(player) = actor else {
            return Some(self.settings.messages.only_players.clone());
        };
        if !actor_has_permission(host, actor, "sleeper.vote") {
            return Some(self.settings.messages.no_permission.clone());
        }
        self.show_votes(host, player, Route::Gameplay);
        None
    }

    /// Handles `/sleep debug`. Returns the configured denial message when not permitted.
    pub fn command_debug(
        &mut self,
        host: &impl Host,
        actor: Actor,
    ) -> std::result::Result<Vec<String>, String> {
        let Actor::Player(player) = actor else {
            return Err(self.settings.messages.only_players.clone());
        };
        if !actor_has_permission(host, actor, "sleeper.data") {
            return Err(self.settings.messages.no_permission.clone());
        }
        let mut out = Vec::new();
        if self.debug_players.contains(&player) {
            self.debug_players.remove(&player);
            out.push("<yellow>DEBUG: <gray>Debug disabled".to_owned());
        } else {
            self.debug_players.insert(player);
            out.push("<yellow>DEBUG: <gray>Debug enabled".to_owned());
        }
        out.push("<red>Sleep data:".to_owned());
        if self.presence.get(&player).is_some_and(|p| {
            p.game_mode == soulshale_plugin::abi::game_mode::SPECTATOR
                || p.game_mode == soulshale_plugin::abi::game_mode::CREATIVE
        }) {
            out.push("<gray>Note: you will be ignored from sleep calculations in spectator or creative mode.".to_owned());
        }
        out.push("<green>Sleeping per world:".to_owned());
        let mut world_keys: Vec<_> = self.worlds.keys().copied().collect();
        world_keys.sort_by_key(|w| (w.0.index, w.0.generation));
        for world in &world_keys {
            if let Some(name) = host.world_name(*world)
                && let Some(ws) = self.worlds.get(world)
            {
                out.push(format!("<gray>{name} - {}", ws.sleepers.len()));
            }
        }
        out.push("<green>Latest 'online' player count per world:".to_owned());
        for world in &world_keys {
            if let Some(name) = host.world_name(*world)
                && let Some(ws) = self.worlds.get(world)
            {
                out.push(format!("<gray>{name} - {}", ws.eligible));
            }
        }
        out.push(format!(
            "<green>True online player count: <gray>{}",
            self.presence.len()
        ));
        let skipping: Vec<String> = world_keys
            .iter()
            .filter(|w| self.worlds.get(w).is_some_and(|ws| ws.skip.is_some()))
            .filter_map(|w| host.world_name(*w))
            .collect();
        out.push(format!("<green>Skipping: <gray>[{}]", skipping.join(", ")));
        let online_ignored: Vec<PlayerId> = self
            .presence
            .keys()
            .filter(|p| self.ignored.contains(p))
            .copied()
            .collect();
        out.push(format!(
            "<green>Ignored player count: <gray>{}",
            online_ignored.len()
        ));
        out.push("<green>Ignoring players:".to_owned());
        for uuid in online_ignored {
            if let Some(name) = host.online_name(uuid) {
                out.push(format!("<gray>{name}"));
            }
        }
        Ok(out)
    }
}

fn format_settings_help(prefix: &str, parts: &[&str]) -> String {
    format!("{prefix}{}", parts.join(", "))
}

fn matches_prefix(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len()
        && value.is_char_boundary(prefix.len())
        && value[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// Suggestion list, filtered by sender permission and typed prefix.
pub fn completions(host: &impl Host, sender: Sender, prior: &[&str], prefix: &str) -> Vec<String> {
    let actor = actor(sender);
    let mut all: Vec<String> = Vec::new();
    match prior {
        [] => {
            if actor_has_permission(host, actor, "sleeper.ignore") {
                all.push("ignore".to_owned());
            }
            if actor_has_permission(host, actor, "sleeper.reload") {
                all.push("reload".to_owned());
            }
            if actor_has_permission(host, actor, "sleeper.vote") {
                all.push("yes".to_owned());
                all.push("no".to_owned());
                all.push("votes".to_owned());
            }
            if actor_has_permission(host, actor, "sleeper.data") {
                all.push("debug".to_owned());
            }
        }
        [first] if first.eq_ignore_ascii_case("ignore") => {
            if actor_has_permission(host, actor, "sleeper.ignore") {
                all.extend(host.online_names());
            }
        }
        [first, _]
            if first.eq_ignore_ascii_case("ignore")
                && actor_has_permission(host, actor, "sleeper.ignore") =>
        {
            all.push("TRUE".to_owned());
            all.push("FALSE".to_owned());
        }
        _ => {}
    }
    all.retain(|s| matches_prefix(s, prefix));
    all
}

fn reply_chat(
    inv: &Invocation<'_>,
    rendered: &str,
    settings: &crate::config::Settings,
) -> Result<()> {
    if let Some(text) = render::to_text(rendered, settings.format) {
        inv.reply(&text)?;
    }
    Ok(())
}

fn reply_debug(inv: &Invocation<'_>, lines: &[String]) -> Result<()> {
    for line in lines {
        inv.reply(&Text::mini(line))?;
    }
    Ok(())
}

pub fn build_tree() -> Command<Sleeper> {
    let ignore_target = Command::<Sleeper>::argument("target", ArgType::Word)
        .suggests(|_this, _ctx, req| {
            Ok(completions(
                &NativeHost,
                req.sender(),
                &["ignore"],
                req.remaining(),
            ))
        })
        .executes(|this, _ctx, inv| {
            let host = NativeHost;
            let actor = actor(inv.sender());
            let target = inv.string("target");
            let rendered = this.model.command_ignore(&host, actor, target, None);
            reply_chat(inv, &rendered, &this.model.settings)?;
            Ok(1)
        })
        .then(
            Command::<Sleeper>::argument("state", ArgType::Word)
                .suggests(|_this, _ctx, req| {
                    Ok(completions(
                        &NativeHost,
                        req.sender(),
                        &["ignore", "target"],
                        req.remaining(),
                    ))
                })
                .executes(|this, _ctx, inv| {
                    let host = NativeHost;
                    let actor = actor(inv.sender());
                    let target = inv.string("target");
                    let state = inv.string("state");
                    let rendered = this.model.command_ignore(&host, actor, target, state);
                    reply_chat(inv, &rendered, &this.model.settings)?;
                    Ok(1)
                }),
        );

    Command::<Sleeper>::literal("sleep")
        .requires("sleeper.sleep")
        .suggests(|_this, _ctx, req| {
            let host = NativeHost;
            Ok(completions(&host, req.sender(), &[], req.remaining()))
        })
        .executes(|this, _ctx, inv| {
            let host = NativeHost;
            let actor = actor(inv.sender());
            let rendered = this.model.command_help(&host, actor);
            reply_chat(inv, &rendered, &this.model.settings)?;
            Ok(1)
        })
        .then(
            Command::<Sleeper>::literal("ignore")
                .executes(|this, _ctx, inv| {
                    let host = NativeHost;
                    let actor = actor(inv.sender());
                    let rendered = this.model.command_ignore(&host, actor, None, None);
                    reply_chat(inv, &rendered, &this.model.settings)?;
                    Ok(1)
                })
                .then(ignore_target),
        )
        .then(
            Command::<Sleeper>::literal("reload").executes(|this, _ctx, inv| {
                let host = NativeHost;
                let actor = actor(inv.sender());
                let rendered = this.model.command_reload(&host, actor);
                reply_chat(inv, &rendered, &this.model.settings)?;
                Ok(1)
            }),
        )
        .then(
            Command::<Sleeper>::literal("yes").executes(|this, _ctx, inv| {
                let host = NativeHost;
                let actor = actor(inv.sender());
                if let Some(rendered) = this.model.command_vote(&host, actor, true, this.model.now)
                {
                    reply_chat(inv, &rendered, &this.model.settings)?;
                }
                Ok(1)
            }),
        )
        .then(
            Command::<Sleeper>::literal("no").executes(|this, _ctx, inv| {
                let host = NativeHost;
                let actor = actor(inv.sender());
                if let Some(rendered) = this.model.command_vote(&host, actor, false, this.model.now)
                {
                    reply_chat(inv, &rendered, &this.model.settings)?;
                }
                Ok(1)
            }),
        )
        .then(
            Command::<Sleeper>::literal("votes").executes(|this, _ctx, inv| {
                let host = NativeHost;
                let actor = actor(inv.sender());
                if let Some(rendered) = this.model.command_votes(&host, actor) {
                    reply_chat(inv, &rendered, &this.model.settings)?;
                }
                Ok(1)
            }),
        )
        .then(
            Command::<Sleeper>::literal("debug").executes(|this, _ctx, inv| {
                let host = NativeHost;
                let actor = actor(inv.sender());
                match this.model.command_debug(&host, actor) {
                    Ok(lines) => reply_debug(inv, &lines)?,
                    Err(rendered) => reply_chat(inv, &rendered, &this.model.settings)?,
                }
                Ok(1)
            }),
        )
}

/// Registers the permissions and `/sleep` tree.
pub fn register(load: &mut Load<Sleeper>) -> Result<()> {
    load.permission("sleeper.sleep", PermissionDefault::True)?;
    load.permission("sleeper.vote", PermissionDefault::True)?;
    load.permission("sleeper.reload", PermissionDefault::Op)?;
    load.permission("sleeper.ignore", PermissionDefault::Op)?;
    load.permission("sleeper.data", PermissionDefault::Op)?;
    load.command(build_tree())
}

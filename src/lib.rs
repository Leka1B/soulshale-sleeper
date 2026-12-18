mod commands;
mod config;
mod host;
mod model;
mod render;

use std::collections::HashSet;

use soulshale_plugin::abi;
use soulshale_plugin::prelude::*;

use crate::config::Settings;
use crate::host::NativeHost;
use crate::model::{BarOp, Host, Model, PlayerId, WorldId};

#[derive(Debug)]
pub struct Sleeper {
    pub model: Model,
}

fn world_game_mode(player: Uuid, fallback: u32) -> u32 {
    Player::new(player)
        .info()
        .map_or(fallback, |info| info.game_mode)
}

impl Plugin for Sleeper {
    fn load(load: &mut Load<Self>) -> Result<Self> {
        load.config(include_str!("../config.toml"))?;
        commands::register(load)?;

        load.on::<event::PlayerJoin>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                let player = e.player();
                let world = e.world();
                let mode = world_game_mode(player, abi::game_mode::SURVIVAL);
                this.model
                    .on_join(&NativeHost, PlayerId(player), WorldId(world), mode);
                Ok(())
            })?;
        load.on::<event::PlayerLeave>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                this.model.on_leave(&NativeHost, PlayerId(e.player()));
                Ok(())
            })?;
        load.on::<event::PlayerBedEnter>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                let cancel =
                    this.model
                        .on_bed_enter(&NativeHost, PlayerId(e.player()), WorldId(e.world()));
                if cancel {
                    e.cancel();
                }
                Ok(())
            })?;
        load.on::<event::PlayerBedLeave>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                this.model
                    .on_bed_leave(&NativeHost, PlayerId(e.player()), WorldId(e.world()));
                Ok(())
            })?;
        load.on::<event::PlayerChangeWorld>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                this.model.on_change_world(
                    &NativeHost,
                    PlayerId(e.player()),
                    WorldId(e.to().world),
                );
                Ok(())
            })?;
        load.on::<event::PlayerRespawn>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                this.model.on_change_world(
                    &NativeHost,
                    PlayerId(e.player()),
                    WorldId(e.to().world),
                );
                Ok(())
            })?;
        load.on::<event::PlayerGameModeChange>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                this.model.on_game_mode_change(PlayerId(e.player()), e.to());
                Ok(())
            })?;
        load.on::<event::WorldUnload>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                this.model.on_world_unload(&NativeHost, WorldId(e.world()));
                Ok(())
            })?;
        load.on::<event::TimeSkip>()
            .priority(Priority::HIGHEST)
            .handle(|_this, _ctx, e| {
                if Model::cancels_time_skip(e.reason()) {
                    e.cancel();
                }
                Ok(())
            })?;
        load.on::<event::TickStart>()
            .priority(Priority::NORMAL)
            .handle(|this, _ctx, e| {
                this.model.tick(&NativeHost, e.tick());
                Ok(())
            })?;

        Ok(Self {
            model: Model::new(Settings::default(), HashSet::new()),
        })
    }

    fn enable(&mut self, _ctx: &Ctx<'_>) -> Result<()> {
        self.model.init(&NativeHost).map_err(Error::msg)
    }

    fn disable(&mut self, _ctx: &Ctx<'_>) -> Result<()> {
        let keys: Vec<String> = self
            .model
            .worlds
            .values()
            .filter_map(|ws| ws.vote.as_ref().and_then(|v| v.bar_key.clone()))
            .collect();
        for key in keys {
            let _ = NativeHost.bar(BarOp::Remove { key });
        }
        for ws in self.model.worlds.values_mut() {
            if let Some(vote) = ws.vote.as_mut() {
                vote.bar_key = None;
            }
        }
        Ok(())
    }
}

soulshale_plugin::export_plugin!(Sleeper);

#[cfg(test)]
mod alloc_probe;

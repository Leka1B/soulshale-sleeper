//! Production Soulshale adapter for [`Host`].

use std::collections::HashSet;
use std::fs;

use soulshale_plugin::data_dir;
use soulshale_plugin::{Player, Text, World, abi};

use crate::config::{self, Settings};
use crate::model::{BarOp, Delivery, Host, OnlinePlayer, PlayerId, WorldId};

/// Maps a world record to the name Java's `World.getName()` would show for default dimensions.
fn world_display_name(folder: &str, dimension: &str) -> String {
    match dimension {
        "minecraft:the_nether" => format!("{folder}_nether"),
        "minecraft:the_end" => format!("{folder}_the_end"),
        "minecraft:overworld" => folder.to_owned(),
        other => format!("{folder} ({other})"),
    }
}

/// Zero-overhead adapter calling the native APIs directly.
#[derive(Clone, Copy, Debug)]
pub struct NativeHost;

impl Host for NativeHost {
    fn world_time(&self, world: WorldId) -> soulshale_plugin::Result<i64> {
        World(world.raw()).time()
    }

    fn set_world_time(&self, world: WorldId, time: i64) -> soulshale_plugin::Result<()> {
        World(world.raw()).set_time(time)
    }

    fn clear_weather(&self, world: WorldId) -> soulshale_plugin::Result<()> {
        // -1 picks Vanilla's random clear duration, matching `/weather clear`.
        World(world.raw()).set_weather(abi::worlds::weather::CLEAR, -1)
    }

    fn worlds(&self) -> soulshale_plugin::Result<Vec<WorldId>> {
        Ok(World::all()?.into_iter().map(|w| WorldId(w.0)).collect())
    }

    fn world_name(&self, world: WorldId) -> Option<String> {
        let mut name = None;
        let _ = World(world.raw()).info(|info| {
            // SAFETY: the host keeps the info strings valid during the callback.
            let (folder, dimension) =
                unsafe { (info.folder.to_str(), info.dimension.to_str().unwrap_or("")) };
            if let Some(folder) = folder {
                name = Some(world_display_name(folder, dimension));
            }
        });
        name
    }

    fn online_players(&self) -> soulshale_plugin::Result<Vec<OnlinePlayer>> {
        let mut out = Vec::new();
        for player in Player::online()? {
            let info = player.info()?;
            out.push(OnlinePlayer {
                uuid: PlayerId(player.uuid()),
                world: WorldId(info.world),
                game_mode: info.game_mode,
            });
        }
        Ok(out)
    }

    fn online_name(&self, player: PlayerId) -> Option<String> {
        Player::new(player.raw()).name().ok()
    }

    fn online_uuid_by_name(&self, name: &str) -> Option<PlayerId> {
        Player::find(name).ok().map(|p| PlayerId(p.uuid()))
    }

    fn online_names(&self) -> Vec<String> {
        Player::online()
            .map(|players| players.into_iter().filter_map(|p| p.name().ok()).collect())
            .unwrap_or_default()
    }

    fn has_permission(&self, player: PlayerId, node: &str) -> bool {
        Player::new(player.raw())
            .has_permission(node)
            .unwrap_or(false)
    }

    fn send(
        &self,
        player: PlayerId,
        text: Text,
        delivery: Delivery,
    ) -> soulshale_plugin::Result<()> {
        let player = Player::new(player.raw());
        match delivery {
            Delivery::Chat => player.send(text),
            Delivery::ActionBar => player.action_bar(text),
        }
    }

    fn bar(&self, op: BarOp) -> soulshale_plugin::Result<()> {
        match op {
            BarOp::Create { key, name } => {
                soulshale_plugin::raw::bossbars::create(&key, &name)?;
                let state = abi::bossbars::BossBarState {
                    size: soulshale_plugin::record_size::<abi::bossbars::BossBarState>(),
                    value: 1,
                    max: 1,
                    color: abi::bossbars::bossbar_color::GREEN,
                    style: abi::bossbars::bossbar_style::PROGRESS,
                    visible: 1,
                };
                soulshale_plugin::raw::bossbars::set(&key, &state)
            }
            BarOp::Rename { key, name } => soulshale_plugin::raw::bossbars::set_name(&key, &name),
            BarOp::Show { key, player, shown } => {
                soulshale_plugin::raw::bossbars::show(&key, player.raw(), shown)
            }
            BarOp::Remove { key } => soulshale_plugin::raw::bossbars::remove(&key),
        }
    }

    fn load_settings(&self, strict: bool) -> Result<Settings, String> {
        let dir = data_dir().map_err(|e| {
            format!(
                "locating plugin data directory: {}",
                e.message().unwrap_or("unknown error")
            )
        })?;
        let path = dir.join("config.toml");
        let text =
            fs::read_to_string(&path).map_err(|e| format!("reading {}: {e}", path.display()))?;
        match config::parse(&text, strict) {
            Ok(parsed) => {
                for warning in parsed.warnings {
                    self.log_warn(&warning);
                }
                Ok(parsed.settings)
            }
            Err(error) => Err(error),
        }
    }

    fn load_ignored(&self) -> HashSet<PlayerId> {
        let dir = match data_dir() {
            Ok(dir) => dir,
            Err(e) => {
                self.log_warn(&format!(
                    "locating plugin data directory: {}",
                    e.message().unwrap_or("unknown error")
                ));
                return HashSet::new();
            }
        };
        let path = dir.join("ignored.txt");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return HashSet::new(),
            Err(e) => {
                self.log_warn(&format!("reading {}: {e}", path.display()));
                return HashSet::new();
            }
        };
        let (set, warnings) = config::parse_ignored(&text);
        for warning in warnings {
            self.log_warn(&warning);
        }
        set
    }

    fn save_ignored(&self, ignored: &HashSet<PlayerId>) -> std::result::Result<(), String> {
        let dir = data_dir().map_err(|e| {
            format!(
                "locating plugin data directory: {}",
                e.message().unwrap_or("unknown error")
            )
        })?;
        config::save_ignored(&dir, ignored).map_err(|e| format!("writing ignored.txt: {e}"))
    }

    fn log_warn(&self, message: &str) {
        soulshale_plugin::raw::log(abi::log_level::WARN, message);
    }
}

#[cfg(test)]
mod tests {
    use super::world_display_name;

    #[test]
    fn default_dimensions_get_bukkit_world_names() {
        assert_eq!(world_display_name("world", "minecraft:overworld"), "world");
        assert_eq!(
            world_display_name("world", "minecraft:the_nether"),
            "world_nether"
        );
        assert_eq!(
            world_display_name("world", "minecraft:the_end"),
            "world_the_end"
        );
        assert_eq!(world_display_name("world", "pack:sky"), "world (pack:sky)");
    }
}

# soulshale-sleeper

A native [Soulshale](https://github.com/hthoene/soulshale) plugin that skips the night by
sleeping: configurable percentage, animated or delayed skip, optional per-world voting,
commands, permissions, and customizable messages.

This is an independent rewrite of [Sleeper](https://github.com/hraponssi/Sleeper) by
Hraponssi (a Paper/Folia/Spigot Java plugin) for Soulshale's native plugin API. It is not an
official Sleeper release and is not affiliated with its author. Version 1.0.1.

## What stayed the same

Behavior carried over from Sleeper; tested scope and remaining differences are recorded in
[`VERIFICATION.md`](VERIFICATION.md).

- Sleep-based skipping per world: required percentage of eligible players, `ceil` count
  rounding, 0-eligible treated as 1, ignored/creative/spectator players excluded.
- Skip behavior: animated advance by `skip_speed` toward `day_time`, non-animated 6-second
  delayed time set, weather clearing, day-start reset of sleepers and skip cooldown.
- Timing and notices: `night_time`, delayed sleep (`delay_sleep`, `delay_seconds`),
  action bar routing (`actionbar_messages`), persistent sleep info
  (`persistent_sleep_info`, `persistence_time`), `broadcast_sleep_info`.
- Voting per world: `vote_skip`, yes/no multipliers, percentage threshold, clickable vote
  menu, bossbar/actionbar vote counts, vote timeout, automatic night start,
  `start_without_sleep`, `block_beds_after_voting`.
- Commands and permissions: `/sleep` with `yes`, `no`, `votes`, `ignore`, `reload`,
  `debug`; nodes `sleeper.sleep`, `sleeper.vote`, `sleeper.ignore`, `sleeper.reload`,
  `sleeper.data`, with the original defaults (true for `sleep`/`vote`, op for the rest).
  Console can run `ignore` and `reload`; the other subcommands are player-only.
- Default messages, placeholder tokens (`%percent%`, `%count%`, `%percent_needed%`,
  `%count_needed%`, `%player%`, `%yes%`, `%no%`), and `&` color/format codes.

## What changed

- **Platform:** Rust plugin built against the Soulshale SDK (`soulshale-plugin`) instead of
  Java/Bukkit. Distributed as a `.soul` archive with native libraries for Linux
  x86_64/aarch64 (glibc 2.28), Windows x86_64, and macOS x86_64/aarch64.
- **Config:** `plugins/soulshale-sleeper/config.toml` instead of `config.yml`. Keys are
  snake_case (`SkipPercentage` → `skip_percentage`, etc.), messages live under
  `[messages]`, and every key is documented in the shipped defaults. Missing keys use
  defaults; wrong types and out-of-range values warn and fall back at startup. `/sleep
  reload` rejects an invalid file and keeps the old settings.
- **Formatting:** `format = "legacy"` (`&` codes) or `format = "native"` (Soulshale native
  markup subset such as `<gold>`, `<#rrggbb>`, `<bold>`) replaces `FormattingType`.
  MiniMessage is not supported; legacy codes are converted to native markup.
- **Ignored players persist** across restarts in `plugins/soulshale-sleeper/ignored.txt`.
  The Java plugin kept them in memory only.
- **Removed integrations and network calls:** GSit bed-sleep integration (and config key
  `GSitPoseToSleep`), Essentials AFK ignoring (and `IgnoreAFKPlayers`), bStats metrics, the
  Spigot update checker and `CheckForUpdates`.
- **Removed parent permission:** `sleeper.*` is not registered; grant the individual
  nodes.
- **Behavior edge cases** fixed during the rewrite: votes and skips cannot overlap or
  restart each other; ineligible players cannot vote and lose their vote when ignored or
  switching to creative/spectator; ignored bed use is silent; active vote state is cleared
  on reload/disable and is not persisted; malformed reloads are atomic; world state follows
  world handles rather than names.
- World state and commands live in one serialized model with no per-tick background work
  beyond the plugin's tick hook; idle ticks make no host calls.

See [`VERIFICATION.md`](VERIFICATION.md) for the checks and in-server scenarios that were
run, plus known unverified limits (GUI click/bossbar rendering, other build targets,
side-by-side Paper parity).

## Install

1. Download `soulshale-sleeper-<version>.soul` from this repository's Releases.
2. Place it in the server's `plugins/` directory.
3. Start or restart Soulshale. The plugin creates
   `plugins/soulshale-sleeper/config.toml` with defaults.
4. Edit the config (all keys are documented there), then run `/sleep reload` or restart.

## Configuration

The shipped [`config.toml`](config.toml) is the full reference. Main settings:

| Key | Default | Purpose |
| --- | --- | --- |
| `format` | `"legacy"` | `legacy` (`&` codes) or `native` markup |
| `skip_percentage` | `25` | Eligible players needed to skip (0–100) |
| `use_animation` | `true` | Animate time advance instead of delayed jump |
| `skip_speed` | `100` | Ticks added per tick during animation |
| `delay_sleep` / `delay_seconds` | `false` / `4` | Wait before counting a player in bed |
| `day_time` / `night_time` | `0` / `12542` | Skip target and night start (0 is 06:00) |
| `broadcast_sleep_info` | `false` | Send sleep info to the whole world |
| `actionbar_messages` | `false` | Send gameplay notices on the action bar |
| `persistent_sleep_info` / `persistence_time` | `false` / `30` | Resend latest sleep info while on action bar |
| `vote_skip` | `false` | Enable per-world voting |
| `yes_multiplier` / `no_multiplier` | `1` / `1` | Weight of yes/no votes |
| `skip_vote_percent` | `50` | Net vote percentage required to skip |
| `bossbar_vote_count` / `actionbar_vote_count` | `true` / `false` | Vote count displays |
| `automatic_start` | `false` | Start a vote at night automatically |
| `start_without_sleep` | `false` | Let `/sleep yes\|no` start a vote |
| `limited_vote_time` / `max_vote_time` | `false` / `60` | Vote timeout |
| `block_beds_after_voting` | `false` | Cancel beds for players who voted |

## Commands and permissions

| Command | Permission | Default |
| --- | --- | --- |
| `/sleep` (help; requires `sleeper.sleep`) | `sleeper.sleep` | everyone |
| `/sleep yes`, `/sleep no`, `/sleep votes` | `sleeper.vote` | everyone |
| `/sleep ignore [player] [true\|false]` | `sleeper.ignore` | op |
| `/sleep reload` | `sleeper.reload` | op |
| `/sleep debug` | `sleeper.data` | op |

## Build

Requires Rust 1.99.0.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

Pushing a `v<version>` tag runs `.github/workflows/release.yml`, which checks the crate,
builds all five targets, packages `plugin.toml`, `LICENSE`, `NOTICE`, and the native
libraries into `soulshale-sleeper-<version>.soul`, and publishes the release with
`SHA256SUMS`. The tag must match the version in `plugin.toml`.

## License

GNU General Public License v3.0 (version 3 only, `GPL-3.0-only`), same as the original
Sleeper plugin by Hraponssi. Contributions are licensed under the same terms. See
[`LICENSE`](LICENSE) and [`NOTICE`](NOTICE).

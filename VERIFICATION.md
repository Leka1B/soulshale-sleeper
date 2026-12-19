# Verification record: soulshale-sleeper 2.0.0

Date: 2026-12-19

Status: basic functionality was confirmed in game on a live server (Docker server with loadbot clients): bed-based skipping (animated, non-animated and delayed), world tracking, commands/permissions/reload/persistence, vote menus and vote passing were exercised. Voting was not checked by a human through the real GUI; see the limits below.

## Environment

- Windows 11 x64, Rust 1.99.0 (rustfmt, clippy), MSVC linker for Windows release build, Zig 0.14.1 wrapper for Linux cross link.
- Docker 29.9.2 (Linux engine), image `thoenehannes/soulshale:0.1.0-beta.34-mc26.4` (Soulshale 0.1.0-beta.34, Minecraft 26.4, commit 1f4a9ef).
- `loadbot` built from `C:/projects/_ref/soulshale` at the same commit, used as a headless client. Server run with `SOULSHALE_PROFILE=vanilla`, `SOULSHALE_ONLINE_MODE=false` (offline test names), `SOULSHALE_UPDATES__CHECK=false`, port 25566.

## Static checks

All run after the last source edit:

- `cargo fmt --check`: passed.
- `cargo clippy --locked --all-targets -- -D warnings`: passed.
- `cargo test --locked`: 62 passed, 0 failed.
- `cargo deny --locked --all-features check` (cargo-deny 0.22.3): passed, no advisories, bans, licence or source violations.
- `cargo build --release --locked` (Windows): passed, `soulshale_sleeper.dll` (660480 bytes).
- `cargo build --release --locked --target x86_64-unknown-linux-gnu` (Zig linker): passed, `libsoulshale_sleeper.so` (774720 bytes).

Release builds print linker_messages warnings (MSVC non-UTF-8 output and Zig's ignored deprecated linker optimization setting). They are linker noise under default `RUSTFLAGS`; clippy with `-D warnings` is clean.

## Review fixes covered by unit tests

- Root `/sleep` literal requires `sleeper.sleep`, matching the Java `plugin.yml` command permission and the registered permission default (`true` for players).
- Console `/sleep yes`, `/sleep no`, `/sleep votes`, and `/sleep debug` return the configured only-players message; `/sleep ignore <target>` and `/sleep reload` remain console-capable.
- `/sleep yes`, `/sleep no`, and `/sleep votes` use gameplay routing (action bar when `actionbar_messages = true`, otherwise chat), matching Java `MessageHandler.sendMessage`. Command replies, debug output, reload/ignore replies, and vote menus stay in chat.
- Ignored-player join notices substitute `%player%` along with the sleep counts and percentages.
- Reload clears the automatic-vote night marker when automatic voting or voting is disabled; an active vote ends and its bossbar is removed when voting is disabled.
- An active or recently completed skip blocks starting or deciding a vote; voting while a skip is running cannot restart the skip.
- Ignored players entering a bed stay silent; bed use during an active vote still applies `block_beds_after_voting`.
- Vote menus send the title and both clickable buttons once per player.
- Completion filtering checks `sleeper.ignore`, and completion lists are filtered by sender permissions.
- Legacy format converts `&` codes into native markup parsed by the host text parser rather than raw plain text.
- World display names distinguish default dimensions (`world`, `world_nether`, `world_the_end`) while world state remains keyed by `WorldHandle` with generation.

## Native scenarios run in Docker

Final package assembled from the latest Linux release library, `plugin.toml`, `LICENSE`, and `NOTICE`:

- Archive: `soulshale-sleeper-2.0.0.soul`, 702192 bytes, SHA-256 `b9c7de6699446f07a188c39aa94f46dc0a3d1128f800c04234ebc6fca17e4e94`, zip integrity check passed.
- Installed at `dockerrun/plugins/soulshale-sleeper-2.0.0.soul`; server logs show `Loading plugin soulshale-sleeper 2.0.0`, `Enabled plugin soulshale-sleeper 2.0.0`, and `Disabling plugin soulshale-sleeper` on stop.

All scenarios used a flat world area built with `fill -3 99 -3 3 99 3 minecraft:stone`, a red bed at (2, 100, 0) with head at (2, 100, 1), `advance_time false`, and `advance_weather false`.

1. Default bed skip, animated, single bot:
   - Messages: `Sleep > 100% (1) out of a minimum of 25% sleeping.` and `Sleep > At least 25% of online users sleeping (1), skipping the night.`
   - Time samples moved 15700, 17100, 18500, 19900, 21300, 22700, then reached 0. Vanilla `NIGHT_SKIP` was cancelled; `/time set 18000` still worked.
   - `/sleep debug` after arrival showed `Sleeping per world: world - 0`, `Latest 'online' player count per world: world - 1`, `Skipping: []`, `Ignored player count: 0`.
   - `/sleep` help listed `yes, no, votes, ignore, reload` for the operator.
   - Weather clearing is implemented with `World::set_weather(abi::worlds::weather::CLEAR, -1)`; SDK bridge source confirms negative duration maps to clearing weather, but a headless client does not expose a weather query, so this was verified by code inspection and unit fake-host assertions, not by an in-game query.

2. Non-animated skip and world changes (`use_animation = false`, `skip_percentage = 100`):
   - At time 13000, bed enter left time at 13000 at t+1s and t+5s, then time became 0 after the 120-tick delay plus cleanup. `/sleep debug` after the skip showed empty `Skipping`.
   - `execute in minecraft:the_nether run tp` moved the player; `/sleep debug` then showed `world_nether - 0` and `world_nether - 1`. Returning to `minecraft:overworld` showed `world - 0` and `world - 1`, confirming world-change tracking and distinct debug names.
   - Daytime bed use at time 6000 produced no Sleeper sleep or count messages.

3. Delayed sleep (`delay_sleep = true`, `delay_seconds = 1`, `use_animation = false`, `skip_percentage = 100`):
   - No count or skip at t+0.6s; count and skip messages arrived after the delay; time was 13000 at t+0.6s and 0 at t+6.8s.

4. Voting and automatic timeout (two bots, voting enabled, `skip_percentage = 100`, `skip_vote_percent = 100`, actionbar and bossbar vote counts enabled). Vote commands and passing were driven by bots; a human has not checked voting through the GUI vote buttons:
   - Both bots received the vote menu once, with click JSON `{"click_event":{"action":"run_command","command":"/sleep yes"},...}` and the matching `/sleep no` button.
   - One vote did not pass 100%; the second vote passed, sent `The vote has decided to skip the night!`, skipped time to 0, and `/sleep votes` reported 0/0 afterward.
   - With `automatic_start = true`, `start_without_sleep = true`, `limited_vote_time = true`, `max_vote_time = 1`, the automatic vote timed out with the timeout message and did not restart on the same night.
   - A player who had voted yes then used a bed with `block_beds_after_voting = true`; the bed was cancelled and the player received `You have already voted yes.`.

5. Click event wire check:
   - `HAS_CLICK_EVENT True`; the menu captured the modern `click_event` / `action: run_command` JSON with `/sleep yes` and `/sleep no`. Voting through the command path reached `Votes: Yes: 2 No: 0` and `Sleep > The vote has decided to skip the night!`.

6. Commands, permissions, reload, and persistence (`scenario_c` and `scenario_c2`):
   - Non-op `/sleep` showed help with only `yes, no, votes`.
   - Non-op `/sleep ignore`, `/sleep reload`, and `/sleep debug` were denied with `You don't have permission for that.`
   - Op help listed `ignore, reload`; `/sleep ignore` on self sent the ignored message and wrote the bot UUID to `plugins/soulshale-sleeper/ignored.txt`.
   - Malformed config and out-of-range `skip_percentage = 200` reloads returned failure messages and kept old settings; valid reload returned `Sleep config reloaded.`.
   - With voting enabled, actionbar vote counts enabled, and an active vote open, the server was stopped and restarted. `ignored.txt` survived, the rejoining bot received `Sleep > You are still being ignored for sleep calculations!`, and `/sleep votes` reported 0/0, confirming active vote state is not persisted.

7. Hot reload with two players online (`plugins.development = true`), console `soulshale plugin reload soulshale-sleeper`:
   - Server log: `Reloaded plugin soulshale-sleeper 2.0.0 (SHA-256 55e569717087fb0c43ca4eb5f36a917b536a56318bbe5590400cc612bf034870)`.
   - No `.crashed` marker was created; `/sleep debug` after reload rebuilt presence (`Latest 'online' player count per world: world - 2`), showed ephemeral vote/skip state cleared, and bed use after reload started a new vote normally.
   - `plugins.development` was restored to its commented default after the test.

8. Persistent sleep info (`actionbar_messages = true`, `persistent_sleep_info = true`, `persistence_time = 2`, `broadcast_sleep_info = false`, two bots):
   - The sleeper received `Sleep > 50% (1) out of a minimum of 100% sleeping.` as an actionbar notice twice (initial and one-second resend) and no further resends after the two-second expiry; the non-sleeping bot received none.

## Resource and model checks

- Test-only thread-local counting allocator (`src/alloc_probe.rs`) confirmed 0 heap allocations in steady-state ticks with a quiet fake host:
  - idle `tick` (no periodic state),
  - animated skip tick (no completion on that tick),
  - active vote tick (no threshold completion or due actionbar).
- Tick scratch vectors (`tick_worlds`, `tick_votes`) are reused through the model to avoid per-tick world/vote `Vec` allocation when active.
- State sizes measured on the Windows x64 test target: `WorldState` 232 bytes (budget 256), `Vote` 152 bytes (budget 160), `LatestSleep` 40 bytes, `SkipRun` 24 bytes, `Presence` 12 bytes, `Model` 1032 bytes. Enforced by unit test `world_state_fits_budget`.
- Removed `bar_title` caching from `Vote` and boxed `LatestSleep` to meet the per-world budget and avoid per-vote title string copies.
- No network calls, bStats, update checker, GSit, or Essentials integration exist in the crate; no background tasks or gameplay schedulers are used. Idle ticks return before any world or player host call.

## Not run / known limits

- Real GUI Minecraft client visual checks: actual mouse click on the Yes/No chat buttons, bossbar rendering, title display, and weather query in game. Click event wire JSON and command execution were verified through loadbot plus unit tests; bossbar and weather behavior are covered by unit fake-host tests and SDK source inspection.
- Native two-world bossbar isolation, world unload/reload, disconnect during pending sleep/delay, respawn, and bed-leave recovery were not all driven through Docker scenarios; they are covered by model tests with the fake host.
- The other three release targets (`aarch64-unknown-linux-gnu`, `x86_64-apple-darwin`, `aarch64-apple-darwin`) and the GitHub release workflow's `package`/`publish` jobs were not executed locally. Only Linux x86_64 and Windows x86_64 were built and packaged here; the repo-local workflow defines all five targets and requires all five before publishing.
- Voting was not checked by a human in game: the vote menu buttons were not clicked with a real GUI client, and no manual two-player vote was run. Bot-driven voting (command path), the vote menu click JSON and the timeout behavior are covered above.
- Side-by-side Paper/Java parity was not run because no Paper server or GUI client was available. Intentional behavior differences follow the rewrite plan and README/config documentation.
- RSS per world/player count was not measured; only allocation counts and struct sizes above were measured.

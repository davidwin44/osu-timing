# osu! Timing

Review osu!standard replays to see your tap timing and calibrate your universal audio offset across songs.

## Automatically analyze finished plays

1. Open **OsuTiming.exe** on Windows 10 or 11 (64-bit) with **Auto-detect finished plays** checked.
2. Leave the app open while you play osu!standard. When osu! saves a completed play, the app updates the timing chart and adds eligible song measurements to the calibration.
3. The app finds your osu!stable folder from the running game, wherever it is installed, and remembers it. To use another install, open **Watch settings → Choose folder** and select the osu! data folder. You can also enter your osu! username to filter out other players’ recently saved replays.

The app watches osu!stable’s `Data/r` directory. The game needs to save replay data for a play to appear automatically. Stable can omit plays outside its local leaderboard. [Stable replay storage](https://osu.ppy.sh/wiki/en/Gameplay/Replay#local-solo) · [Stable replay retention](https://github.com/ppy/osu-stable-issues/issues/833)

## Open a saved replay manually

1. Export the finished score as an `.osr` by pressing **F2** on the osu!stable results screen.
2. Choose or drop the replay into **OsuTiming.exe**. If the app cannot find the beatmap, choose the exact `.osu` difficulty you played.
3. Read **Tap timing** and **Universal offset**. The replay counts toward calibration when it meets the sample requirements.

## Calibrate the universal offset

Play at least three different songs with the same audio setup, the same global offset, and maps with a local offset of 0 ms. For stable, use normal-speed plays. The app keeps the latest qualifying play per beatmap set and saves a separate calibration history for each player.

With **Auto-apply universal offset** on, the app reads the current offset from your osu!stable settings. After three qualifying detected songs agree, it queues the adjustment. Leave osu! Timing open and close osu!stable to save the new setting for your next launch. The app checks that your saved offset and audio device still match the ones used for calibration. Auto-apply uses detected plays by your saved osu! username or the username in Watch settings, with zero local and online offsets in `osu!.db`.

For manual calibration, turn off **Auto-apply universal offset** and use the recommendation under **Universal offset**. Enter the current global offset in the app for an absolute target. Select **Start new calibration** after you change the offset or your audio setup. [Stable universal offset](https://osu.ppy.sh/wiki/en/Offset/Universal_offset) · [Stable configuration format](https://osu.ppy.sh/wiki/en/Client/Program_files/User_configuration_file)

Timing uses unambiguous circle presses. A song qualifies when the app matches at least 35 circles and at least a third of its circles. Each song has equal weight, and the app withholds a suggestion when timing differs across songs. Each adjustment is limited to 15 ms.

## Live dashboard

While osu!stable is running, the **Live** card shows each hit as you play: a hit-error bar with your 300, 100 and 50 windows for the current map and mods, the average of your last 30 hits, and the play's unstable rate, mean and median error, early/late split, combo and accuracy. After a play it keeps the results until you start another map, and it compares the play with your calibration songs.

The app reads this from osu!stable's memory, the way stream overlays such as tosu do. It only reads: it never writes to the game or sends input. It finds byte patterns in the game's code and follows fixed pointer offsets from there, so an osu! update can move them; the card then says the live data was not found until the patterns are updated in `src/live.rt`. osu!'s rules forbid third-party programs that give an advantage. This display is not an official osu! feature, and its use is at your own risk. [osu! rules](https://osu.ppy.sh/wiki/en/Rules)

### Live pp

While you play, the Live card also shows the pp of the play so far, what it would be with a full combo at your current accuracy, and SS pp for the map and mods. A graph traces pp through the play, and each drop is listed with the reason: a miss and the combo it broke, a slider break (combo lost without a miss), a 100 or 50, combo staying below full combo (pp treats lost combo as likely slider breaks), or an easier section. In song select it shows the selected map's stars and SS pp. The map comes from your osu!.db and Songs folder.

The difficulty and pp calculation in `src/curve.rt`, `src/ppmap.rt`, `src/ppdiff.rt` and `src/ppperf.rt` follows the osu! pp rework deployed on 2026-07-03, including the new reading skill. It is a Rattle port of [rosu-pp](https://github.com/MaxOhn/rosu-pp)'s `pp-update` branch with [PR #80](https://github.com/MaxOhn/rosu-pp/pull/80), and of the slider curves of [rosu-map](https://github.com/MaxOhn/rosu-map). Over 400 maps and 262,400 comparisons across mod combinations, partial plays, accuracies, combos and score totals, the port agreed with that rosu-pp code to within 1e-13 relative. During a play the app also reads the in-game score, which osu! uses to estimate slider breaks on stable plays, so pp matches the website more closely than a combo-only estimate.

## Build the Windows app

Use the x64 Rust MSVC toolchain and Visual Studio Build Tools with the Windows SDK.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\build-windows.ps1
```

The portable executable is `.build/windows/OsuTiming.exe`. It runs as a standard user using the Microsoft Edge WebView2 runtime. The app is a Tauri shell around the Rattle backend in `src/`. The `.rt` modules are written in Rattle's Rust dialect, so Rust's Windows compiler builds them into the app unchanged, while the Rattle compiler builds the same files for the x86-64 Linux command line. `desktop/src/main.rs` only connects them to the web interface in `desktop/ui/`. Two Windows-only pieces stay outside Rattle: `desktop/src/windows_config.rs` checks whether osu!stable is running and replaces its settings file for auto-apply, and `desktop/src/windows_memory.rs` opens the game with read-only access and copies bytes for the live dashboard. The pattern scan, pointer chains and live statistics are in `src/live.rt`.

## Rattle command line

The command line runs in WSL or x86-64 Linux and needs nothing besides the Rattle build.

```sh
.build/osu-timing analyze 'play.osr' ['map.osu'] [--library '/mnt/c/Users/you/AppData/Local/osu!'] [--json]
.build/osu-timing watch '/mnt/c/Users/you/AppData/Local/osu!' [--player NAME]
```

Without a beatmap argument, it looks the replay's MD5 up in `osu!.db`, then searches the `Songs` folder (or the folder named by `BeatmapDirectory` in `osu!.<user>.cfg`) and the replay's own folder. `watch` prints each finished play saved to `Data/r`. Use the desktop app for multi-song calibration.

## Build and test the Rattle command line

The backend is in `src/`: replay reading and LZMA decompression, MD5, `osu!.db`, beatmap parsing, tap matching, calibration, saved history and settings, and replay folder polling. Rattle targets x86-64 Linux. Use the research-preview toolchain and its standard library; the `rattle-run` wrapper is in the pinned community distribution. [Rattle build documentation](https://github.com/anthropics/rattle/blob/3237c1496/rattle/README.md) · [Pinned community toolchain](https://github.com/mikamika06/rattleup/releases/tag/rattle-3237c1496)

```sh
./build-rattle.sh
bash tests/run.sh
```

This builds in Rattle's Rust dialect without formal proofs. `tests/run.sh` compares the command line's output for the replays in `tests/fixtures` with `tests/expected`, and builds small fake osu!stable folders to test `osu!.db` lookup and replay detection. `cargo test --manifest-path desktop/Cargo.toml` runs unit tests of the same modules on Windows.

## Credits

The pp calculation is ported from rosu-pp (MIT License, Copyright (c) 2021 Max) and rosu-map (MIT License, Copyright (c) 2024 MaxOhn). Their licenses are in `licenses/`. The live memory patterns follow those maintained by the [tosu](https://github.com/tosuapp/tosu) project.

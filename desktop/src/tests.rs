//! Unit tests for the shared Rattle modules, built with Rust's compiler.
//! `tests/run.sh` covers the same modules end to end through the Rattle build.

use crate::calibration::{self, Advice};
use crate::history::History;
use crate::{lzma, md5, osudb, replay};

const REAL_REPLAY: &[u8] = include_bytes!("../../tests/fixtures/real.osr");
const REAL_MAP: &[u8] = include_bytes!("../../tests/fixtures/real.osu");

#[test]
fn md5_matches_known_digests() {
    assert_eq!(md5::hex_digest(b""), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(md5::hex_digest(b"The quick brown fox jumps over the lazy dog"), "9e107d9d372bb6826bd81d3542a419d6");
    let long = vec![b'a'; 1000];
    assert_eq!(md5::hex_digest(&long), "cabe45dcc9ae5b66ba86600cca6b8ba8");
}

#[test]
fn real_replay_decodes_and_matches_its_map() {
    let replay = replay::parse(REAL_REPLAY).unwrap();
    assert_eq!(md5::hex_digest(REAL_MAP), replay.hash);
    let frames = replay.frames().unwrap();
    assert_eq!(frames.len(), 83981);
    assert!(frames.split(',').next().unwrap().contains('|'));
    let mods = replay.mods().unwrap();
    assert_eq!(mods.rate, 1.5);
    assert!(mods.hard_rock);
}

#[test]
fn lzma_rejects_damaged_data() {
    let replay = replay::parse(REAL_REPLAY).unwrap();
    let start = REAL_REPLAY.windows(5).position(|window| window == [0x5d, 0, 0, 0x20, 0]).unwrap();
    let compressed = &REAL_REPLAY[start..];
    assert!(lzma::decompress(&compressed[..compressed.len() / 2], 1 << 20).is_err());
    assert!(lzma::decompress(compressed, 1000).is_err());
    assert!(replay.frames().is_ok());
}

#[test]
fn lazer_replays_are_rejected() {
    let mut data = REAL_REPLAY.to_vec();
    data[1..5].copy_from_slice(&30_000_019_u32.to_le_bytes());
    let error = replay::parse(&data).err().unwrap();
    assert!(error.contains("lazer"));
}

#[test]
fn osu_db_layout_errors_are_detected() {
    assert!(osudb::parse(&[0; 8]).is_err());
}

#[test]
fn history_replaces_songs_and_keeps_players_separate() {
    let mut history = History::default();
    assert!(history.record("Player", "set:1", 1, -8.0));
    assert!(history.record("player", "set:1", 2, -12.0));
    assert!(!history.record("Player", "set:1", 1, -25.0));
    assert!(history.record("Other", "set:1", 4, 5.0));
    assert_eq!(history.medians("PLAYER"), [-12.0]);
    assert_eq!(history.medians("Other"), [5.0]);
    history.reset("Player", 6);
    assert!(history.medians("Player").is_empty());
    assert!(!history.record("Player", "set:1", 5, -8.0));
    assert!(history.record("Player", "set:1", 7, 0.5));

    let restored = History::parse(&history.to_text()).unwrap();
    assert_eq!(restored.medians("player"), [0.5]);
    assert_eq!(restored.medians("other"), [5.0]);
    assert!(!History::parse("osu-timing calibration 1\nsong\t1\t2\tx\n").is_some());
    assert!(History::parse("something else").is_none());
}

#[test]
fn suggestions_require_agreement() {
    assert!(matches!(calibration::recommend(&[-12.0, -10.0], None), Advice::Collecting));
    assert!(matches!(calibration::recommend(&[-12.0, 12.0, -11.0], None), Advice::Mixed));
    assert!(matches!(calibration::recommend(&[-1.0, 2.0, 1.0], None), Advice::Centered));
    assert!(matches!(
        calibration::recommend(&[-10.0, -12.0, -14.0], Some(5)),
        Advice::Adjust { delta: 12, target: Some(17), .. }
    ));
    assert!(matches!(
        calibration::recommend(&[30.0, 32.0, 40.0], None),
        Advice::Adjust { delta: -15, target: None, .. }
    ));
}

#[test]
fn editing_the_global_offset_preserves_other_setting_bytes() {
    use crate::auto_apply::Config;

    let before = b"\xef\xbb\xbfUsername = Player\r\n  Offset = -5  \r\nVolumeMusic = 40\r\nLabel = \xe9\r\n";
    let config = Config::parse(before.to_vec()).unwrap();
    assert_eq!(config.offset, -5);
    assert_eq!(config.with_offset(7), b"\xef\xbb\xbfUsername = Player\r\n  Offset = 7  \r\nVolumeMusic = 40\r\nLabel = \xe9\r\n");

    let default = Config::parse(b"Username=Player\r\nVolume=80".to_vec()).unwrap();
    assert_eq!(default.offset, 0);
    assert_eq!(default.with_offset(12), b"Username=Player\r\nVolume=80\r\nOffset = 12\r\n");
    assert!(Config::parse(b"Offset=10\nOffset=20\n".to_vec()).is_err());
    assert!(Config::parse(b"Offset=unexpected\n".to_vec()).is_err());
}

#[cfg(windows)]
#[test]
fn windows_replacement_waits_for_the_game_and_checks_for_changes() {
    use crate::auto_apply::WriteResult;
    use crate::windows_config::replace_checked;
    use std::fs;

    let directory = std::env::temp_dir().join(format!("osu-timing-config-test-{}-{}", std::process::id(), replay::now_ticks()));
    fs::create_dir(&directory).unwrap();
    let path = directory.join("osu!.Fixture.cfg");
    let before = b"Username=Player\nOffset=5\nVolume=80\n";
    let after = b"Username=Player\nOffset=17\nVolume=80\n";
    fs::write(&path, before).unwrap();

    assert!(matches!(replace_checked(&path, before, after, || Ok(true)), Ok(WriteResult::Retry)));
    assert!(matches!(replace_checked(&path, b"old config", after, || Ok(false)), Ok(WriteResult::Retry)));
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(matches!(replace_checked(&path, before, after, || Ok(false)), Ok(WriteResult::Written)));
    assert_eq!(fs::read(&path).unwrap(), after);

    fs::remove_file(path).unwrap();
    fs::remove_dir(directory).unwrap();
}

/// A fake 32-bit process: one code region holding the four patterns, and a
/// heap with the objects their pointer chains lead to.
struct FakeGame {
    code: (u32, Vec<u8>),
    heap: (u32, Vec<u8>),
}

impl crate::live::Memory for FakeGame {
    fn regions(&mut self, code_only: bool) -> Vec<(u32, u32)> {
        let mut regions = vec![(self.code.0, self.code.1.len() as u32)];
        if !code_only {
            regions.push((self.heap.0, self.heap.1.len() as u32));
        }
        regions
    }
    fn read(&mut self, address: u32, buffer: &mut [u8]) -> bool {
        for (start, bytes) in [&self.code, &self.heap] {
            if address >= *start && (address - start) as usize + buffer.len() <= bytes.len() {
                let offset = (address - start) as usize;
                buffer.copy_from_slice(&bytes[offset..offset + buffer.len()]);
                return true;
            }
        }
        false
    }
}

impl FakeGame {
    const CODE: u32 = 0x0100_0000;
    const HEAP: u32 = 0x0200_0000;

    fn put(&mut self, address: u32, bytes: &[u8]) {
        let (start, data) = if address >= Self::HEAP { (Self::HEAP, &mut self.heap.1) } else { (Self::CODE, &mut self.code.1) };
        let offset = (address - start) as usize;
        data[offset..offset + bytes.len()].copy_from_slice(bytes);
    }
    fn u32(&mut self, address: u32, value: u32) {
        self.put(address, &value.to_le_bytes());
    }
    fn string(&mut self, address: u32, text: &str) {
        let units: Vec<u8> = text.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
        self.u32(address + 4, text.encode_utf16().count() as u32);
        self.put(address + 8, &units);
    }

    /// Status 2 (playing) on a map with OD 8, hit errors as given.
    fn new(errors: &[i32]) -> Self {
        let mut game = FakeGame { code: (Self::CODE, vec![0x90; 0x2000]), heap: (Self::HEAP, vec![0; 0x10000]) };
        let (code, heap) = (Self::CODE, Self::HEAP);
        // Patterns, with the static field addresses the chains read before them.
        game.put(code + 0x100, &[0xF8, 0x01, 0x74, 0x04, 0x83, 0x65]); // base
        game.put(code + 0x200, &[0x48, 0x83, 0xF8, 0x04, 0x73, 0x1E]); // status
        game.put(code + 0x300, &[0x5E, 0x5F, 0x5D, 0xC3, 0xA1, 0, 0, 0, 0, 0x89, 0x00, 0x04]); // play time
        game.put(code + 0x400, &[0x7D, 0x15, 0xA1, 0, 0, 0, 0, 0x85, 0xC0]); // rulesets
        game.u32(code + 0x200 - 4, heap + 0x10); // status field address
        game.u32(heap + 0x10, 2);
        game.u32(code + 0x300 + 5, heap + 0x20); // play time field address
        game.u32(heap + 0x20, 12_345);
        game.u32(code + 0x100 - 0xC, heap + 0x30); // beatmap holder
        game.u32(heap + 0x30, heap + 0x100);
        let map = heap + 0x100;
        game.put(map + 0x38, &8.0_f32.to_le_bytes());
        for (field, text, at) in [(0x6C, "0123456789abcdef0123456789abcdef", 0x1000), (0x18, "Artist", 0x1100), (0x24, "Title", 0x1200), (0xAC, "Hard", 0x1300)] {
            game.u32(map + field, heap + at);
            game.string(heap + at, text);
        }
        game.u32(code + 0x400 - 0xB, heap + 0x40); // rulesets holder
        game.u32(heap + 0x40 + 4, heap + 0x200); // ruleset
        game.u32(heap + 0x200 + 0x64, heap + 0x300); // gameplay
        game.u32(heap + 0x300 + 0x38, heap + 0x400); // score
        game.u32(heap + 0x300 + 0x48, heap + 0x500); // accuracy holder
        game.put(heap + 0x500 + 0xC, &98.5_f64.to_le_bytes());
        let score = heap + 0x400;
        game.u32(score + 0x1C, heap + 0x600); // mods, stored XOR-encoded
        game.u32(heap + 0x600 + 0x8, 0x1234);
        game.u32(heap + 0x600 + 0xC, 0x1234 ^ 16); // Hard Rock
        game.u32(score + 0x28, heap + 0x1400);
        game.string(heap + 0x1400, "Player");
        for (offset, value) in [(0x8A, 40_u16), (0x88, 2), (0x8C, 0), (0x92, 1), (0x94, 12), (0x68, 30)] {
            game.put(score + offset, &value.to_le_bytes());
        }
        game.u32(score + 0x78, 123_456); // score v1
        game.u32(score + 0x38, heap + 0x700); // List<int>
        game.set_errors(errors);
        game
    }
    fn set_errors(&mut self, errors: &[i32]) {
        let heap = Self::HEAP;
        self.u32(heap + 0x700 + 4, heap + 0x800);
        self.u32(heap + 0x700 + 0xC, errors.len() as u32);
        for (index, error) in errors.iter().enumerate() {
            self.put(heap + 0x800 + 8 + index as u32 * 4, &error.to_le_bytes());
        }
    }
}

#[test]
fn live_reader_follows_the_game_pointers() {
    use crate::live;
    let mut game = FakeGame::new(&[-10, 4, 6]);
    let addresses = live::scan(&mut game).expect("patterns are found");
    let snapshot = live::read(&mut game, &addresses, None).unwrap();
    assert_eq!((snapshot.status, snapshot.play_time), (2, 12_345));
    let map = snapshot.beatmap.unwrap();
    assert_eq!((map.title.as_str(), map.difficulty.as_str(), map.od), ("Title", "Hard", 8.0));
    let play = snapshot.play.unwrap();
    assert_eq!(play.errors, [-10, 4, 6]);
    assert_eq!(play.counts, [40, 2, 0, 1]);
    assert_eq!(play.score, 123_456);
    assert_eq!((play.combo, play.max_combo, play.mods, play.accuracy), (12, 30, 16, 98.5));
    assert_eq!(play.player, "Player");
    // Hard Rock raises OD 8 to 10: 300s within 20 ms.
    assert_eq!(live::hit_windows(map.od, play.mods)[0], 20.0);
}

#[test]
fn live_session_sends_changes_and_resets_on_retry() {
    use crate::live::Session;
    let mut game = FakeGame::new(&[-10, 4, 6]);
    let mut session = Session::default();
    let first = session.poll(&mut game).unwrap();
    assert!(first.contains("\"state\":\"playing\"") && first.contains("\"hits\":3"));
    assert!(session.ready());
    assert!(session.poll(&mut game).is_none(), "an unchanged game sends nothing");

    game.set_errors(&[-10, 4, 6, 2]);
    assert!(session.poll(&mut game).unwrap().contains("\"hits\":4"));

    game.set_errors(&[8]); // A retry starts a new list.
    let retry = session.poll(&mut game).unwrap();
    assert!(retry.contains("\"hits\":1") && retry.contains("\"recent\":[8]"), "{retry}");

    game.u32(FakeGame::HEAP + 0x10, crate::live::STATUS_RESULTS as u32);
    let results = session.poll(&mut game).unwrap();
    assert!(results.contains("\"state\":\"results\"") && results.contains("\"hits\":1"), "the play stays on the results screen");
}

#[test]
fn pp_tracker_explains_drops() {
    use crate::pp::Tracker;
    use crate::ppperf::Hits;

    let map = std::str::from_utf8(REAL_MAP).unwrap();
    let mut tracker = Tracker::default();
    assert!(tracker.wants("abc"));
    tracker.provide("abc", Some(map));
    assert!(!tracker.wants("abc"));
    tracker.start(0);
    let hit = |n300, n100, misses| Hits { n300, n100, n50: 0, misses };

    assert!(tracker.update(1000, hit(20, 0, 0), 40, 40, None));
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert!(tracker.update(2000, hit(30, 0, 0), 60, 60, None));
    let clean = tracker.json();
    assert!(clean.contains("\"drops\":[]"), "{clean}");

    // A miss always recalculates and is explained as a miss.
    assert!(tracker.update(2100, hit(30, 0, 1), 0, 60, None));
    let after_miss = tracker.json();
    assert!(after_miss.contains("\"reason\":\"Miss\"") && after_miss.contains("60× combo"), "{after_miss}");

    // Losing combo without a miss is a slider break.
    tracker.update(3000, hit(36, 0, 1), 12, 60, None);
    tracker.update(3100, hit(36, 0, 1), 0, 60, None);
    let json = tracker.json();
    assert!(json.contains("\"stars\":") && json.contains("\"fc\":") && json.contains("\"graph\":[["), "{json}");

    // A map that cannot be found is reported once instead of retried.
    let mut missing = Tracker::default();
    missing.provide("def", None);
    assert!(!missing.wants("def"));
    assert!(missing.json().contains("\"found\":false"));
}

#[test]
fn max_possible_pp_falls_with_mistakes_and_meets_pp_at_the_end() {
    use crate::pp::Tracker;
    use crate::ppperf::Hits;

    let map = std::str::from_utf8(REAL_MAP).unwrap();
    let mut tracker = Tracker::default();
    tracker.provide("abc", Some(map));
    tracker.start(0);
    let number = |json: &str, key: &str| -> f64 {
        let start = json.find(&format!("\"{key}\":")).unwrap() + key.len() + 3;
        json[start..].split(|c| c == ',' || c == '}').next().unwrap().parse().unwrap()
    };

    tracker.update(1000, Hits { n300: 10, ..Hits::default() }, 20, 20, None);
    let clean = tracker.json();
    let ss = number(&clean, "ss");
    assert!((number(&clean, "max") - ss).abs() < 1e-9, "no mistakes yet, so SS is still possible: {clean}");

    tracker.update(2000, Hits { n300: 15, n100: 1, n50: 0, misses: 1 }, 0, 30, None);
    let hurt = tracker.json();
    assert!(number(&hurt, "max") < ss - 1.0, "{hurt}");
    assert!(number(&hurt, "max") > number(&hurt, "pp"));

    // The real map has 113 objects; finishing them leaves nothing to gain.
    tracker.update(9000, Hits { n300: 110, n100: 1, n50: 0, misses: 2 }, 50, 120, None);
    let done = tracker.json();
    assert!((number(&done, "max") - number(&done, "pp")).abs() < 1e-9, "{done}");
    assert!(done.contains("\"graph\":[[1000,") && done.matches(',').count() > 10);
}

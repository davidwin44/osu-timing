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

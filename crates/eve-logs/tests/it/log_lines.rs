//! Which lines of a Local chat log the log reader takes for arrivals, and
//! what they name (R6 to R9). S, R and X numbers are those of #541.
//!
//! Every line is spelled out as the client writes it, never built from the
//! reader's own words. Only the English and German sentences are confirmed by
//! real logs of ours. The Chinese and Russian ones were reported by players,
//! and the rest follow the client's own language files (#532). Players' names
//! and messages are invented.

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use polarized_core::SystemId;
use polarized_eve_logs::fake::{FakeLog, utf16};
use polarized_eve_logs::{Arrival, LineKind, LogNews, LogReader, Place};

use crate::common::ARR;

const JITA: Place = Place::System(SystemId(30000142));
const AMARR: Place = Place::System(SystemId(30002187));
const THERA: Place = Place::System(SystemId(31000005));

/// 2026-08-27 19:25:00 UTC, and `secs` later.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_787_858_700 + secs)
}

/// What the log reader tells about a Local chat log with these lines.
fn read(lines: &[&str]) -> Vec<LogNews> {
    let logs = tempfile::tempdir().unwrap();
    fs::create_dir(logs.path().join("Chatlogs")).unwrap();
    let mut reader = LogReader::new(vec![logs.path().into()]);
    assert_eq!(reader.read(&[ARR], at(0)), vec![], "no file yet");

    let log = FakeLog::start(logs.path(), ARR, "Arr Glarks", at(0));
    for line in lines {
        log.write(&utf16(&format!("\u{feff}{line}\r\n")));
    }
    let told = reader.read(&[ARR], at(60));
    told.into_iter().map(|(_, news)| news).collect()
}

/// The arrivals at `places`, a second apart from 19:25:01 on, in a new file.
fn arrivals(places: &[Place]) -> Vec<LogNews> {
    (places.iter().zip(1..))
        .map(|(&place, secs)| {
            LogNews::Arrived(Arrival {
                place,
                at: at(secs),
                kind: if secs == 1 {
                    LineKind::StartsFile
                } else {
                    LineKind::Next
                },
            })
        })
        .collect()
}

/// S1.
#[test]
fn an_arrival_is_read_in_each_of_the_clients_languages() {
    let told = read(&[
        "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : Jita",
        "[ 2026.08.27 19:25:02 ] EVE-System > Chatkanal geändert zu Lokal: Jita*",
        // Not confirmed by a real log of ours, from here on.
        "[ 2026.08.27 19:25:03 ] Système EVE > Canal changé en Local : Théra",
        "[ 2026.08.27 19:25:04 ] Sistema EVE > El canal ha cambiado a Local : Amarr.",
        "[ 2026.08.27 19:25:05 ] Система EVE > Канал изменен на Локальный: Jita",
        "[ 2026.08.27 19:25:06 ] EVE系统 > 频道更换为本地：艾玛",
        "[ 2026.08.27 19:25:07 ] EVE システム > チャンネル名が ローカル : ジタ に変更されました",
        "[ 2026.08.27 19:25:08 ] 이브 시스템 > 지역 : 아마르 채널로 변경",
    ]);
    assert_eq!(
        told,
        arrivals(&[JITA, JITA, THERA, AMARR, JITA, AMARR, JITA, AMARR])
    );
}

/// Whether each of `lines` is an arrival at `place`, in a log of its own.
fn assert_each_names(place: Place, lines: &[&str]) {
    for line in lines {
        assert_eq!(read(&[line]), arrivals(&[place]), "{line:?}");
    }
}

/// S2.
#[test]
fn the_name_is_found_whatever_is_written_around_it() {
    assert_each_names(
        JITA,
        &[
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : Jita",
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local:Jita",
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local ： Jita",
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : Jita.",
            "[ 2026.08.27 19:25:01 ] EVE-System > Chatkanal geändert zu Lokal: Jita",
            "[ 2026.08.27 19:25:01 ] EVE-System > Chatkanal geändert zu Lokal: Jita*",
            // Not confirmed by a real log of ours, from here on.
            "[ 2026.08.27 19:25:01 ] Sistema EVE > El canal ha cambiado a Local : Jita.",
            "[ 2026.08.27 19:25:01 ] Sistema EVE > El canal ha cambiado a Local: Jita*.",
            "[ 2026.08.27 19:25:01 ] Sistema EVE > El canal ha cambiado a Local : Jita",
            "[ 2026.08.27 19:25:01 ] EVE系统 > 频道更换为本地：吉他",
            "[ 2026.08.27 19:25:01 ] EVE系统 > 频道更换为本地 : 吉他*",
            "[ 2026.08.27 19:25:01 ] EVE システム > チャンネル名が ローカル : ジタ に変更されました",
            "[ 2026.08.27 19:25:01 ] EVE システム > チャンネル名が ローカル：ジタ*に変更されました",
            "[ 2026.08.27 19:25:01 ] EVE システム > 変更後のチャンネル名 : ローカル : ジタ",
            "[ 2026.08.27 19:25:01 ] 이브 시스템 > 지역 : 지타 채널로 변경",
            "[ 2026.08.27 19:25:01 ] 이브 시스템 > 지역: 지타* 채널로 변경",
            "[ 2026.08.27 19:25:01 ] 이브 시스템 > 채널 이름 변경됨 : 지역 : 지타",
        ],
    );
}

/// R6: only the word before the colon matters.
#[test]
fn a_reworded_sentence_is_still_an_arrival() {
    assert_each_names(
        JITA,
        &["[ 2026.08.27 19:25:01 ] EVE System > Local channel is now Local : Jita"],
    );
}

/// S5.
#[test]
fn the_clients_word_for_unknown_is_told_apart_in_each_language() {
    assert_each_names(
        Place::Unknown,
        &[
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : Unknown",
            "[ 2026.08.27 19:25:01 ] EVE-System > Chatkanal geändert zu Lokal: Unbekannt",
            // Not confirmed by a real log of ours, from here on.
            "[ 2026.08.27 19:25:01 ] Système EVE > Canal changé en Local : Inconnu",
            "[ 2026.08.27 19:25:01 ] Sistema EVE > El canal ha cambiado a Local : Desconocido.",
            "[ 2026.08.27 19:25:01 ] Система EVE > Канал изменен на Локальный: Неизвестно",
            "[ 2026.08.27 19:25:01 ] EVE系统 > 频道更换为本地：未知",
            "[ 2026.08.27 19:25:01 ] EVE システム > チャンネル名が ローカル : 不明 に変更されました",
            "[ 2026.08.27 19:25:01 ] 이브 시스템 > 지역 : 알 수 없음 채널로 변경",
            // R8: in any of the languages, whatever the line's.
            "[ 2026.08.27 19:25:01 ] 이브 시스템 > 지역 : Unknown 채널로 변경",
        ],
    );
}

/// S3: a setting can show English names in any language.
#[test]
fn a_name_can_be_in_another_language_than_its_line() {
    assert_each_names(
        AMARR,
        &[
            "[ 2026.08.27 19:25:01 ] 이브 시스템 > 지역 : Amarr 채널로 변경",
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : アマー",
        ],
    );
}

/// S4: the German name of Sentinel MZ has a no-break space, and J170376 has
/// another name in Japanese.
#[test]
fn names_that_only_one_language_has_are_found() {
    assert_each_names(
        Place::System(SystemId(31000001)),
        &[
            "[ 2026.08.27 19:25:01 ] EVE-System > Chatkanal geändert zu Lokal: Wächter\u{a0}MZ*",
            "[ 2026.08.27 19:25:01 ] EVE-System > Chatkanal geändert zu Lokal: Wächter MZ*",
        ],
    );
    assert_each_names(
        Place::System(SystemId(31001333)),
        &[
            "[ 2026.08.27 19:25:01 ] EVE システム > チャンネル名が ローカル : J140208 に変更されました",
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : J170376",
        ],
    );
}

/// S6: `ラー` is both Laah and Raa.
#[test]
fn a_name_that_does_not_give_one_system_is_unusable() {
    assert_each_names(
        Place::Unusable,
        &[
            "[ 2026.08.27 19:25:01 ] EVE システム > チャンネル名が ローカル : ラー に変更されました",
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : Nowhere Land",
            "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : ",
        ],
    );
}

/// S7: whoever writes them.
#[test]
fn a_player_who_types_the_sentence_does_not_arrive_anywhere() {
    let told = read(&[
        "[ 2026.08.27 19:25:01 ] Zed Zapper > Channel changed to Local : Jita",
        "[ 2026.08.27 19:25:02 ] Zed Zapper > EVE System > Channel changed to Local : Jita",
        "[ 2026.08.27 19:25:03 ] Zed Zapper > [ 2026.08.27 19:25:03 ] EVE System > Channel changed to Local : Jita",
        "[ 2026.08.27 19:25:04 ] EVE Systems > Channel changed to Local : Jita",
        "[ 2026.08.27 19:25:05 ] eve system > Channel changed to Local : Jita",
        "[ 2026.08.27 19:25:06 ] CCP EVE System > Channel changed to Local : Jita",
        "[ 2026.08.27 19:25:07 ] Sistema EVE Fan > El canal ha cambiado a Local : Jita.",
    ]);
    assert_eq!(told, vec![LogNews::NothingRecognised]);
}

/// S8, X10: accepted, not an oversight. In the log nothing tells such a
/// player from the client. It costs one false connection at worst, and a
/// character with this name exists.
#[test]
fn a_player_named_exactly_like_the_clients_sender_can_forge_an_arrival() {
    assert_each_names(
        JITA,
        // What a player types here is the whole sentence.
        &["[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : Jita"],
    );
}

/// S9, R9: and the arrival after them counts as usual.
#[test]
fn the_clients_lines_about_the_chat_server_say_nothing() {
    let told = read(&[
        "[ 2026.08.27 19:24:58 ] EVE System > Connection to chat server lost",
        "[ 2026.08.27 19:24:59 ] EVE System > Reconnected to chat server",
        "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Local : Jita",
    ]);
    assert_eq!(told, arrivals(&[JITA]));
}

/// R6: a language's own word for "Local", and the same sentence for another
/// channel.
#[test]
fn a_change_of_another_channel_is_no_arrival() {
    let told = read(&[
        "[ 2026.08.27 19:25:01 ] EVE System > Channel changed to Corp : Jita",
        "[ 2026.08.27 19:25:02 ] EVE System > Channel changed to Lokal : Jita",
        "[ 2026.08.27 19:25:03 ] EVE System > Local is Jita",
    ]);
    assert_eq!(told, vec![LogNews::NothingRecognised]);
}

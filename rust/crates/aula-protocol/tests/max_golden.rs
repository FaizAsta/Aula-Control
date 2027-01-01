//! Expected bytes come from running `js/max.js` on the same values.

use aula_protocol::max::{self as m, Kind, Lighting, Model, Settings, Step};

const L: Lighting = Lighting { mode: 5, rgb: [0x12, 0x34, 0x56], colorful: false, brightness: 3, speed: 2, direction: 1 };
const S: Settings = Settings { response: 4, sleep: 1, win_lock: true, alt_f4_lock: false, alt_tab_lock: true, fn_switch: true };

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// (kind, bytes without the trailing zeros)
fn shown(steps: &[Step]) -> Vec<(Kind, String)> {
    steps
        .iter()
        .map(|(p, k)| {
            let end = p.iter().rposition(|&x| x != 0).map_or(0, |i| i + 1);
            (*k, hex(&p[..end]))
        })
        .collect()
}

fn expect(steps: &[Step], want: &[(Kind, &str)]) {
    let want: Vec<_> = want.iter().map(|&(k, s)| (k, s.to_owned())).collect();
    assert_eq!(shown(steps), want);
}

#[test]
fn lighting_matches_the_current_app() {
    let around = |payload: &'static str| [(Kind::Ack, "0418"), (Kind::Ack, "041300000000000001"), (Kind::Send, payload), (Kind::Soft, "0402"), (Kind::Send, "04f0")];
    expect(&m::lighting_steps(&L), &around("0512345600000000000302010000aa55"));
    expect(&m::lighting_steps(&Lighting { mode: 0, ..L }), &around("0000000000000000000000000000aa55"));
    expect(&m::user_defined_steps(5), &around("8000000000000000000500000000aa55"));
}

#[test]
fn key_colours_match_the_current_app() {
    let table = m::key_color_table(&[(1, [255, 0, 0]), (121, [1, 2, 3])]).unwrap();
    let steps = m::key_color_steps(&table);
    assert_eq!(steps.len(), 13);
    let got = shown(&steps);
    assert_eq!(got[1], (Kind::Ack, "042300000000000009".to_owned()));
    assert_eq!(got[2], (Kind::Echo, "0000000001ff".to_owned()));
    assert!(got[3..9].iter().all(|s| *s == (Kind::Echo, String::new())));
    assert_eq!(got[9], (Kind::Echo, format!("{}79010203", "00".repeat(36))));
    assert_eq!(got[10], (Kind::Echo, format!("{}aa55", "00".repeat(62))));
    assert_eq!(got[11].0, Kind::Soft);
    assert_eq!(got[12], (Kind::Send, "04f0".to_owned()));
    assert!(m::key_color_table(&[(0, [1, 1, 1])]).is_none());
    assert!(m::key_color_table(&[(144, [1, 1, 1])]).is_none());
}

#[test]
fn settings_match_the_current_app() {
    let payload = format!("00010100010101000400000000000000{}aa55", "00".repeat(46));
    let got = shown(&m::settings_steps(&S));
    assert_eq!(got.len(), 4);
    assert_eq!(got[1], (Kind::Ack, "041701000000000001".to_owned()));
    assert_eq!(got[2], (Kind::Send, payload));
    assert_eq!(got[3], (Kind::Soft, "0402".to_owned()));
}

#[test]
fn dongle_reports_match_the_current_app() {
    assert_eq!(hex(&m::rgb_commit_report()), "0f0000000000000000000000000000000000000000000000000000000000000f");
    assert_eq!(hex(&m::rgb_report(&L)), "0510000512345600000000000302010000aa55000000000000000000000000bb");
    assert_eq!(hex(&m::rgb_report(&Lighting { mode: 0, ..L })), "0510000000000000000000000000000000aa5500000000000000000000000014");
    assert_eq!(hex(&m::response_report(&S)), "0710000001010101010100040000000000aa5500000000000000000000000020");
    assert_eq!(hex(&m::battery_query()), "2001000000000000000000000000000000000000000000000000000000000021");
}

#[test]
fn battery_answers() {
    assert_eq!(m::parse_battery(&[0x20, 1, 0, 55]), Some(55));
    for bad in [[0x20, 1, 0, 0], [0x20, 1, 0, 101], [0x20, 2, 0, 55]] {
        assert_eq!(m::parse_battery(&bad), None);
    }
}

#[test]
fn only_an_f75_max_name_is_taken_as_one() {
    for name in ["AULA F75 Max", "f75max", "F75 - MAX 2.4G"] {
        assert_eq!(m::model_of_name(name), Model::Max, "{name}");
    }
    assert_eq!(m::model_of_name("AULA S98 Pro"), Model::Other);
    assert_eq!(m::model_of_name("USB DEVICE"), Model::Unknown);
    assert_eq!(m::model_of_name(""), Model::Unknown);
}

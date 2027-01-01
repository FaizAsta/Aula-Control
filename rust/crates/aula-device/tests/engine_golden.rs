//! The Rust engine against the real one: the packets the current app's JavaScript
//! engine sent to its mock keyboard were recorded, and the Rust engine must send
//! exactly the same bytes in the same order. Generated; do not edit by hand.

use aula_device::mock::MockDongle;
use aula_device::{Engine, Probe, Transport};
use aula_protocol::f75::{self as p, cmd};
use std::time::Duration;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

const LED0: &str = "0000000000000000000003000000000000000000000000000a00000000000000000000000000000000000000000000000000000000000000000004270427042704270427042704270427042704270427042704270427042704270427042704270427042704270427042704270427042704270427042704270427000000005aa5";
const RGB0: &str = "000000000000000000000000000000000000000000ff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ff";
const COLORS0: &str = "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000";
const LED_AFTER: &str = "0000000000000000000105000100000000000000000000000a00000000000000000000000000000000000000000000000000000000000000000004270427042704270627042704270427042704270427042704270427042704270427042704270427042704270427042704270427042704270427042704270427000000005aa5";
const RGB_AFTER: &str = "000000000000000000000000000000000000000000ff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ffff0000ff7a00ffd40000d26a00c8ff3c3cffbe50ff";
const AFTER_CONNECT: usize = 6;
const SENT: &[&str] = &[
    "130701000000000000000000000000000000001b",
    "1344010000000000000000000000000000000058",
    "1344010000000000000000000000000000000058",
    "134901000000000000000000000000000000005d",
    "1342010000000000000000000000000000000056",
    "134a01000000000000000000000000000000005e",
    "1344010000000000000000000000000000000058",
    "134901000000000000000000000000000000005d",
    "13040a000e000000000000000000000500010035",
    "13040a010e000000000000000000000a0000003a",
    "13040a020e000000000000000000000000000031",
    "13040a030e000000000000000000000000000032",
    "13040a040e000004270427042704270627042737",
    "13040a050e042704270427042704270427042761",
    "13040a060e042704270427042704270427042762",
    "13040a070e042704270427042704270427042763",
    "13040a080e04270427042704270427000000000e",
    "13040a09025aa50000000000000000000000002b",
    "13091e000e000000000000000000000000000048",
    "13091e010e00000000000000ff0000ff7a00ffc0",
    "13091e020ed40000d26a00c8ff3c3cffbe50ffa5",
    "13091e030eff0000ff7a00ffd40000d26a00c89a",
    "13091e040eff3c3cffbe50ffff0000ff7a00ff46",
    "13091e050ed40000d26a00c8ff3c3cffbe50ffa8",
    "13091e060eff0000ff7a00ffd40000d26a00c89d",
    "13091e070eff3c3cffbe50ffff0000ff7a00ff49",
    "13091e080ed40000d26a00c8ff3c3cffbe50ffab",
    "13091e090eff0000ff7a00ffd40000d26a00c8a0",
    "13091e0a0eff3c3cffbe50ffff0000ff7a00ff4c",
    "13091e0b0ed40000d26a00c8ff3c3cffbe50ffae",
    "13091e0c0eff0000ff7a00ffd40000d26a00c8a3",
    "13091e0d0eff3c3cffbe50ffff0000ff7a00ff4f",
    "13091e0e0ed40000d26a00c8ff3c3cffbe50ffb1",
    "13091e0f0eff0000ff7a00ffd40000d26a00c8a6",
    "13091e100eff3c3cffbe50ffff0000ff7a00ff52",
    "13091e110ed40000d26a00c8ff3c3cffbe50ffb4",
    "13091e120eff0000ff7a00ffd40000d26a00c8a9",
    "13091e130eff3c3cffbe50ffff0000ff7a00ff55",
    "13091e140ed40000d26a00c8ff3c3cffbe50ffb7",
    "13091e150eff0000ff7a00ffd40000d26a00c8ac",
    "13091e160eff3c3cffbe50ffff0000ff7a00ff58",
    "13091e170ed40000d26a00c8ff3c3cffbe50ffba",
    "13091e180eff0000ff7a00ffd40000d26a00c8af",
    "13091e190eff3c3cffbe50ffff0000ff7a00ff5b",
    "13091e1a0ed40000d26a00c8ff3c3cffbe50ffbd",
    "13091e1b0eff0000ff7a00ffd40000d26a00c8b2",
    "13091e1c0eff3c3cffbe50ffff0000ff7a00ff5e",
    "13091e1d0ed40000d26a00c8ff3c3cffbe50ffc0",
    "130a010004070000000000000000000000000029",
    "1344010000000000000000000000000000000058",
    "134901000000000000000000000000000000005d",
];
const DEFAULT_RGB: &str = "000000000000000000000000000000000000000000ff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffffff000000ff000000ffffff00ff00ff00ffffffffff";

fn mock_like_the_javascript_one() -> MockDongle {
    let mut mock = MockDongle::new();
    mock.led = unhex(LED0);
    mock.rgb = unhex(RGB0);
    mock.colors = unhex(COLORS0);
    mock
}

fn engine() -> Engine<Transport<MockDongle>> {
    let mut e = Engine::new(Transport::new(mock_like_the_javascript_one()));
    e.transport_timeout = Duration::from_millis(300);
    e.link.timeout = Duration::from_millis(300);
    e
}

#[test]
fn connecting_sends_the_same_packets() {
    let mut e = engine();
    assert_eq!(e.connect().unwrap(), Probe::Ready);
    let sent: Vec<String> = e.link.io_mut().sent.iter().map(|p| hex(p)).collect();
    assert_eq!(sent.len(), AFTER_CONNECT);
    assert_eq!(sent, SENT[..AFTER_CONNECT].to_vec());
    assert_eq!(e.battery, Some(78));
    assert!(e.dirty().is_empty());
}

#[test]
fn applying_a_lighting_change_sends_the_same_bytes() {
    let mut e = engine();
    e.connect().unwrap();
    assert!(e.set_effect(5));
    e.set_brightness(6.0);
    e.set_speed(2.0);
    assert!(!e.dirty().is_empty());
    let report = e.apply().unwrap();
    assert!(
        report.ok && report.mode_ok && report.committed,
        "{report:?}"
    );
    let sent: Vec<String> = e.link.io_mut().sent.iter().map(|p| hex(p)).collect();
    assert_eq!(sent.len(), SENT.len());
    for (i, (got, want)) in sent.iter().zip(SENT).enumerate() {
        assert_eq!(got, want, "packet {i} differs");
    }
    // The real mock also sets the "apply" byte by itself; every other byte must match.
    assert!(p::same_led(&e.link.io_mut().led, &unhex(LED_AFTER)));
    assert_eq!(hex(&e.link.io_mut().rgb), RGB_AFTER);
    assert_eq!(e.link.io_mut().saved, 1);
    assert!(e.dirty().is_empty());
}

#[test]
fn nothing_is_sent_when_nothing_changed() {
    let mut e = engine();
    e.connect().unwrap();
    let before = e.link.io_mut().sent.len();
    let report = e.apply().unwrap();
    assert!(report.written.is_empty());
    assert_eq!(e.link.io_mut().sent.len(), before);
}

#[test]
fn a_brightness_change_keeps_the_painted_keys() {
    let mut e = engine();
    e.connect().unwrap();
    e.set_key_colors(&[(1, [255, 0, 0])]);
    assert!(e.set_effect(p::MODE_CUSTOM));
    assert!(e.apply().unwrap().ok);
    let painted = e.link.io_mut().colors.clone();
    assert_eq!(p::get_key_color(&painted, 1), [255, 0, 0]);

    // The keyboard blanks its colours by itself.
    e.link.io_mut().colors.fill(0);
    let before = e.link.io_mut().sent.len();
    e.set_brightness(6.0);
    assert!(e.apply().unwrap().ok);
    assert_eq!(e.link.io_mut().colors, painted);
    // As in the current app, the colours are sent without being read first.
    assert!(e.link.io_mut().sent[before..].iter().all(|p| p[1] != cmd::GET_COLORS));
}

#[test]
fn painted_keys_are_resent_when_they_cannot_be_read() {
    let mut e = engine();
    e.connect().unwrap();
    e.set_key_colors(&[(1, [255, 0, 0])]);
    assert!(e.set_effect(p::MODE_CUSTOM));
    assert!(e.apply().unwrap().ok);
    let painted = e.link.io_mut().colors.clone();
    assert_eq!(p::get_key_color(&painted, 1), [255, 0, 0]);

    // A link that cannot give the colours back.
    e.readable[2] = false;
    e.link.io_mut().colors.fill(0);
    let before = e.link.io_mut().sent.len();
    e.set_brightness(6.0);
    assert!(e.apply().unwrap().ok);
    assert_eq!(e.link.io_mut().colors, painted);
    // As in the current app, the colours are sent without being read first.
    assert!(e.link.io_mut().sent[before..].iter().all(|p| p[1] != cmd::GET_COLORS));
}

#[test]
fn a_sleeping_keyboard_is_reported() {
    let mut e = engine();
    e.link.io_mut().silent = true;
    e.transport_timeout = Duration::from_millis(40);
    e.link.timeout = Duration::from_millis(40);
    assert!(e.connect().is_err());
}

#[test]
fn factory_palette_matches() {
    assert_eq!(hex(&p::default_rgb()), DEFAULT_RGB);
}

use aula_device::mock::{MockCable, MockDongle};
use aula_device::{FeatureTransport, Transport};
use aula_protocol::f75::{self as p, cmd};
use std::time::Duration;

#[test]
fn dongle_reads_the_led_block() {
    let mock = MockDongle::new();
    let expected = mock.led.clone();
    let mut t = Transport::new(mock);
    let got = t.read_block(cmd::GET_LED, 0, 3, None).unwrap();
    assert_eq!(got, expected);
    assert!(p::is_valid_led(&got));
    assert_eq!(t.stats.rx, 10, "128 bytes arrive in ten fragments");
}

#[test]
fn dongle_reads_the_other_blocks() {
    let mut t = Transport::new(MockDongle::new());
    assert_eq!(
        t.read_block(cmd::GET_RGBTAB, 0, 3, None).unwrap().len(),
        512
    );
    assert_eq!(
        t.read_block(cmd::GET_COLORS, 0, 3, None).unwrap().len(),
        378
    );
    assert_eq!(
        t.read_block(cmd::GET_MATRIX, 0, 3, None).unwrap().len(),
        512
    );
    let layer1 = t.read_block(cmd::GET_MATRIX, 1, 3, None).unwrap();
    assert_eq!(layer1, t.io_mut().matrix[1]);
    let status = t.read_block(cmd::GET_STATUS, 0, 3, None).unwrap();
    assert_eq!(p::parse_battery(&status), Some(78));
}

#[test]
fn dongle_writes_and_reads_back() {
    let mut t = Transport::new(MockDongle::new());
    let mut led = t.read_block(cmd::GET_LED, 0, 3, None).unwrap();
    let rainbow = p::effect_of(3).unwrap();
    p::set_mode(&mut led, rainbow.mode);
    p::set_brightness(&mut led, Some(&rainbow), 6.0);
    p::set_speed(&mut led, Some(&rainbow), 2.0);
    let out = p::prepare_led_for_write(&led, Some(&rainbow), false, true);
    let mut seen = Vec::new();
    let mut note = |i: usize, n: usize| seen.push((i, n));
    t.write_block(cmd::SET_LED, &out, 0, Some(&mut note))
        .unwrap();
    assert_eq!(seen.first(), Some(&(1, 10)));
    assert_eq!(seen.last(), Some(&(10, 10)));
    assert_eq!(t.io_mut().led, out);
    t.commit(Duration::from_millis(1)).unwrap();
    assert_eq!(t.io_mut().saved, 1);
    let back = t.read_block(cmd::GET_LED, 0, 3, None).unwrap();
    assert_eq!(p::get_brightness(&back, Some(&rainbow)), 6);
    assert_eq!(p::get_speed(&back, Some(&rainbow)), 2);
}

#[test]
fn lost_acknowledgements_are_retried() {
    let mut mock = MockDongle::new();
    mock.drop_acks = 2;
    let mut t = Transport::new(mock);
    t.timeout = Duration::from_millis(40);
    let led = t.io_mut().led.clone();
    t.write_block(cmd::SET_LED, &led, 0, None).unwrap();
    assert!(t.stats.retries >= 2, "retries: {}", t.stats.retries);
}

#[test]
fn a_silent_keyboard_is_an_error() {
    let mut mock = MockDongle::new();
    mock.silent = true;
    let mut t = Transport::new(mock);
    let err = t
        .read_block(cmd::GET_LED, 0, 2, Some(Duration::from_millis(30)))
        .unwrap_err();
    assert!(err.to_string().contains("no answer"), "{err}");
    assert!(t.stats.timeouts >= 2);
}

#[test]
fn checksums_are_enforced_after_three_good_ones() {
    let mut t = Transport::new(MockDongle::new());
    for _ in 0..2 {
        t.read_block(cmd::GET_LED, 0, 3, None).unwrap();
    }
    assert_eq!(t.checked_commands(), vec![cmd::GET_LED]);
    assert_eq!(t.stats.bad_sum, 0);
}

#[test]
fn live_frames_go_out_as_realtime_packets() {
    let mut t = Transport::new(MockDongle::new());
    t.write_live(&[255u8; 30], Duration::from_millis(0))
        .unwrap();
    let sent = &t.io_mut().sent;
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[0][1], cmd::REALTIME);
    assert_eq!(sent[0][2], 3);
    assert_eq!(sent[2][4], 0x10 | 2);
}

#[test]
fn cable_reads_and_writes() {
    let mock = MockCable::new();
    let led = mock.led.clone();
    let mut t = FeatureTransport::new(mock);
    let got = t.read_block(cmd::GET_LED, 0, 3, None).unwrap();
    assert_eq!(got, led);
    let mut changed = got.clone();
    p::set_mode(&mut changed, 7);
    t.write_block(cmd::SET_LED, &changed, 0, None).unwrap();
    assert_eq!(t.io_mut().led, changed);
    let layer = t.read_block(cmd::GET_MATRIX, 1, 3, None).unwrap();
    assert_eq!(layer.len(), 512);
    assert_eq!(
        t.read_block(cmd::GET_RGBTAB, 0, 3, None).unwrap().len(),
        512
    );
    assert_eq!(
        t.read_block(cmd::GET_COLORS, 0, 3, None).unwrap().len(),
        378
    );
}

#[test]
fn cable_has_no_battery_command() {
    let mut t = FeatureTransport::new(MockCable::new());
    let err = t.read_block(cmd::GET_STATUS, 0, 1, None).unwrap_err();
    assert!(err.to_string().contains("not available"), "{err}");
}

#[test]
fn cable_direct_frames() {
    let mut t = FeatureTransport::new(MockCable::new());
    t.write_direct(&[1, 2, 3]).unwrap();
    assert_eq!(t.io_mut().direct.len(), 1);
}

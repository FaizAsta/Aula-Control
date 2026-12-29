//! The USB ids the app knows (port of `DEVICES` in `protocol.js`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// The 2.4G dongle: 20-byte packets.
    Dongle,
    /// The USB-C cable: 520-byte feature reports.
    Wired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    F75,
    Max,
    He,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DeviceId {
    pub id: &'static str,
    pub vid: u16,
    pub pid: u16,
    pub label: &'static str,
    pub link: LinkKind,
    pub family: Family,
    /// False for boards the app recognises but cannot drive.
    pub supported: bool,
}

/// Generated from `DEVICES` in `protocol.js`.
#[rustfmt::skip]
pub static DEVICES: [DeviceId; 6] = [
    DeviceId { id: "dongle", vid: 0x3554, pid: 0xfa09, label: "2.4G dongle", link: LinkKind::Dongle, family: Family::F75, supported: true },
    DeviceId { id: "wired", vid: 0x258a, pid: 0x010c, label: "USB-C cable", link: LinkKind::Wired, family: Family::F75, supported: true },
    DeviceId { id: "max-wired", vid: 0x0c45, pid: 0x800a, label: "AULA F75 Max, USB-C (0c45:800a)", link: LinkKind::Wired, family: Family::Max, supported: true },
    DeviceId { id: "max-dongle", vid: 0x05ac, pid: 0x024f, label: "AULA F75 Max, 2.4G dongle (05ac:024f)", link: LinkKind::Dongle, family: Family::Max, supported: true },
    DeviceId { id: "he-wired", vid: 0x38a6, pid: 0x2729, label: "AULA F75 HE, USB-C (38a6:2729)", link: LinkKind::Wired, family: Family::He, supported: true },
    DeviceId { id: "he-dongle", vid: 0x0c45, pid: 0xfefe, label: "AULA F75 HE, 2.4G dongle (0c45:fefe)", link: LinkKind::Dongle, family: Family::He, supported: true },
];

pub fn find(vid: u16, pid: u16) -> Option<&'static DeviceId> {
    DEVICES.iter().find(|d| d.vid == vid && d.pid == pid)
}

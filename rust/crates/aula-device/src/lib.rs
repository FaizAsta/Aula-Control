//! Talking to a keyboard: the dongle and cable transports (port of `transport.js`)
//! and mock keyboards that answer like the real thing, so everything can be tested
//! without hardware.

pub mod engine;
#[cfg(any(windows, target_os = "linux"))]
pub mod he;
#[cfg(any(windows, target_os = "linux"))]
pub mod hid;
#[cfg(any(windows, target_os = "linux"))]
pub mod max;
pub mod mock;
pub mod transport;

pub use engine::{ApplyReport, Block, Blocks, Engine, Link, Probe};
pub use transport::{
    CommError, Event, FeatureIo, FeatureTransport, PacketIo, Result, Stats, Transport,
};

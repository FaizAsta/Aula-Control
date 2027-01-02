//! Keyboard bytes only: no UI, no device access.
//!
//! Every function here is a port of the current app's JavaScript and is checked
//! against it with golden vectors (see `tests/`), so the bytes match exactly.

pub mod devices;
pub mod f75;
pub mod live;
pub mod max;
pub mod he;

//! Host-check stub of V1Z's `dmx` crate. Only the surface crates/android calls
//! is here; the real crate is built with the app (`android/build.sh`).

#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

use std::io;
use std::time::Instant;

/// One DMX universe: 512 channels.
pub type Universe = [u8; 512];

/// What the rig moves to: a beat phase, a tempo, a low band, and whether it is
/// playing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Music {
    pub beats: f64,
    pub bpm: f32,
    pub low: f32,
    pub playing: bool,
}

/// The MIX drawer's lights switches.
#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub level: f32,
    pub on: bool,
    pub strobe: bool,
}

/// A USB DMX port. The real one wraps the FTDI adapter; here it is a bound.
pub trait Port: Send + 'static {}

pub struct OpenDmx;
impl OpenDmx {
    pub fn new(_fd: std::os::fd::OwnedFd) -> io::Result<Self> {
        unimplemented!()
    }
}
impl Port for OpenDmx {}

/// The rig: advances its scene and paints its fixture.
#[derive(Default)]
pub struct Rig;
impl Rig {
    pub fn advance(&mut self, _seconds: f32, _now: Instant) {
        unimplemented!()
    }
    pub fn paint(&mut self, _colors: [[f32; 3]; 3], _now: Instant) {
        unimplemented!()
    }
    pub fn light(
        &mut self,
        _music: Option<Music>,
        _controls: Controls,
        _now: Instant,
    ) -> Universe {
        unimplemented!()
    }
}

/// The thread that sends a frame to the adapter.
pub struct Sender;
impl Sender {
    pub fn spawn<F, G>(_port: impl Port, _frame: F, _lost: G) -> io::Result<Self>
    where
        F: FnMut() -> Universe + Send + 'static,
        G: FnMut(String) + Send + 'static,
    {
        unimplemented!()
    }
}

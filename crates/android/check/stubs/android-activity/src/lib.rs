//! Host-check stub of `android-activity`. Only the surface crates/android calls
//! is here; the real crate is built with the app (`android/build.sh`).

#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

use ndk::asset::AssetManager;
use ndk::native_window::NativeWindow;
use std::path::PathBuf;
use std::time::Duration;

/// A view of the app's current configuration.
pub struct ConfigurationRef;
impl ConfigurationRef {
    pub fn density(&self) -> Option<u32> {
        None
    }
}

/// A rectangle in pixels, as Android reports it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Whether an event was handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputStatus {
    Handled,
    Unhandled,
}

/// The lifecycle and window events the app's poll loop sees.
#[derive(Debug)]
#[non_exhaustive]
pub enum MainEvent {
    InitWindow {},
    TerminateWindow {},
    Destroy,
}

#[derive(Debug)]
pub enum PollEvent {
    Wake,
    Timeout,
    Main(MainEvent),
}

/// Window-manager flags, combined with `|`.
#[derive(Debug, Clone, Copy)]
pub struct WindowManagerFlags(u32);
impl WindowManagerFlags {
    pub const KEEP_SCREEN_ON: Self = Self(0x0000_0080);
    pub const FULLSCREEN: Self = Self(0x0000_0400);
    pub fn empty() -> Self {
        Self(0)
    }
}
impl std::ops::BitOr for WindowManagerFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// The android app: the glue the `android_main` entry point is handed.
pub struct AndroidApp;
impl Clone for AndroidApp {
    fn clone(&self) -> Self {
        AndroidApp
    }
}
impl AndroidApp {
    pub fn config(&self) -> ConfigurationRef {
        unimplemented!()
    }
    pub fn content_rect(&self) -> Rect {
        unimplemented!()
    }
    pub fn native_window(&self) -> Option<NativeWindow> {
        None
    }
    pub fn external_data_path(&self) -> Option<PathBuf> {
        None
    }
    pub fn internal_data_path(&self) -> Option<PathBuf> {
        None
    }
    pub fn asset_manager(&self) -> AssetManager {
        unimplemented!()
    }
    pub fn set_window_flags(&self, _add: WindowManagerFlags, _remove: WindowManagerFlags) {}
    pub fn input_events_iter(&self) -> std::io::Result<input::InputIterator> {
        unimplemented!()
    }
    pub fn poll_events<F>(&self, _timeout: Option<Duration>, _callback: F)
    where
        F: FnMut(PollEvent),
    {
    }
}

pub mod input {
    use std::marker::PhantomData;

    #[non_exhaustive]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MotionAction {
        Down,
        Up,
        Move,
        Cancel,
        PointerDown,
        PointerUp,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Keycode {
        Back,
    }

    /// A touch or motion event.
    pub struct MotionEvent<'a> {
        _marker: PhantomData<&'a ()>,
    }
    impl MotionEvent<'_> {
        pub fn action(&self) -> MotionAction {
            unimplemented!()
        }
        pub fn pointer_index(&self) -> usize {
            unimplemented!()
        }
        pub fn pointers(&self) -> PointersIter<'_> {
            unimplemented!()
        }
    }

    /// One pointer in a motion event.
    #[derive(Debug, Clone, Copy)]
    pub struct Pointer<'a> {
        _marker: PhantomData<&'a ()>,
    }
    impl Pointer<'_> {
        pub fn pointer_index(&self) -> usize {
            unimplemented!()
        }
        pub fn pointer_id(&self) -> i32 {
            unimplemented!()
        }
        pub fn x(&self) -> f32 {
            unimplemented!()
        }
        pub fn y(&self) -> f32 {
            unimplemented!()
        }
    }

    pub struct PointersIter<'a> {
        _marker: PhantomData<&'a ()>,
    }
    impl<'a> Iterator for PointersIter<'a> {
        type Item = Pointer<'a>;
        fn next(&mut self) -> Option<Pointer<'a>> {
            None
        }
    }

    /// A key event.
    pub struct KeyEvent<'a> {
        _marker: PhantomData<&'a ()>,
    }
    impl KeyEvent<'_> {
        pub fn key_code(&self) -> Keycode {
            unimplemented!()
        }
    }

    /// An input event, as the poll loop reads them.
    pub enum InputEvent<'a> {
        MotionEvent(MotionEvent<'a>),
        KeyEvent(KeyEvent<'a>),
    }

    /// An exclusive, lending iterator for input events.
    pub struct InputIterator;
    impl InputIterator {
        pub fn next<F>(&mut self, _callback: F) -> bool
        where
            F: FnOnce(&InputEvent) -> super::InputStatus,
        {
            false
        }
    }
}

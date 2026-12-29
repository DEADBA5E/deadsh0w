//! Host-check stub of the `ndk` crate. Only the surface crates/android calls
//! is here (the native window, the asset manager, the media codec); the real
//! crate is built with the app (`android/build.sh`).

#![allow(dead_code, unused_variables, unused_imports, clippy::all)]

use std::ffi::{c_void, CStr};
use std::io;
use std::ptr::NonNull;
use std::time::Duration;

/// The media codec's error, for the stub.
#[derive(Debug)]
pub struct MediaError;
impl std::fmt::Display for MediaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "media error")
    }
}
impl std::error::Error for MediaError {}

pub type Result<T> = std::result::Result<T, MediaError>;

pub mod asset {
    use std::ffi::CStr;
    use std::io;

    pub struct AssetManager;
    impl AssetManager {
        pub fn open(&self, _filename: &CStr) -> Option<Asset> {
            None
        }
    }

    pub struct Asset;
    impl io::Read for Asset {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            Ok(0)
        }
    }
}

pub mod native_window {
    use std::ffi::c_void;
    use std::ptr::NonNull;

    #[derive(Debug)]
    pub struct NativeWindow {
        _ptr: NonNull<c_void>,
    }
    unsafe impl Send for NativeWindow {}
    unsafe impl Sync for NativeWindow {}
    impl Clone for NativeWindow {
        fn clone(&self) -> Self {
            Self { _ptr: self._ptr }
        }
    }
    impl NativeWindow {
        pub fn ptr(&self) -> NonNull<c_void> {
            self._ptr
        }
        pub fn width(&self) -> i32 {
            unimplemented!()
        }
        pub fn height(&self) -> i32 {
            unimplemented!()
        }
        pub unsafe fn from_surface(
            _env: *mut c_void,
            _surface: *mut c_void,
        ) -> Option<Self> {
            None
        }
    }
}

pub mod media {
    pub mod media_format {
        pub struct MediaFormat;
        impl MediaFormat {
            pub fn new() -> Self {
                MediaFormat
            }
            pub fn set_i32(&mut self, _key: &str, _value: i32) {}
            pub fn set_str(&mut self, _key: &str, _value: &str) {}
        }
    }

    pub mod media_codec {
        use super::media_format::MediaFormat;
        use crate::native_window::NativeWindow;
        use crate::Result;
        use std::time::Duration;

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum MediaCodecDirection {
            Decoder,
            Encoder,
        }

        #[derive(Clone, Copy, Debug)]
        pub struct BufferInfo;
        impl BufferInfo {
            pub fn size(&self) -> i32 {
                unimplemented!()
            }
            pub fn offset(&self) -> i32 {
                unimplemented!()
            }
            pub fn flags(&self) -> u32 {
                unimplemented!()
            }
        }

        pub struct OutputBuffer<'a> {
            _marker: std::marker::PhantomData<&'a ()>,
        }
        impl OutputBuffer<'_> {
            pub fn info(&self) -> &BufferInfo {
                unimplemented!()
            }
            pub fn buffer(&self) -> &[u8] {
                &[]
            }
        }

        pub enum DequeuedOutputBufferInfoResult<'a> {
            Buffer(OutputBuffer<'a>),
            TryAgainLater,
            OutputFormatChanged,
            OutputBuffersChanged,
        }

        pub struct MediaCodec;
        impl MediaCodec {
            pub fn from_encoder_type(_mime_type: &str) -> Option<Self> {
                None
            }
            pub fn configure(
                &self,
                _format: &MediaFormat,
                _surface: Option<&NativeWindow>,
                _direction: MediaCodecDirection,
            ) -> Result<()> {
                unimplemented!()
            }
            pub fn create_input_surface(&self) -> Result<NativeWindow> {
                unimplemented!()
            }
            pub fn start(&self) -> Result<()> {
                unimplemented!()
            }
            pub fn stop(&self) -> Result<()> {
                unimplemented!()
            }
            pub fn name(&self) -> Result<String> {
                unimplemented!()
            }
            pub fn set_parameters(&self, _params: MediaFormat) -> Result<()> {
                unimplemented!()
            }
            pub fn dequeue_output_buffer(
                &self,
                _timeout: Duration,
            ) -> Result<DequeuedOutputBufferInfoResult<'_>> {
                unimplemented!()
            }
            pub fn release_output_buffer(&self, _buffer: OutputBuffer<'_>, _render: bool) -> Result<()> {
                unimplemented!()
            }
        }
    }
}

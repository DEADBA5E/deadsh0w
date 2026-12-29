//! The stream: the renderer's frames through Android's encoders into the WHEP
//! server viewers connect to. H.264 is the stream; VP8 is made beside it for a
//! browser that offers no H.264. An encoder only runs while someone watches it.

use ndk::media::media_codec::{DequeuedOutputBufferInfoResult, MediaCodec, MediaCodecDirection};
use ndk::media::media_format::MediaFormat;
use ndk::native_window::NativeWindow;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const PORT: u16 = 8889;
pub const SIZE: (u32, u32) = (1920, 1080);
const FPS: u32 = 30;
const BITRATE: i32 = 7_000_000;
const FRAME: Duration = Duration::from_micros(1_000_000 / FPS as u64);
const COLOR_FORMAT_SURFACE: i32 = 0x7F00_0789;
const BITRATE_MODE_CBR: i32 = 2;
const PROFILE_BASELINE: i32 = 1;
const FLAG_KEY_FRAME: u32 = 1;
const FLAG_CODEC_CONFIG: u32 = 2;

struct Codec(MediaCodec);
// ! AMediaCodec is safe to drain on one thread while another feeds its input surface.
unsafe impl Send for Codec {}
unsafe impl Sync for Codec {}

pub struct Encoder {
    codec: Arc<Codec>,
    stop: Arc<AtomicBool>,
    _window: NativeWindow,
    pub surface: Option<wgpu::Surface<'static>>,
    pub format: wgpu::TextureFormat,
    drawn: Option<Instant>,
}

pub struct Stream {
    feed: whep::Feed,
    /// One per [`whep::Codec`], in its order.
    pub encoders: [Option<Encoder>; 2],
    failed: [bool; 2],
}

impl Stream {
    pub fn start() -> anyhow::Result<Self> {
        let feed = whep::spawn(SocketAddr::from((Ipv4Addr::UNSPECIFIED, PORT)))?;
        Ok(Self {
            feed,
            encoders: [None, None],
            failed: [false; 2],
        })
    }

    /// Start a codec's encoder when its first viewer arrives, stop it when its
    /// last one leaves. `surface` makes a wgpu surface on the encoder's input.
    pub fn tend(
        &mut self,
        device: &wgpu::Device,
        adapter: &wgpu::Adapter,
        surface: impl Fn(&NativeWindow) -> anyhow::Result<wgpu::Surface<'static>>,
    ) -> Vec<String> {
        let mut said = vec![];
        for (i, kind) in whep::Codec::ALL.into_iter().enumerate() {
            if self.feed.viewers_of(kind) == 0 {
                self.failed[i] = false;
                if self.encoders[i].take().is_some() {
                    said.push(format!(
                        "stream: {kind:?} encoder stopped, nobody is watching"
                    ));
                }
                continue;
            }
            if let Some(e) = &self.encoders[i] {
                if self.feed.take_keyframe_request_of(kind) {
                    e.keyframe();
                }
                continue;
            }
            if self.failed[i] {
                continue;
            }
            match Encoder::start(kind, self.feed.clone(), device, adapter, &surface) {
                Ok(e) => {
                    let name = e.codec.0.name().unwrap_or_default();
                    self.encoders[i] = Some(e);
                    said.push(format!(
                        "stream: encoding {kind:?} {}x{} at {FPS} fps, {} Mbps, with {name}",
                        SIZE.0,
                        SIZE.1,
                        BITRATE / 1_000_000
                    ));
                }
                Err(e) => {
                    self.failed[i] = true;
                    said.push(format!("stream: can't start the {kind:?} encoder: {e:#}"));
                }
            }
        }
        said
    }
}

impl Encoder {
    fn start(
        kind: whep::Codec,
        feed: whep::Feed,
        device: &wgpu::Device,
        adapter: &wgpu::Adapter,
        surface: impl Fn(&NativeWindow) -> anyhow::Result<wgpu::Surface<'static>>,
    ) -> anyhow::Result<Self> {
        let mime = match kind {
            whep::Codec::H264 => "video/avc",
            whep::Codec::Vp8 => "video/x-vnd.on2.vp8",
        };
        let codec = MediaCodec::from_encoder_type(mime)
            .ok_or_else(|| anyhow::anyhow!("no {kind:?} encoder"))?;
        let mut format = MediaFormat::new();
        format.set_str("mime", mime);
        format.set_i32("width", SIZE.0 as i32);
        format.set_i32("height", SIZE.1 as i32);
        format.set_i32("color-format", COLOR_FORMAT_SURFACE);
        format.set_i32("bitrate", BITRATE);
        format.set_i32("bitrate-mode", BITRATE_MODE_CBR);
        format.set_i32("frame-rate", FPS as i32);
        format.set_i32("i-frame-interval", 1);
        if kind == whep::Codec::H264 {
            format.set_i32("max-bframes", 0);
            format.set_i32("profile", PROFILE_BASELINE);
            format.set_i32("prepend-sps-pps-to-idr-frames", 1);
        }
        codec
            .configure(&format, None, MediaCodecDirection::Encoder)
            .map_err(|e| anyhow::anyhow!("configure: {e}"))?;
        let window = codec
            .create_input_surface()
            .map_err(|e| anyhow::anyhow!("input surface: {e}"))?;
        codec.start().map_err(|e| anyhow::anyhow!("start: {e}"))?;

        let surface = surface(&window)?;
        let caps = surface.get_capabilities(adapter);
        anyhow::ensure!(
            !caps.formats.is_empty(),
            "the encoder's surface can't present any format"
        );
        let texture_format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.remove_srgb_suffix() == *f)
            .unwrap_or(caps.formats[0]);
        surface.configure(
            device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: texture_format,
                width: SIZE.0,
                height: SIZE.1,
                present_mode: wgpu::PresentMode::Fifo,
                desired_maximum_frame_latency: 2,
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![],
                color_space: Default::default(),
            },
        );

        let codec = Arc::new(Codec(codec));
        let stop = Arc::new(AtomicBool::new(false));
        let (drain, stopped) = (codec.clone(), stop.clone());
        std::thread::Builder::new()
            .name("encoder".into())
            .spawn(move || {
                while !stopped.load(Ordering::Relaxed) {
                    match drain.0.dequeue_output_buffer(Duration::from_millis(20)) {
                        Ok(DequeuedOutputBufferInfoResult::Buffer(out)) => {
                            let (info, flags) = (*out.info(), out.info().flags());
                            if flags & FLAG_CODEC_CONFIG == 0 && info.size() > 0 {
                                let (from, len) = (info.offset() as usize, info.size() as usize);
                                if let Some(data) = out.buffer().get(from..from + len) {
                                    feed.push(whep::Unit {
                                        codec: kind,
                                        data: data.to_vec(),
                                        keyframe: flags & FLAG_KEY_FRAME != 0,
                                        duration: FRAME,
                                    });
                                }
                            }
                            let _ = drain.0.release_output_buffer(out, false);
                        }
                        Ok(_) => {}
                        Err(_) => std::thread::sleep(Duration::from_millis(20)),
                    }
                }
                let _ = drain.0.stop();
            })?;
        Ok(Self {
            codec,
            stop,
            _window: window,
            surface: Some(surface),
            format: texture_format,
            drawn: None,
        })
    }

    fn keyframe(&self) {
        let mut params = MediaFormat::new();
        params.set_i32("request-sync", 0);
        let _ = self.codec.0.set_parameters(params);
    }

    /// Whether the encoder wants a frame now, to hold its 30 a second.
    pub fn due(&mut self, now: Instant) -> bool {
        let due = self
            .drawn
            .is_none_or(|t| now.duration_since(t) + Duration::from_millis(4) >= FRAME);
        if due {
            self.drawn = Some(now);
        }
        due
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        self.surface = None;
        self.stop.store(true, Ordering::Relaxed);
    }
}

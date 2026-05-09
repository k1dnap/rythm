use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::{Mutex as PLMutex, RwLock};
use rodio::{OutputStream, Sink, Source};
use rustfft::num_complex::Complex;
use rustfft::FftPlanner;
use symphonia::core::audio::AudioBufferRef;
use symphonia::core::codecs::{Decoder, DecoderOptions};
use symphonia::core::conv::IntoSample;
use symphonia::core::formats::{FormatReader, FormatOptions};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::probe::Hint;
use tokio::sync::mpsc;

use crate::error::RMusicError;
use crate::player::decoder::AudioFile;

const FFT_SIZE: usize = 1024;
const NUM_BINS: usize = 40;
const SAMPLE_BUF_CAP: usize = 16384;
const PROGRESS_UPDATE_INTERVAL: Duration = Duration::from_millis(250);
const SPECTRUM_UPDATE_INTERVAL: Duration = Duration::from_millis(28);
const VOLUME_MIN: f32 = 0.0;
const VOLUME_MAX: f32 = 2.0;
const DEFAULT_VOLUME: f32 = 0.2;

#[derive(Debug, Clone, Copy)]
pub struct ProgressInfo {
    pub elapsed: f64,
    pub duration: f64,
    pub is_playing: bool,
    pub is_finished: bool,
}

pub type SpectrumBins = Arc<RwLock<Vec<f32>>>;

#[derive(Debug, Clone)]
struct TimingState {
    started_at: Option<Instant>,
    elapsed_before_pause: f64,
    duration: f64,
    is_playing: bool,
}

impl TimingState {
    fn elapsed(&self) -> f64 {
        if self.is_playing {
            self.elapsed_before_pause
                + self
                    .started_at
                    .map(|t| t.elapsed().as_secs_f64())
                    .unwrap_or(0.0)
        } else {
            self.elapsed_before_pause
        }
    }
}

pub struct MusicPlayer {
    sink: Arc<Sink>,
    _stream: OutputStream,
    _progress_task: tokio::task::JoinHandle<()>,
    progress_rx: mpsc::UnboundedReceiver<ProgressInfo>,
    timing: Arc<RwLock<TimingState>>,
    volume: f32,
    sample_buf: Arc<PLMutex<VecDeque<f32>>>,
    spectrum: SpectrumBins,
    _spectrum_task: tokio::task::JoinHandle<()>,
}

impl MusicPlayer {
    pub fn new() -> Result<Self, RMusicError> {
        let (stream, stream_handle) = OutputStream::try_default()
            .map_err(|e| RMusicError::Playback(format!("Audio device error: {e}")))?;

        let sink = Sink::try_new(&stream_handle)
            .map_err(|e| RMusicError::Playback(format!("Sink creation error: {e}")))?;
        sink.set_volume(DEFAULT_VOLUME);

        let timing = Arc::new(RwLock::new(TimingState {
            started_at: None,
            elapsed_before_pause: 0.0,
            duration: 0.0,
            is_playing: false,
        }));

        let (progress_tx, progress_rx) = mpsc::unbounded_channel::<ProgressInfo>();
        let sink = Arc::new(sink);

        let progress_task = tokio::spawn(progress_reporter(
            Arc::clone(&sink),
            Arc::clone(&timing),
            progress_tx,
        ));

        let sample_buf = Arc::new(PLMutex::new(VecDeque::with_capacity(SAMPLE_BUF_CAP)));
        let spectrum: SpectrumBins = Arc::new(RwLock::new(vec![0.0; NUM_BINS]));

        let spectrum_task = tokio::spawn(spectrum_loop(Arc::clone(&sample_buf), Arc::clone(&spectrum)));

        Ok(Self {
            sink,
            _stream: stream,
            _progress_task: progress_task,
            progress_rx,
            timing,
            volume: DEFAULT_VOLUME,
            sample_buf,
            spectrum,
            _spectrum_task: spectrum_task,
        })
    }

    pub fn progress(&mut self) -> Option<ProgressInfo> {
        self.progress_rx.try_recv().ok()
    }

    pub fn load_file<P: AsRef<Path>>(&self, path: P) -> Result<AudioFile, RMusicError> {
        AudioFile::open(path)
    }

    pub fn play<P: AsRef<Path>>(&mut self, path: P) -> Result<(), RMusicError> {
        let audio = AudioFile::open(path.as_ref())?;
        self.play_with_duration(path, audio.duration)
    }

    pub fn play_with_duration<P: AsRef<Path>>(
        &mut self,
        path: P,
        duration: f64,
    ) -> Result<(), RMusicError> {
        self.sink.clear();

        let raw = SymphoniaSource::open(path.as_ref())?;
        let tapped = SampleTap::new(raw, Arc::clone(&self.sample_buf));

        {
            let mut t = self.timing.write();
            t.duration = duration;
            t.elapsed_before_pause = 0.0;
            t.started_at = Some(Instant::now());
            t.is_playing = true;
        }

        self.sink.append(tapped);
        self.sink.set_volume(self.volume);
        self.sink.play();

        Ok(())
    }

    pub fn queue_next<P: AsRef<Path>>(&self, path: P) -> Result<(), RMusicError> {
        let raw = SymphoniaSource::open(path.as_ref())?;
        let tapped = SampleTap::new(raw, Arc::clone(&self.sample_buf));
        self.sink.append(tapped);
        Ok(())
    }

    pub fn pause(&self) {
        {
            let mut t = self.timing.write();
            if t.is_playing {
                t.elapsed_before_pause = t.elapsed();
                t.started_at = None;
                t.is_playing = false;
            }
        }
        self.sink.pause();
    }

    pub fn resume(&self) {
        {
            let mut t = self.timing.write();
            if !t.is_playing {
                t.started_at = Some(Instant::now());
                t.is_playing = true;
            }
        }
        self.sink.play();
    }

    pub fn toggle_pause(&self) {
        if self.sink.is_paused() {
            self.resume();
        } else {
            self.pause();
        }
    }

    pub fn stop(&self) {
        self.sink.stop();
        self.sink.clear();
        let mut t = self.timing.write();
        t.is_playing = false;
        t.started_at = None;
        t.elapsed_before_pause = 0.0;
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(VOLUME_MIN, VOLUME_MAX);
        self.sink.set_volume(self.volume);
    }

    pub fn adjust_volume(&mut self, delta: f32) -> f32 {
        self.volume = (self.volume + delta).clamp(VOLUME_MIN, VOLUME_MAX);
        self.sink.set_volume(self.volume);
        self.volume
    }

    pub fn duration(&self) -> f64 {
        self.timing.read().duration
    }

    pub fn is_paused(&self) -> bool {
        self.sink.is_paused()
    }

    pub fn is_empty(&self) -> bool {
        self.sink.empty()
    }

    pub fn spectrum(&self) -> SpectrumBins {
        Arc::clone(&self.spectrum)
    }
}

impl Drop for MusicPlayer {
    fn drop(&mut self) {
        self.sink.stop();
        self.sink.clear();
        self._progress_task.abort();
        self._spectrum_task.abort();
    }
}

async fn progress_reporter(
    sink: Arc<Sink>,
    timing: Arc<RwLock<TimingState>>,
    tx: mpsc::UnboundedSender<ProgressInfo>,
) {
    let mut interval = tokio::time::interval(PROGRESS_UPDATE_INTERVAL);
    interval.tick().await;

    loop {
        interval.tick().await;
        if tx.is_closed() {
            break;
        }

        let (elapsed, duration, is_playing, started_at) = {
            let t = timing.read();
            (t.elapsed(), t.duration, t.is_playing, t.started_at.is_some())
        };

        let is_finished = !is_playing && sink.empty() && duration > 0.0 && !started_at;

        let _ = tx.send(ProgressInfo {
            elapsed,
            duration,
            is_playing: is_playing && !sink.is_paused() && !sink.empty(),
            is_finished,
        });
    }
}

async fn spectrum_loop(buf: Arc<PLMutex<VecDeque<f32>>>, spectrum: SpectrumBins) {
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);
    let mut scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
    let window = hann_window(FFT_SIZE);
    let mut samples = vec![0.0f32; FFT_SIZE];
    let mut complex = vec![Complex::new(0.0, 0.0); FFT_SIZE];
    let half = FFT_SIZE / 2;
    let mut mags = vec![0.0f32; half];
    let mut prev_bins = vec![0.0f32; NUM_BINS];
    
    // 平滑衰减因子（0.0-1.0，值越小衰减越快）
    const DECAY_FACTOR: f32 = 0.85;

    loop {
        tokio::time::sleep(SPECTRUM_UPDATE_INTERVAL).await;

        let has_new_samples = {
            let mut guard = buf.lock();
            if guard.len() >= FFT_SIZE {
                for s in samples.iter_mut() {
                    *s = guard.pop_front().unwrap_or(0.0);
                }
                true
            } else {
                false
            }
        };

        let new_bins = if has_new_samples {
            for i in 0..FFT_SIZE {
                complex[i] = Complex::new(samples[i] * window[i], 0.0);
            }

            fft.process_with_scratch(&mut complex, &mut scratch);

            for i in 0..half {
                let re = complex[i].re;
                let im = complex[i].im;
                mags[i] = (re * re + im * im).sqrt();
            }

            reduce_and_normalize(&mags, NUM_BINS)
        } else {
            vec![0.0f32; NUM_BINS]
        };

        // 应用平滑衰减
        for i in 0..NUM_BINS {
            prev_bins[i] = prev_bins[i] * DECAY_FACTOR + new_bins[i] * (1.0 - DECAY_FACTOR);
        }

        *spectrum.write() = prev_bins.clone();
    }
}

fn hann_window(size: usize) -> Vec<f32> {
    (0..size)
        .map(|i| {
            0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (size.saturating_sub(1)) as f32).cos())
        })
        .collect()
}

fn reduce_and_normalize(mags: &[f32], num_bins: usize) -> Vec<f32> {
    let per_bin = (mags.len() as f32 / num_bins as f32).ceil() as usize;
    let mut bins = vec![0.0f32; num_bins];

    for (i, chunk) in mags.chunks(per_bin.max(1)).enumerate() {
        if i >= num_bins {
            break;
        }
        bins[i] = chunk.iter().sum::<f32>() / chunk.len() as f32;
    }

    for b in bins.iter_mut() {
        *b = (1.0 + *b).ln();
    }

    let max = bins.iter().cloned().fold(0.0f32, f32::max);
    if max > 0.001 {
        for b in bins.iter_mut() {
            *b = (*b / max).clamp(0.0, 1.0);
        }
    } else {
        bins.fill(0.0);
    }

    bins
}

struct SampleTap {
    inner: SymphoniaSource,
    buf: Arc<PLMutex<VecDeque<f32>>>,
}

impl SampleTap {
    fn new(inner: SymphoniaSource, buf: Arc<PLMutex<VecDeque<f32>>>) -> Self {
        Self { inner, buf }
    }
}

impl Iterator for SampleTap {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next().inspect(|&s| {
            let mut guard = self.buf.lock();
            if guard.len() >= SAMPLE_BUF_CAP {
                guard.pop_front();
            }
            guard.push_back(s);
        })
    }
}

impl Source for SampleTap {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }

    fn channels(&self) -> u16 {
        self.inner.channels()
    }

    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}

struct SymphoniaSource {
    decoder: Box<dyn Decoder>,
    format: Box<dyn FormatReader>,
    sample_rate: u32,
    channels: u16,
    buf: Vec<f32>,
    buf_pos: usize,
}

impl SymphoniaSource {
    fn open<P: AsRef<Path>>(path: P) -> Result<Self, RMusicError> {
        let path = path.as_ref();
        let src = std::fs::File::open(path)?;
        let mss = MediaSourceStream::new(Box::new(src), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let format = symphonia::default::get_probe()
            .format(&hint, mss, &FormatOptions::default(), &Default::default())
            .map_err(|e| RMusicError::Decode(format!("Probe error: {e}")))?;

        let format = format.format;
        let track = format
            .default_track()
            .ok_or_else(|| RMusicError::Decode("No default track".into()))?;

        let codec_params = track.codec_params.clone();
        let sample_rate = codec_params
            .sample_rate
            .ok_or_else(|| RMusicError::Decode("Unknown sample rate".into()))?;
        let channels = codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(2);

        let decoder = symphonia::default::get_codecs()
            .make(&codec_params, &DecoderOptions::default())
            .map_err(|e| RMusicError::Decode(format!("Decoder error: {e}")))?;

        Ok(Self {
            decoder,
            format,
            sample_rate,
            channels,
            buf: Vec::new(),
            buf_pos: 0,
        })
    }

    fn decode_next_packet(&mut self) -> Option<Vec<f32>> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return None,
            };
            if let Ok(audio_buf) = self.decoder.decode(&packet) {
                return Some(interleave(audio_buf));
            }
        }
    }
}

fn interleave(audio: AudioBufferRef) -> Vec<f32> {
    match audio {
        AudioBufferRef::F32(buf) => {
            let planes: Vec<&[f32]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::S32(buf) => {
            let planes: Vec<&[i32]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::S24(buf) => {
            let planes: Vec<&[symphonia::core::sample::i24]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::S16(buf) => {
            let planes: Vec<&[i16]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::S8(buf) => {
            let planes: Vec<&[i8]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::U32(buf) => {
            let planes: Vec<&[u32]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::U24(buf) => {
            let planes: Vec<&[symphonia::core::sample::u24]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::U16(buf) => {
            let planes: Vec<&[u16]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        AudioBufferRef::U8(buf) => {
            let planes: Vec<&[u8]> = buf.planes().planes().iter().map(|p| &**p).collect();
            interleave_planes(&planes, |s| (*s).into_sample())
        }
        _ => {
            Vec::new()
        }
    }
}

fn interleave_planes<T: Copy>(planes: &[&[T]], convert: fn(&T) -> f32) -> Vec<f32> {
    let len = planes.first().map(|p| p.len()).unwrap_or(0);
    let mut out = Vec::with_capacity(len * planes.len());
    for i in 0..len {
        for plane in planes {
            if let Some(s) = plane.get(i) {
                out.push(convert(s));
            }
        }
    }
    out
}

impl Source for SymphoniaSource {
    fn current_frame_len(&self) -> Option<usize> {
        Some(self.channels as usize)
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

impl Iterator for SymphoniaSource {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.buf_pos >= self.buf.len() {
            self.buf = self.decode_next_packet()?;
            self.buf_pos = 0;
            if self.buf.is_empty() {
                return None;
            }
        }
        let sample = self.buf[self.buf_pos];
        self.buf_pos += 1;
        Some(sample)
    }
}

use std::path::Path;

use symphonia::core::codecs::{CodecParameters, CODEC_TYPE_FLAC, CODEC_TYPE_MP3, CODEC_TYPE_NULL};
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::error::RMusicError;

#[derive(Debug)]
pub struct AudioFile {
    pub format: String,
    pub duration: f64,
    pub sample_rate: u32,
    pub channels: u16,
    pub total_samples: u64,
}

fn codec_name(params: &CodecParameters) -> String {
    match params.codec {
        CODEC_TYPE_NULL => "unknown".into(),
        CODEC_TYPE_MP3 => "MP3".into(),
        CODEC_TYPE_FLAC => "FLAC".into(),
        _ => "WAV(PCM)".into(),
    }
}

fn time_base_duration(params: &CodecParameters) -> f64 {
    if let Some(tb) = params.time_base {
        if let Some(n_frames) = params.n_frames {
            return n_frames as f64 * tb.numer as f64 / tb.denom as f64;
        }
    }
    0.0
}

impl AudioFile {
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, RMusicError> {
        let path = path.as_ref();
        let src = std::fs::File::open(path)?;
        let mss = MediaSourceStream::new(Box::new(src), Default::default());

        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }

        let format_opts = FormatOptions::default();
        let metadata_opts = MetadataOptions::default();

        let probed = symphonia::default::get_probe()
            .format(&hint, mss, &format_opts, &metadata_opts)
            .map_err(|e| RMusicError::Decode(format!("Failed to probe format: {e}")))?;

        let format = probed.format;
        let track = format
            .default_track()
            .ok_or_else(|| RMusicError::Decode("No default track found".into()))?;

        let codec_params = track.codec_params.clone();

        let sample_rate = codec_params
            .sample_rate
            .ok_or_else(|| RMusicError::Decode("Unknown sample rate".into()))?;

        let channels = codec_params
            .channels
            .map(|c| c.count() as u16)
            .unwrap_or(2);

        let duration = if let Some(n_frames) = codec_params.n_frames {
            n_frames as f64 / sample_rate as f64
        } else {
            time_base_duration(&codec_params)
        };

        let total_samples = codec_params
            .n_frames
            .unwrap_or(0)
            .saturating_mul(channels as u64);

        Ok(Self {
            format: codec_name(&codec_params),
            duration,
            sample_rate,
            channels,
            total_samples,
        })
    }
}

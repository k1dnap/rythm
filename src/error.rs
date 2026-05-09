use thiserror::Error;

#[derive(Error, Debug)]
#[allow(dead_code)]
pub enum RMusicError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Audio decode error: {0}")]
    Decode(String),

    #[error("Playback error: {0}")]
    Playback(String),

    #[error("No track loaded")]
    NoTrack,

    #[error("Playlist parse error: {0}")]
    Playlist(String),

    #[error("Unsupported format: {0}")]
    UnsupportedFormat(String),

    #[error("Terminal error: {0}")]
    Terminal(String),
}

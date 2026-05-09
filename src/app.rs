use std::sync::Arc;

use parking_lot::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::audio_engine::{MusicPlayer, ProgressInfo, SpectrumBins};
use crate::player::decoder::AudioFile;
use crate::playlist::PlaylistManager;
use crate::error::RMusicError;

const DEFAULT_VOLUME: f32 = 0.2;
const SPECTRUM_BINS_COUNT: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerState {
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMode {
    Normal,
    RepeatOne,
    RepeatAll,
    Shuffle,
}

impl PlayMode {
    pub fn next(&self) -> Self {
        match self {
            PlayMode::Normal => PlayMode::RepeatOne,
            PlayMode::RepeatOne => PlayMode::RepeatAll,
            PlayMode::RepeatAll => PlayMode::Shuffle,
            PlayMode::Shuffle => PlayMode::Normal,
        }
    }

    pub fn to_str(&self) -> &'static str {
        match self {
            PlayMode::Normal => "Normal",
            PlayMode::RepeatOne => "Repeat One",
            PlayMode::RepeatAll => "Repeat All",
            PlayMode::Shuffle => "Shuffle",
        }
    }

    pub fn to_symbol(&self) -> &'static str {
        match self {
            PlayMode::Normal => "→",
            PlayMode::RepeatOne => "🔁",
            PlayMode::RepeatAll => "🔄",
            PlayMode::Shuffle => "🔀",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub position: f64,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub player_state: PlayerState,
    pub play_mode: PlayMode,
    pub volume: f32,
    pub current_track: Option<TrackInfo>,
    pub playlist: Vec<String>,
    pub selected_index: usize,
    pub show_help: bool,
    pub spectrum_bins: Vec<f32>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            player_state: PlayerState::Stopped,
            play_mode: PlayMode::Normal,
            volume: DEFAULT_VOLUME,
            current_track: None,
            playlist: Vec::new(),
            selected_index: 0,
            show_help: false,
            spectrum_bins: vec![0.0; SPECTRUM_BINS_COUNT],
        }
    }
}

#[derive(Debug)]
pub enum PlayerCommand {
    Play(String),
    PlaySelected,
    PlayPause,
    Pause,
    Stop,
    VolumeUp,
    VolumeDown,
    NavigateUp,
    NavigateDown,
    ToggleHelp,
    TogglePlayMode,
    NextTrack,
    PreviousTrack,
    Quit,
}

pub struct App {
    player: MusicPlayer,
    state: Arc<RwLock<AppState>>,
    spectrum_handle: SpectrumBins,
}

impl App {
    pub async fn new(path: String) -> Result<Self, RMusicError> {
        let playlist = PlaylistManager::scan(&path).await.unwrap_or_default();
        let state = Arc::new(RwLock::new(AppState {
            playlist,
            ..Default::default()
        }));

        let player = MusicPlayer::new()?;
        let spectrum_handle = player.spectrum();

        Ok(Self {
            player,
            state,
            spectrum_handle,
        })
    }

    pub fn state(&self) -> parking_lot::RwLockReadGuard<'_, AppState> {
        self.state.read()
    }

    pub fn drain_progress(&mut self) {
        let mut latest: Option<ProgressInfo> = None;
        while let Some(p) = self.player.progress() {
            latest = Some(p);
        }

        let spec: Vec<f32> = self.spectrum_handle.read().clone();

        let mut state = self.state.write();
        if let Some(p) = latest {
            if let Some(ref mut track) = state.current_track {
                track.position = p.elapsed;
                track.duration = p.duration;
            }
            if p.is_finished {
                state.player_state = PlayerState::Stopped;
            }
        }
        state.spectrum_bins = spec;
    }

    pub async fn handle_command(&mut self, cmd: PlayerCommand) -> bool {
        match cmd {
            PlayerCommand::Quit => {
                self.player.stop();
                return false;
            }
            PlayerCommand::Play(path) => {
                self.play_track(path).await;
            }
            PlayerCommand::PlaySelected => {
                self.play_selected().await;
            }
            PlayerCommand::PlayPause => {
                self.handle_play_pause().await;
            }
            PlayerCommand::Pause => {
                self.pause();
            }
            PlayerCommand::Stop => {
                self.stop();
            }
            PlayerCommand::VolumeUp => {
                self.adjust_volume(0.01);
            }
            PlayerCommand::VolumeDown => {
                self.adjust_volume(-0.01);
            }
            PlayerCommand::NavigateUp => {
                self.navigate_up();
            }
            PlayerCommand::NavigateDown => {
                self.navigate_down();
            }
            PlayerCommand::ToggleHelp => {
                self.toggle_help();
            }
            PlayerCommand::TogglePlayMode => {
                self.toggle_play_mode();
            }
            PlayerCommand::NextTrack => {
                self.next_track().await;
            }
            PlayerCommand::PreviousTrack => {
                self.previous_track().await;
            }
        }
        true
    }

    fn toggle_play_mode(&mut self) {
        let mut state = self.state.write();
        state.play_mode = state.play_mode.next();
    }

    async fn next_track(&mut self) {
        let (mode, current_index, playlist) = {
            let state = self.state.read();
            (state.play_mode, state.selected_index, state.playlist.clone())
        };
        
        if playlist.is_empty() {
            return;
        }
        
        let next_index = match mode {
            PlayMode::Shuffle => {
                // 简单的伪随机数，使用时间戳
                let seed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as usize)
                    .unwrap_or(0);
                let next = (seed + current_index) % playlist.len();
                next
            }
            _ => {
                if current_index + 1 < playlist.len() {
                    current_index + 1
                } else {
                    0
                }
            }
        };
        
        if let Some(path) = playlist.get(next_index) {
            self.play_track_with_index(path.clone(), next_index).await;
        }
    }

    async fn previous_track(&mut self) {
        let (mode, current_index, playlist) = {
            let state = self.state.read();
            (state.play_mode, state.selected_index, state.playlist.clone())
        };
        
        if playlist.is_empty() {
            return;
        }
        
        let prev_index = match mode {
            PlayMode::Shuffle => {
                // 简单的伪随机数，使用时间戳
                let seed = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as usize)
                    .unwrap_or(0);
                let prev = (seed + current_index + 12345) % playlist.len();
                prev
            }
            _ => {
                if current_index > 0 {
                    current_index - 1
                } else {
                    playlist.len() - 1
                }
            }
        };
        
        if let Some(path) = playlist.get(prev_index) {
            self.play_track_with_index(path.clone(), prev_index).await;
        }
    }

    async fn handle_play_pause(&mut self) {
        let (action, idx_opt, path_opt) = {
            let state = self.state.read();
            match state.player_state {
                PlayerState::Playing => ("pause", None, None),
                PlayerState::Paused => ("resume", None, None),
                PlayerState::Stopped => {
                    let idx = state.selected_index;
                    let path = state.playlist.get(idx).cloned();
                    ("play", Some(idx), path)
                }
            }
        };

        match action {
            "pause" => self.pause(),
            "resume" => {
                self.player.resume();
                self.state.write().player_state = PlayerState::Playing;
            },
            "play" => {
                if let (Some(idx), Some(path)) = (idx_opt, path_opt) {
                    self.play_track_with_index(path, idx).await;
                }
            },
            _ => {}
        }
    }

    fn pause(&mut self) {
        self.player.pause();
        self.state.write().player_state = PlayerState::Paused;
    }

    fn stop(&mut self) {
        self.player.stop();
        self.state.write().player_state = PlayerState::Stopped;
    }

    fn adjust_volume(&mut self, delta: f32) {
        let v = self.player.adjust_volume(delta);
        self.state.write().volume = v;
    }

    fn navigate_up(&mut self) {
        let mut state = self.state.write();
        if state.selected_index > 0 {
            state.selected_index -= 1;
        }
    }

    fn navigate_down(&mut self) {
        let mut state = self.state.write();
        if state.selected_index + 1 < state.playlist.len() {
            state.selected_index += 1;
        }
    }

    fn toggle_help(&mut self) {
        let mut state = self.state.write();
        state.show_help = !state.show_help;
    }

    async fn play_selected(&mut self) {
        let (path, idx) = {
            let state = self.state.read();
            let idx = state.selected_index;
            let path = state.playlist.get(idx).cloned();
            (path, idx)
        };
        if let Some(path) = path {
            self.play_track_with_index(path, idx).await;
        }
    }

    async fn play_track(&mut self, path: String) {
        self.play_track_impl(path, None).await;
    }

    async fn play_track_with_index(&mut self, path: String, idx: usize) {
        self.play_track_impl(path, Some(idx)).await;
    }

    async fn play_track_impl(&mut self, path: String, update_index: Option<usize>) {
        let path_clone = path.clone();
        let metadata = tokio::task::spawn_blocking(move || AudioFile::open(&path_clone)).await;

        match metadata {
            Ok(Ok(audio)) => {
                let dur = audio.duration;
                match self.player.play_with_duration(&path, dur) {
                    Ok(()) => {
                        let title = filename(&path).to_string();
                        let mut s = self.state.write();
                        s.player_state = PlayerState::Playing;
                        if let Some(idx) = update_index {
                            s.selected_index = idx;
                        }
                        s.current_track = Some(TrackInfo {
                            title,
                            artist: String::new(),
                            duration: dur,
                            position: 0.0,
                        });
                    }
                    Err(e) => tracing::error!("play_with_duration failed: {e}"),
                }
            }
            Ok(Err(e)) => tracing::error!("Failed to probe file: {e}"),
            Err(e) => tracing::error!("Blocking task panicked: {e}"),
        }
    }
}

pub fn filename(path: &str) -> &str {
    path.rsplit_once(std::path::MAIN_SEPARATOR)
        .map(|(_, n)| n)
        .unwrap_or(path)
}

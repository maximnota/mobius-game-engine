//! Sound through kira. In a browser (Emscripten) there's no kira backend yet, so sounds load and
//! "play" silently there and games still run.

mod effects;
pub use effects::SoundEffect;

#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
use std::sync::{Arc, Mutex};

#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
use kira::{
	effect::Effect, info::Info, track::{TrackBuilder, TrackHandle}, Frame,
	AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
	sound::{PlaybackState, static_sound::{StaticSoundData, StaticSoundHandle}},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SoundId(pub(crate) usize);

/// One playing of a sound (from `play_sound_with`), to change or stop while it plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayingId(pub(crate) usize);

/// How to play a sound with `play_sound_with`.
#[derive(Clone, Copy, Debug)]
pub struct PlaySettings {
	/// 1 is as loud as the file; 0 is silent.
	pub volume: f32,
	/// 1 is normal speed (and pitch).
	pub speed: f32,
	pub looped: bool,
	/// Seconds into the sound to start from.
	pub from: f32,
}

impl Default for PlaySettings {
	fn default() -> Self {
		Self { volume: 1.0, speed: 1.0, looped: false, from: 0.0 }
	}
}

/// A sound file decoded and ready to add with `Engine::add_decoded_sound`. Decoding a long file
/// (music) takes a tenth of a second or more, so it can be done on another thread with
/// `decode_sound_file` instead of in the middle of a frame.
pub struct DecodedSound(
	#[cfg(all(feature = "sound", not(target_os = "emscripten")))] StaticSoundData,
);

/// Reads and decodes a sound file (any thread).
pub fn decode_sound_file(path: &std::path::Path) -> Result<DecodedSound, String> {
	#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
	{
		StaticSoundData::from_file(path).map(DecodedSound).map_err(|e| format!("Couldn't load sound {}: {e}", path.display()))
	}
	#[cfg(any(not(feature = "sound"), target_os = "emscripten"))]
	{
		let _ = path;
		Ok(DecodedSound())
	}
}

#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
fn decibels(volume: f32) -> Decibels {
	if volume <= 0.001 { Decibels::SILENCE } else { Decibels(20.0 * volume.log10()) }
}

#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
pub struct SoundManager {
    manager: AudioManager<DefaultBackend>,
    sounds: Vec<StaticSoundData>,
    playing: Vec<Option<StaticSoundHandle>>,
    /// The track of each of those that goes through effects, and what they're to do.
    through: Vec<Option<(TrackHandle, Vec<Arc<Mutex<SoundEffect>>>)>>,
}

/// An effect on a kira track, told what to do from the game's thread.
#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
struct OnTrack {
    wanted: Arc<Mutex<SoundEffect>>,
    working: effects::Working,
}

#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
impl Effect for OnTrack {
    fn init(&mut self, sample_rate: u32, _: usize) {
        self.on_change_sample_rate(sample_rate);
    }

    fn on_change_sample_rate(&mut self, sample_rate: u32) {
        self.working = effects::Working::new(self.working.now, sample_rate as f32);
    }

    fn on_start_processing(&mut self) {
        if let Ok(wanted) = self.wanted.try_lock() {
            self.working.now = *wanted;
        }
    }

    fn process(&mut self, input: &mut [Frame], _: f64, _: &Info) {
        for frame in input {
            let [left, right] = self.working.one([frame.left, frame.right]);
            *frame = Frame::new(left, right);
        }
    }
}

#[cfg(all(feature = "sound", not(target_os = "emscripten")))]
impl SoundManager {
    pub fn new() -> Result<SoundManager, String> {
        let manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
            .map_err(|e| format!("Couldn't start audio: {e}"))?;
        Ok(Self { manager, sounds: Vec::new(), playing: Vec::new(), through: Vec::new() })
    }

    ///Load a sound from a sound file, and get an id for it.
    pub fn load_sound(&mut self, path: &str) -> Result<SoundId, String> {
        let sound = StaticSoundData::from_file(crate::find_asset(path))
            .map_err(|e| format!("Couldn't load sound {path}: {e}"))?;
        Ok(self.push(sound))
    }

    pub fn add_sound(&mut self, bytes: &'static [u8], name: &str) -> Result<SoundId, String> {
        let sound = StaticSoundData::from_cursor(std::io::Cursor::new(bytes))
            .map_err(|e| format!("Couldn't load sound {name}: {e}"))?;
        Ok(self.push(sound))
    }

    pub fn add_decoded(&mut self, sound: DecodedSound) -> SoundId {
        self.push(sound.0)
    }

    fn push(&mut self, sound: StaticSoundData) -> SoundId {
        self.sounds.push(sound);
        SoundId(self.sounds.len() - 1)
    }

    ///Play a sound from id
    pub fn play_sound(&mut self, id: SoundId) {
        if let Err(e) = self.manager.play(self.sounds[id.0].clone()) {
            println!("Couldn't play sound: {e}");
        }
    }

    pub fn play_music(&mut self, id: SoundId, volume_db: f32) {
        let music = self.sounds[id.0].loop_region(..).volume(kira::Decibels(volume_db));
        if let Err(e) = self.manager.play(music) {
            println!("Couldn't play music: {e}");
        }
    }

    /// How long a sound is, in seconds.
    pub fn length(&self, id: SoundId) -> f32 {
        self.sounds.get(id.0).map_or(0.0, |s| s.duration().as_secs_f32())
    }

    pub fn play_sound_with(&mut self, id: SoundId, settings: PlaySettings, effects: &[SoundEffect]) -> Option<PlayingId> {
        let mut data = self.sounds.get(id.0)?.volume(decibels(settings.volume)).playback_rate(settings.speed.max(0.01) as f64);
        if settings.looped {
            data = data.loop_region(..);
        }
        if settings.from > 0.0 {
            data = data.start_position(settings.from as f64);
        }
        let wanted: Vec<_> = effects.iter().map(|e| Arc::new(Mutex::new(*e))).collect();
        let mut track = TrackBuilder::new();
        for (effect, wanted) in effects.iter().zip(&wanted) {
            track.add_built_effect(Box::new(OnTrack { wanted: wanted.clone(), working: effects::Working::new(*effect, 48000.0) }));
        }
        //(played as it is if there's no room for another track)
        let mut track = if effects.is_empty() { None } else { self.manager.add_sub_track(track).ok() };
        let handle = match &mut track {
            Some(track) => track.play(data),
            None => self.manager.play(data),
        };
        let handle = handle.map_err(|e| println!("Couldn't play sound: {e}")).ok()?;
        let through = track.map(|t| (t, wanted));
        //reuse the slot of one that's done
        let slot = self.playing.iter().position(|p| p.as_ref().is_none_or(|h| h.state() == PlaybackState::Stopped));
        match slot {
            Some(i) => {
                (self.playing[i], self.through[i]) = (Some(handle), through);
                Some(PlayingId(i))
            }
            None => {
                self.playing.push(Some(handle));
                self.through.push(through);
                Some(PlayingId(self.playing.len() - 1))
            }
        }
    }

    /// Changes what a sound goes through. False: not without playing it again.
    pub fn set_playing_effects(&mut self, id: PlayingId, effects: &[SoundEffect]) -> bool {
        let Some(Some((_, wanted))) = self.through.get(id.0) else { return effects.is_empty() };
        let now = |w: &Arc<Mutex<SoundEffect>>| *w.lock().unwrap();
        if wanted.len() != effects.len() || !wanted.iter().zip(effects).all(|(w, e)| now(w).like(e)) {
            return false;
        }
        for (w, e) in wanted.iter().zip(effects) {
            *w.lock().unwrap() = *e;
        }
        true
    }

    pub fn stop_playing(&mut self, id: PlayingId) {
        if let Some(Some(handle)) = self.playing.get_mut(id.0) {
            handle.stop(Tween::default());
        }
    }

    pub fn set_playing_volume(&mut self, id: PlayingId, volume: f32) {
        if let Some(Some(handle)) = self.playing.get_mut(id.0) {
            handle.set_volume(decibels(volume), Tween::default());
        }
    }

    pub fn set_playing_speed(&mut self, id: PlayingId, speed: f32) {
        if let Some(Some(handle)) = self.playing.get_mut(id.0) {
            handle.set_playback_rate(speed.max(0.01) as f64, Tween::default());
        }
    }

    pub fn is_playing(&self, id: PlayingId) -> bool {
        matches!(self.playing.get(id.0), Some(Some(h)) if h.state() != PlaybackState::Stopped)
    }

    /// Seconds into the sound.
    pub fn playing_position(&self, id: PlayingId) -> f32 {
        match self.playing.get(id.0) {
            Some(Some(h)) => h.position() as f32,
            _ => 0.0,
        }
    }

    pub fn stop_all(&mut self) {
        for handle in self.playing.iter_mut().flatten() {
            handle.stop(Tween::default());
        }
    }
}

/// The silent stand-in, in a browser or without the `sound` feature.
#[cfg(any(not(feature = "sound"), target_os = "emscripten"))]
pub struct SoundManager {
    count: usize,
}

#[cfg(any(not(feature = "sound"), target_os = "emscripten"))]
impl SoundManager {
    pub fn new() -> Result<SoundManager, String> {
        Ok(Self { count: 0 })
    }

    pub fn load_sound(&mut self, _path: &str) -> Result<SoundId, String> {
        self.count += 1;
        Ok(SoundId(self.count - 1))
    }

    pub fn add_sound(&mut self, _bytes: &'static [u8], _name: &str) -> Result<SoundId, String> {
        self.count += 1;
        Ok(SoundId(self.count - 1))
    }

    pub fn add_decoded(&mut self, _sound: DecodedSound) -> SoundId {
        self.count += 1;
        SoundId(self.count - 1)
    }

    pub fn play_sound(&mut self, _id: SoundId) {}

    pub fn play_music(&mut self, _id: SoundId, _volume_db: f32) {}

    pub fn length(&self, _id: SoundId) -> f32 {
        0.0
    }

    pub fn set_playing_effects(&mut self, _id: PlayingId, _effects: &[SoundEffect]) -> bool {
        true
    }

    pub fn play_sound_with(&mut self, _id: SoundId, _settings: PlaySettings, _effects: &[SoundEffect]) -> Option<PlayingId> {
        None
    }
    pub fn stop_playing(&mut self, _id: PlayingId) {}
    pub fn set_playing_volume(&mut self, _id: PlayingId, _volume: f32) {}
    pub fn set_playing_speed(&mut self, _id: PlayingId, _speed: f32) {}
    pub fn is_playing(&self, _id: PlayingId) -> bool {
        false
    }
    pub fn playing_position(&self, _id: PlayingId) -> f32 {
        0.0
    }
    pub fn stop_all(&mut self) {}
}

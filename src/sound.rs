use kira::{
	AudioManager, AudioManagerSettings, DefaultBackend,
	sound::static_sound::StaticSoundData,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SoundId(pub(crate) usize);

pub struct SoundManager {
    manager: AudioManager<DefaultBackend>,
    sounds: Vec<StaticSoundData>,
}
impl SoundManager {
    pub fn new() -> Result<SoundManager, String> {
        let manager = AudioManager::<DefaultBackend>::new(AudioManagerSettings::default())
            .map_err(|e| format!("Couldn't start audio: {e}"))?;
        Ok(Self { manager, sounds: Vec::new() })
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
}

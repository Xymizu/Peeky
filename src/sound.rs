use std::time::Duration;

use rodio::source::SineWave;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, Source};

/// Nada alarm berulang. Drop = berhenti. `None` kalau audio tak tersedia.
pub struct AlarmSound {
    _handle: MixerDeviceSink,
    player: Player,
}

impl AlarmSound {
    pub fn start() -> Option<Self> {
        let mut handle = DeviceSinkBuilder::open_default_sink().ok()?;
        handle.log_on_drop(false);
        let player = Player::connect_new(handle.mixer());
        let beep = SineWave::new(880.0)
            .take_duration(Duration::from_millis(350))
            .amplify(0.2)
            .repeat_infinite();
        player.append(beep);
        Some(Self {
            _handle: handle,
            player,
        })
    }
}

impl Drop for AlarmSound {
    fn drop(&mut self) {
        self.player.stop();
    }
}

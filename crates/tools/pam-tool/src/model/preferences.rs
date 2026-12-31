use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub loop_playback: bool,
    pub reverse: bool,
    pub autoplay: bool,
    pub keep_speed: bool,
    pub boundary: bool,
    pub speed_fps: Option<u32>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            loop_playback: true,
            reverse: false,
            autoplay: false,
            keep_speed: false,
            boundary: true,
            speed_fps: None,
        }
    }
}

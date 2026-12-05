//! The lights on the set (LT1-LT12): DMX fixtures through the output picked
//! in Settings and lights in Home Assistant, each from a thread of its own.

pub mod dmx;
pub mod home_assistant;

use serde::{Deserialize, Serialize};

use dmx::DmxSettings;
use home_assistant::HomeAssistantSettings;

/// What Settings holds for the lights (F31): the Home Assistant server and
/// the DMX output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightingSettings {
    /// Left out of the settings file while no server is set up.
    #[serde(default, skip_serializing_if = "is_default")]
    pub home_assistant: HomeAssistantSettings,
    /// Left out of the settings file while DMX is off and nothing is typed.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dmx: DmxSettings,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

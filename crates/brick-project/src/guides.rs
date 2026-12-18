//! The composition guides saved with the project (P12): the aspect ratio
//! the film is framed for, and which guides are drawn over camera images on
//! the Cinematography and Animation tabs (CT4, AT20).

use serde::{Deserialize, Serialize};

/// How dark the bars outside the aspect ratio guide are at first, and after
/// a double click on their slider.
pub const DEFAULT_SHADE: f32 = 0.7;

/// The aspect ratio the film is framed for, saved with the project (P12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AspectGuide {
    #[serde(rename = "4:3")]
    FourThree,
    #[serde(rename = "16:9")]
    SixteenNine,
    #[serde(rename = "1.85:1")]
    Flat,
    #[serde(rename = "2.39:1")]
    Scope,
}

impl AspectGuide {
    pub const ALL: [AspectGuide; 4] = [
        AspectGuide::FourThree,
        AspectGuide::SixteenNine,
        AspectGuide::Flat,
        AspectGuide::Scope,
    ];

    /// How the ratio is written. Ratios are not translated (L6).
    pub fn label(self) -> &'static str {
        match self {
            AspectGuide::FourThree => "4:3",
            AspectGuide::SixteenNine => "16:9",
            AspectGuide::Flat => "1.85:1",
            AspectGuide::Scope => "2.39:1",
        }
    }

    pub fn ratio(self) -> f32 {
        match self {
            AspectGuide::FourThree => 4.0 / 3.0,
            AspectGuide::SixteenNine => 16.0 / 9.0,
            AspectGuide::Flat => 1.85,
            AspectGuide::Scope => 2.39,
        }
    }
}

/// The composition guides, saved with the project (P12) and shared by the
/// Cinematography and Animation tabs (CT4, AT20).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guides {
    /// Whether the guides are shown at all.
    pub shown: bool,
    /// The aspect ratio the film is framed for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect: Option<AspectGuide>,
    /// How dark the bars outside the aspect ratio guide are, from 0 to 1,
    /// where they crop the picture (`crops`).
    pub shade: f32,
    pub thirds: bool,
    pub center: bool,
    /// The action safe and title safe areas.
    pub safe: bool,
}

impl Default for Guides {
    fn default() -> Self {
        Self {
            shown: false,
            aspect: None,
            shade: DEFAULT_SHADE,
            // Something shows when the guides are first turned on.
            thirds: true,
            center: false,
            safe: false,
        }
    }
}

impl Guides {
    /// The aspect ratio guide, while the guides are shown.
    pub fn framing(&self) -> Option<AspectGuide> {
        self.aspect.filter(|_| self.shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aspect_guides_are_saved_as_their_ratio() {
        #[derive(Serialize, Deserialize)]
        struct Conf {
            guide: AspectGuide,
        }
        for guide in AspectGuide::ALL {
            let text = toml::to_string(&Conf { guide }).unwrap();
            assert_eq!(text.trim(), format!("guide = \"{}\"", guide.label()));
            assert_eq!(toml::from_str::<Conf>(&text).unwrap().guide, guide);
        }
    }
}

//! The keyboard shortcuts and the commands they run (F10, F19, CT15, K2),
//! which the user can change in Settings (K3-K5).
//!
//! The shortcuts are kept in the egui context, so menus and tooltips deep in
//! a tab can name them without having them passed down.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use eframe::egui::{self, Key, Modifiers};

use crate::app::Tab;
use crate::firmware_keys;
use crate::mouths;
use brick_project::Mouth;

/// The most shortcuts a command can have (K3).
pub const MAX_SHORTCUTS: usize = 3;

/// Where a group of shortcuts works, as Help > Keyboard Shortcuts groups
/// them (F13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// The File menu, on every tab (F10).
    File,
    /// The Window menu, on every tab with a project open (F19).
    Window,
    /// The MOCO rig, wherever the user is (MC16).
    Rig,
    /// The Audio tab (AU12, AU13).
    Audio,
    /// The Lighting tab (LT8-LT10).
    Lighting,
    /// The Cinematography tab (CT15).
    Cinematography,
    /// The MOCO tab (MC4, MC6, MC7).
    Moco,
    /// The Animation tab (K2).
    Animation,
    /// The Export tab's preview (EX11).
    Export,
}

impl Group {
    pub const ALL: [Group; 9] = [
        Group::File,
        Group::Window,
        Group::Rig,
        Group::Audio,
        Group::Lighting,
        Group::Cinematography,
        Group::Moco,
        Group::Animation,
        Group::Export,
    ];

    pub fn title(self) -> String {
        match self {
            Group::File => t!("menu-file"),
            Group::Window => t!("menu-window"),
            Group::Rig => t!("shortcuts-rig"),
            Group::Audio => t!("tab-audio"),
            Group::Lighting => t!("tab-lighting"),
            Group::Cinematography => t!("tab-cinematography"),
            Group::Moco => t!("tab-moco"),
            Group::Animation => t!("tab-animation"),
            Group::Export => t!("tab-export"),
        }
    }

    /// Where the group's shortcuts work.
    pub fn scope(self) -> String {
        match self {
            Group::File => t!("shortcuts-file-scope"),
            Group::Window => t!("shortcuts-window-scope"),
            Group::Rig => t!("shortcuts-rig-scope"),
            Group::Audio => t!("shortcuts-audio-scope"),
            Group::Lighting => t!("shortcuts-lighting-scope"),
            Group::Cinematography => t!("shortcuts-cinematography-scope"),
            Group::Moco => t!("shortcuts-moco-scope"),
            Group::Animation => t!("shortcuts-animation-scope"),
            Group::Export => t!("shortcuts-export-scope"),
        }
    }

    /// Whether the group's shortcuts work on every tab, even while a text
    /// field has focus (F10, F19, MC16).
    pub fn everywhere(self) -> bool {
        matches!(self, Group::File | Group::Window | Group::Rig)
    }

    /// Whether shortcuts of the two groups can be pressed at the same time,
    /// so they cannot share a shortcut (K4). The tabs never overlap each
    /// other, so Enter can capture on both.
    fn overlaps(self, other: Group) -> bool {
        self == other || self.everywhere() || other.everywhere()
    }
}

/// Something a keyboard shortcut does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    NewProject,
    OpenProject,
    SaveProjectAs,
    CloseProject,
    Settings,
    Quit,
    /// Switch to a tab from the Window menu (F19).
    Tab(Tab),
    /// Go to the tab after, or before, the one shown (F19).
    NextTab,
    PreviousTab,
    /// Stop every motor of every MOCO rig at once (MC16).
    EmergencyStop,
    /// Play or stop the shot's audio on the Audio tab (AU12).
    PlayAudio,
    /// Move the Audio tab's playhead to the first frame, a frame back, a
    /// frame on, or the end of the shot's audio (AU13).
    AudioFirst,
    AudioPrevious,
    AudioNext,
    AudioLast,
    /// Undo or redo a change to the shot's audio (AU14).
    AudioUndo,
    AudioRedo,
    /// Remove the selected sound, move it a frame earlier or later, or
    /// deselect it (AU16).
    AudioRemove,
    AudioEarlier,
    AudioLater,
    AudioDeselect,
    /// Mark a mouth on the playhead's frame, or take its mark away (AU18).
    AudioMouth(Mouth),
    /// Pick the character above or below, whose mouths are marked (AU18).
    AudioPreviousCharacter,
    AudioNextCharacter,
    /// Select the sound of the lane above or below (AU16).
    AudioLaneAbove,
    AudioLaneBelow,
    /// Show or hide the X-sheet beside the Audio tab's details (AT48).
    AudioXSheet,
    /// Show or hide the notes beside the Audio tab's details (DT16).
    AudioNotes,
    /// Play or stop the lighting on the Lighting tab (LT9).
    PlayLighting,
    /// Move the Lighting tab's playhead to the first frame, a frame back, a
    /// frame on, or the end of the shot (LT9).
    LightingFirst,
    LightingPrevious,
    LightingNext,
    LightingLast,
    /// Undo or redo a change to the shot's lighting keys (LT10).
    LightingUndo,
    LightingRedo,
    /// Add a key for the selected light at the playhead (LT7).
    LightingAddKey,
    /// Remove the selected key, move it a frame earlier or later, or
    /// deselect it (LT7).
    LightingRemove,
    LightingEarlier,
    LightingLater,
    LightingDeselect,
    /// Select every key of the shot's lights (LT13).
    LightingSelectAll,
    /// Move the playhead to the selected light's previous or next key, or
    /// any light's without one selected (LT13).
    LightingPreviousKey,
    LightingNextKey,
    /// Select the light of the lane above or below (LT5).
    LightingLaneAbove,
    LightingLaneBelow,
    /// Show or hide the X-sheet beside the Lighting tab's details (AT48).
    LightingXSheet,
    /// Show or hide the notes beside the Lighting tab's details (DT16).
    LightingNotes,
    /// Play or stop the keys on the MOCO tab (MC6).
    PlayMoco,
    /// Move the MOCO tab's playhead to the first frame, a frame back, a
    /// frame on, or the end of the shot (MC6).
    MocoFirst,
    MocoPrevious,
    MocoNext,
    MocoLast,
    /// Undo or redo a change to the shot's MOCO keys (MC7).
    MocoUndo,
    MocoRedo,
    /// Add a key at the playhead (MC4).
    MocoAddKey,
    /// Key every motor where it is, at the playhead (MC14).
    MocoKeyAll,
    /// Send the rig to the playhead's frame (MC5).
    MocoMoveRig,
    /// Adjust the timeline position by one whole step (MC4).
    MocoIncrease,
    MocoDecrease,
    /// Move the selected key a frame earlier or later (MC4).
    MocoEarlier,
    MocoLater,
    /// Remove the selected key, or deselect it (MC4).
    MocoRemove,
    MocoDeselect,
    /// Select every key of the shot's axes (MC24).
    MocoSelectAll,
    /// Move the playhead to the previous or next key (MC6).
    MocoPreviousKey,
    MocoNextKey,
    /// Select the axis of the lane above or below (MC3).
    MocoLaneAbove,
    MocoLaneBelow,
    /// Show or hide the X-sheet beside the MOCO tab's details (AT48).
    MocoXSheet,
    /// Show or hide the notes beside the MOCO tab's details (DT16).
    MocoNotes,
    /// Capture a test shot on the Cinematography tab (CT15).
    CaptureTestShot,
    /// Show or hide the notes beside the Cinematography tab's viewer
    /// (DT16).
    CinematographyNotes,
    Capture,
    /// Capture this many frames one after another, 2 to 10, as the Capture
    /// menu does (F40, AT45).
    CaptureFrames(u8),
    /// Ask how many frames to capture one after another, as Capture >
    /// Custom does (F40, AT46).
    CaptureCustom,
    PlayStop,
    Previous,
    Next,
    First,
    Last,
    Live,
    Remove,
    /// Remove the frame before the capture point, the one last captured,
    /// when its shortcut is pressed twice in quick succession (AT39).
    RemovePrevious,
    /// Capture the selected frame again in its place, or stop replacing it
    /// (AT47).
    Replace,
    /// Hold the selected frame, or in live view the one last captured, one
    /// frame longer or shorter (AT22).
    LongerHold,
    ShorterHold,
    /// Make the timeline's frames wider or narrower (AT21).
    WiderFrames,
    NarrowerFrames,
    Overlay,
    /// Show onion skinning, stronger or fainter (AT8).
    StrongerOnion,
    FainterOnion,
    /// Show onion skinning at its default opacity (AT8).
    ResetOnion,
    Guides,
    Loop,
    /// Play only the last frames, or all of them (AT7).
    LastFrames,
    /// Play one more, or one fewer, of the last frames (AT7).
    MoreLastFrames,
    FewerLastFrames,
    HighRes,
    Timeline,
    XSheet,
    /// Show or hide the reference video (AU10, AU11).
    Reference,
    /// Show or hide the drawing panel (AT28).
    Drawing,
    /// Show or hide all the shot's drawings (AT29).
    Drawings,
    /// Show or hide the notes beside the viewer (DT16).
    Notes,
    /// Mute or unmute the audio of playback (AU8).
    Mute,
    Undo,
    Redo,
    /// Play or stop the Export tab's preview, and move it to the first
    /// frame, a frame back, a frame on, or the last frame (EX11).
    ExportPlay,
    ExportFirst,
    ExportPrevious,
    ExportNext,
    ExportLast,
}

impl Command {
    /// Every command, in the order Help > Keyboard Shortcuts and Settings
    /// list them.
    pub const ALL: [Command; 135] = [
        Command::NewProject,
        Command::OpenProject,
        Command::SaveProjectAs,
        Command::CloseProject,
        Command::Settings,
        Command::Quit,
        Command::Tab(Tab::Direct),
        Command::Tab(Tab::Audio),
        Command::Tab(Tab::Lighting),
        Command::Tab(Tab::Cinematography),
        Command::Tab(Tab::Moco),
        Command::Tab(Tab::Animation),
        Command::Tab(Tab::Export),
        Command::NextTab,
        Command::PreviousTab,
        Command::EmergencyStop,
        Command::PlayAudio,
        Command::AudioFirst,
        Command::AudioPrevious,
        Command::AudioNext,
        Command::AudioLast,
        Command::AudioUndo,
        Command::AudioRedo,
        Command::AudioRemove,
        Command::AudioEarlier,
        Command::AudioLater,
        Command::AudioDeselect,
        Command::AudioMouth(Mouth::Ai),
        Command::AudioMouth(Mouth::E),
        Command::AudioMouth(Mouth::O),
        Command::AudioMouth(Mouth::U),
        Command::AudioMouth(Mouth::Consonant),
        Command::AudioMouth(Mouth::Fv),
        Command::AudioMouth(Mouth::L),
        Command::AudioMouth(Mouth::Mbp),
        Command::AudioMouth(Mouth::Wq),
        Command::AudioMouth(Mouth::Rest),
        Command::AudioPreviousCharacter,
        Command::AudioNextCharacter,
        Command::AudioLaneAbove,
        Command::AudioLaneBelow,
        Command::AudioXSheet,
        Command::AudioNotes,
        Command::PlayLighting,
        Command::LightingFirst,
        Command::LightingPrevious,
        Command::LightingNext,
        Command::LightingLast,
        Command::LightingUndo,
        Command::LightingRedo,
        Command::LightingAddKey,
        Command::LightingRemove,
        Command::LightingEarlier,
        Command::LightingLater,
        Command::LightingDeselect,
        Command::LightingSelectAll,
        Command::LightingPreviousKey,
        Command::LightingNextKey,
        Command::LightingLaneAbove,
        Command::LightingLaneBelow,
        Command::LightingXSheet,
        Command::LightingNotes,
        Command::PlayMoco,
        Command::MocoFirst,
        Command::MocoPrevious,
        Command::MocoNext,
        Command::MocoLast,
        Command::MocoUndo,
        Command::MocoRedo,
        Command::MocoAddKey,
        Command::MocoKeyAll,
        Command::MocoMoveRig,
        Command::MocoIncrease,
        Command::MocoDecrease,
        Command::MocoEarlier,
        Command::MocoLater,
        Command::MocoRemove,
        Command::MocoDeselect,
        Command::MocoSelectAll,
        Command::MocoPreviousKey,
        Command::MocoNextKey,
        Command::MocoLaneAbove,
        Command::MocoLaneBelow,
        Command::MocoXSheet,
        Command::MocoNotes,
        Command::CaptureTestShot,
        Command::CinematographyNotes,
        Command::Capture,
        Command::CaptureFrames(2),
        Command::CaptureFrames(3),
        Command::CaptureFrames(4),
        Command::CaptureFrames(5),
        Command::CaptureFrames(6),
        Command::CaptureFrames(7),
        Command::CaptureFrames(8),
        Command::CaptureFrames(9),
        Command::CaptureFrames(10),
        Command::CaptureCustom,
        Command::PlayStop,
        Command::Previous,
        Command::Next,
        Command::First,
        Command::Last,
        Command::Live,
        Command::Remove,
        Command::RemovePrevious,
        Command::Replace,
        Command::LongerHold,
        Command::ShorterHold,
        Command::WiderFrames,
        Command::NarrowerFrames,
        Command::Overlay,
        Command::StrongerOnion,
        Command::FainterOnion,
        Command::ResetOnion,
        Command::Guides,
        Command::Loop,
        Command::LastFrames,
        Command::MoreLastFrames,
        Command::FewerLastFrames,
        Command::HighRes,
        Command::Timeline,
        Command::XSheet,
        Command::Reference,
        Command::Drawing,
        Command::Drawings,
        Command::Notes,
        Command::Mute,
        Command::Undo,
        Command::Redo,
        Command::ExportPlay,
        Command::ExportFirst,
        Command::ExportPrevious,
        Command::ExportNext,
        Command::ExportLast,
    ];

    pub fn group(self) -> Group {
        match self {
            Command::NewProject
            | Command::OpenProject
            | Command::SaveProjectAs
            | Command::CloseProject
            | Command::Settings
            | Command::Quit => Group::File,
            Command::Tab(_) | Command::NextTab | Command::PreviousTab => Group::Window,
            Command::EmergencyStop => Group::Rig,
            Command::PlayAudio
            | Command::AudioFirst
            | Command::AudioPrevious
            | Command::AudioNext
            | Command::AudioLast
            | Command::AudioUndo
            | Command::AudioRedo
            | Command::AudioRemove
            | Command::AudioEarlier
            | Command::AudioLater
            | Command::AudioDeselect
            | Command::AudioMouth(_)
            | Command::AudioPreviousCharacter
            | Command::AudioNextCharacter
            | Command::AudioLaneAbove
            | Command::AudioLaneBelow
            | Command::AudioXSheet
            | Command::AudioNotes => Group::Audio,
            Command::PlayLighting
            | Command::LightingFirst
            | Command::LightingPrevious
            | Command::LightingNext
            | Command::LightingLast
            | Command::LightingUndo
            | Command::LightingRedo
            | Command::LightingAddKey
            | Command::LightingRemove
            | Command::LightingEarlier
            | Command::LightingLater
            | Command::LightingDeselect
            | Command::LightingSelectAll
            | Command::LightingPreviousKey
            | Command::LightingNextKey
            | Command::LightingLaneAbove
            | Command::LightingLaneBelow
            | Command::LightingXSheet
            | Command::LightingNotes => Group::Lighting,
            Command::PlayMoco
            | Command::MocoFirst
            | Command::MocoPrevious
            | Command::MocoNext
            | Command::MocoLast
            | Command::MocoUndo
            | Command::MocoRedo
            | Command::MocoAddKey
            | Command::MocoKeyAll
            | Command::MocoMoveRig
            | Command::MocoIncrease
            | Command::MocoDecrease
            | Command::MocoEarlier
            | Command::MocoLater
            | Command::MocoRemove
            | Command::MocoDeselect
            | Command::MocoSelectAll
            | Command::MocoPreviousKey
            | Command::MocoNextKey
            | Command::MocoLaneAbove
            | Command::MocoLaneBelow
            | Command::MocoXSheet
            | Command::MocoNotes => Group::Moco,
            Command::CaptureTestShot | Command::CinematographyNotes => Group::Cinematography,
            Command::ExportPlay
            | Command::ExportFirst
            | Command::ExportPrevious
            | Command::ExportNext
            | Command::ExportLast => Group::Export,
            _ => Group::Animation,
        }
    }

    /// What the command does, as listed in Help > Keyboard Shortcuts and
    /// Settings.
    pub fn label(self) -> String {
        match self {
            Command::NewProject => t!("shortcut-new-project"),
            Command::OpenProject => t!("shortcut-open-project"),
            Command::SaveProjectAs => t!("shortcut-save-project-as"),
            Command::CloseProject => t!("shortcut-close-project"),
            Command::Settings => t!("app-settings-title"),
            Command::Quit => t!("menu-quit"),
            Command::Tab(tab) => t!("shortcut-switch-tab", tab = tab.title()),
            Command::NextTab => t!("shortcut-next-tab"),
            Command::PreviousTab => t!("shortcut-previous-tab"),
            Command::EmergencyStop => t!("moco-estop-hint"),
            Command::PlayAudio => t!("shortcut-play-audio"),
            Command::AudioFirst => t!("first-frame"),
            Command::AudioPrevious => t!("previous-frame"),
            Command::AudioNext => t!("next-frame"),
            Command::AudioLast => t!("shortcut-audio-last"),
            Command::AudioUndo => t!("undo"),
            Command::AudioRedo => t!("redo"),
            Command::AudioRemove => t!("shortcut-audio-remove"),
            Command::AudioEarlier => t!("shortcut-audio-earlier"),
            Command::AudioLater => t!("shortcut-audio-later"),
            Command::AudioDeselect => t!("shortcut-audio-deselect"),
            Command::AudioPreviousCharacter => t!("shortcut-audio-previous-character"),
            Command::AudioNextCharacter => t!("shortcut-audio-next-character"),
            Command::AudioLaneAbove => t!("shortcut-audio-lane-above"),
            Command::AudioLaneBelow => t!("shortcut-audio-lane-below"),
            Command::AudioMouth(mouth) => {
                t!("shortcut-audio-mouth", mouth = mouths::name(mouth))
            }
            Command::PlayLighting => t!("shortcut-play-lighting"),
            Command::LightingFirst => t!("first-frame"),
            Command::LightingPrevious => t!("previous-frame"),
            Command::LightingNext => t!("next-frame"),
            Command::LightingLast => t!("shortcut-lighting-last"),
            Command::LightingUndo => t!("undo"),
            Command::LightingRedo => t!("redo"),
            Command::LightingAddKey => t!("shortcut-lighting-add-key"),
            Command::LightingRemove => t!("shortcut-lighting-remove"),
            Command::LightingEarlier => t!("shortcut-lighting-earlier"),
            Command::LightingLater => t!("shortcut-lighting-later"),
            Command::LightingDeselect => t!("shortcut-lighting-deselect"),
            Command::LightingSelectAll | Command::MocoSelectAll => {
                t!("shortcut-lighting-select-all")
            }
            Command::LightingPreviousKey => t!("shortcut-lighting-previous-key"),
            Command::LightingNextKey => t!("shortcut-lighting-next-key"),
            Command::LightingLaneAbove => t!("shortcut-lighting-lane-above"),
            Command::LightingLaneBelow => t!("shortcut-lighting-lane-below"),
            Command::PlayMoco => t!("shortcut-play-moco"),
            Command::MocoFirst => t!("first-frame"),
            Command::MocoPrevious => t!("previous-frame"),
            Command::MocoNext => t!("next-frame"),
            Command::MocoLast => t!("shortcut-lighting-last"),
            Command::MocoUndo => t!("undo"),
            Command::MocoRedo => t!("redo"),
            Command::MocoIncrease => t!("shortcut-moco-increase"),
            Command::MocoDecrease => t!("shortcut-moco-decrease"),
            Command::MocoAddKey => t!("shortcut-moco-add-key"),
            Command::MocoKeyAll => t!("moco-key-all-hint"),
            Command::MocoMoveRig => t!("shortcut-moco-move-rig"),
            Command::MocoEarlier => t!("shortcut-moco-earlier"),
            Command::MocoLater => t!("shortcut-moco-later"),
            Command::MocoRemove => t!("shortcut-lighting-remove"),
            Command::MocoDeselect => t!("shortcut-moco-deselect"),
            Command::MocoPreviousKey => t!("shortcut-lighting-previous-key"),
            Command::MocoNextKey => t!("shortcut-lighting-next-key"),
            Command::MocoLaneAbove => t!("shortcut-moco-lane-above"),
            Command::MocoLaneBelow => t!("shortcut-moco-lane-below"),
            Command::CaptureTestShot => t!("shortcut-capture-test-shot"),
            Command::Capture => t!("shortcut-capture"),
            Command::CaptureFrames(count) => t!("shortcut-capture-frames", count = count),
            Command::CaptureCustom => t!("shortcut-capture-custom"),
            Command::PlayStop => t!("shortcut-play-stop"),
            Command::Previous => t!("previous-frame"),
            Command::Next => t!("next-frame"),
            Command::First => t!("first-frame"),
            Command::Last => t!("last-frame"),
            Command::Live => t!("return-to-live-view"),
            Command::Remove => t!("shortcut-remove-frame"),
            Command::RemovePrevious => t!("shortcut-remove-previous-frame"),
            Command::Replace => t!("shortcut-replace-frame"),
            Command::LongerHold => t!("shortcut-longer-hold"),
            Command::ShorterHold => t!("shortcut-shorter-hold"),
            Command::WiderFrames => t!("shortcut-wider-frames"),
            Command::NarrowerFrames => t!("shortcut-narrower-frames"),
            Command::Overlay => t!("shortcut-overlay"),
            Command::StrongerOnion => t!("shortcut-stronger-onion"),
            Command::FainterOnion => t!("shortcut-fainter-onion"),
            Command::ResetOnion => t!("shortcut-reset-onion"),
            Command::Guides => t!("shortcut-guides"),
            Command::Loop => t!("shortcut-loop"),
            Command::LastFrames => t!("shortcut-last-frames"),
            Command::MoreLastFrames => t!("shortcut-more-last-frames"),
            Command::FewerLastFrames => t!("shortcut-fewer-last-frames"),
            Command::HighRes => t!("shortcut-high-res"),
            Command::Timeline => t!("shortcut-timeline"),
            Command::XSheet
            | Command::AudioXSheet
            | Command::LightingXSheet
            | Command::MocoXSheet => t!("shortcut-xsheet"),
            Command::Reference => t!("shortcut-reference"),
            Command::Drawing => t!("shortcut-drawing"),
            Command::Drawings => t!("shortcut-drawings"),
            Command::Notes
            | Command::AudioNotes
            | Command::LightingNotes
            | Command::CinematographyNotes
            | Command::MocoNotes => t!("shortcut-notes"),
            Command::Mute => t!("shortcut-mute"),
            Command::Undo => t!("undo"),
            Command::Redo => t!("redo"),
            Command::ExportPlay => t!("shortcut-play-stop"),
            Command::ExportFirst => t!("first-frame"),
            Command::ExportPrevious => t!("previous-frame"),
            Command::ExportNext => t!("next-frame"),
            Command::ExportLast => t!("last-frame"),
        }
    }

    /// The name the command is saved under in the application settings
    /// (P11). Not translated (L6).
    pub(crate) fn id(self) -> &'static str {
        match self {
            Command::NewProject => "new-project",
            Command::OpenProject => "open-project",
            Command::SaveProjectAs => "save-project-as",
            Command::CloseProject => "close-project",
            Command::Settings => "settings",
            Command::Quit => "quit",
            Command::Tab(Tab::Direct) => "tab-direct",
            Command::Tab(Tab::Audio) => "tab-audio",
            Command::Tab(Tab::Lighting) => "tab-lighting",
            Command::Tab(Tab::Cinematography) => "tab-cinematography",
            Command::Tab(Tab::Moco) => "tab-moco",
            Command::Tab(Tab::Animation) => "tab-animation",
            Command::Tab(Tab::Export) => "tab-export",
            Command::NextTab => "next-tab",
            Command::PreviousTab => "previous-tab",
            Command::EmergencyStop => "emergency-stop",
            Command::PlayAudio => "play-audio",
            Command::AudioFirst => "audio-first-frame",
            Command::AudioPrevious => "audio-previous-frame",
            Command::AudioNext => "audio-next-frame",
            Command::AudioLast => "audio-end",
            Command::AudioUndo => "audio-undo",
            Command::AudioRedo => "audio-redo",
            Command::AudioRemove => "audio-remove",
            Command::AudioEarlier => "audio-earlier",
            Command::AudioLater => "audio-later",
            Command::AudioDeselect => "audio-deselect",
            Command::AudioMouth(Mouth::Ai) => "audio-mouth-ai",
            Command::AudioMouth(Mouth::E) => "audio-mouth-e",
            Command::AudioMouth(Mouth::O) => "audio-mouth-o",
            Command::AudioMouth(Mouth::U) => "audio-mouth-u",
            Command::AudioMouth(Mouth::Consonant) => "audio-mouth-consonant",
            Command::AudioMouth(Mouth::Fv) => "audio-mouth-fv",
            Command::AudioMouth(Mouth::L) => "audio-mouth-l",
            Command::AudioMouth(Mouth::Mbp) => "audio-mouth-mbp",
            Command::AudioMouth(Mouth::Wq) => "audio-mouth-wq",
            Command::AudioMouth(Mouth::Rest) => "audio-mouth-rest",
            Command::AudioPreviousCharacter => "audio-previous-character",
            Command::AudioNextCharacter => "audio-next-character",
            Command::AudioLaneAbove => "audio-lane-above",
            Command::AudioLaneBelow => "audio-lane-below",
            Command::AudioXSheet => "audio-xsheet",
            Command::AudioNotes => "audio-notes",
            Command::PlayLighting => "play-lighting",
            Command::LightingFirst => "lighting-first-frame",
            Command::LightingPrevious => "lighting-previous-frame",
            Command::LightingNext => "lighting-next-frame",
            Command::LightingLast => "lighting-end",
            Command::LightingUndo => "lighting-undo",
            Command::LightingRedo => "lighting-redo",
            Command::LightingAddKey => "lighting-add-key",
            Command::LightingRemove => "lighting-remove-key",
            Command::LightingEarlier => "lighting-earlier",
            Command::LightingLater => "lighting-later",
            Command::LightingDeselect => "lighting-deselect",
            Command::LightingSelectAll => "lighting-select-all",
            Command::LightingPreviousKey => "lighting-previous-key",
            Command::LightingNextKey => "lighting-next-key",
            Command::LightingLaneAbove => "lighting-lane-above",
            Command::LightingLaneBelow => "lighting-lane-below",
            Command::LightingXSheet => "lighting-xsheet",
            Command::LightingNotes => "lighting-notes",
            Command::PlayMoco => "play-moco",
            Command::MocoFirst => "moco-first-frame",
            Command::MocoPrevious => "moco-previous-frame",
            Command::MocoNext => "moco-next-frame",
            Command::MocoLast => "moco-end",
            Command::MocoUndo => "moco-undo",
            Command::MocoRedo => "moco-redo",
            Command::MocoIncrease => "moco-increase",
            Command::MocoDecrease => "moco-decrease",
            Command::MocoAddKey => "moco-add-key",
            Command::MocoKeyAll => "moco-key-all",
            Command::MocoMoveRig => "moco-move-rig",
            Command::MocoEarlier => "moco-earlier",
            Command::MocoLater => "moco-later",
            Command::MocoRemove => "moco-remove-key",
            Command::MocoDeselect => "moco-deselect",
            Command::MocoSelectAll => "moco-select-all",
            Command::MocoPreviousKey => "moco-previous-key",
            Command::MocoNextKey => "moco-next-key",
            Command::MocoLaneAbove => "moco-lane-above",
            Command::MocoLaneBelow => "moco-lane-below",
            Command::MocoXSheet => "moco-xsheet",
            Command::MocoNotes => "moco-notes",
            Command::CaptureTestShot => "capture-test-shot",
            Command::CinematographyNotes => "cinematography-notes",
            Command::Capture => "capture",
            Command::CaptureFrames(count) => match count {
                2 => "capture-2-frames",
                3 => "capture-3-frames",
                4 => "capture-4-frames",
                5 => "capture-5-frames",
                6 => "capture-6-frames",
                7 => "capture-7-frames",
                8 => "capture-8-frames",
                9 => "capture-9-frames",
                _ => "capture-10-frames",
            },
            Command::CaptureCustom => "capture-custom",
            Command::PlayStop => "play-stop",
            Command::Previous => "previous-frame",
            Command::Next => "next-frame",
            Command::First => "first-frame",
            Command::Last => "last-frame",
            Command::Live => "live-view",
            Command::Remove => "remove-frame",
            Command::RemovePrevious => "remove-previous-frame",
            Command::Replace => "replace-frame",
            Command::LongerHold => "longer-hold",
            Command::ShorterHold => "shorter-hold",
            Command::WiderFrames => "wider-frames",
            Command::NarrowerFrames => "narrower-frames",
            Command::Overlay => "overlay",
            Command::StrongerOnion => "stronger-onion",
            Command::FainterOnion => "fainter-onion",
            Command::ResetOnion => "reset-onion",
            Command::Guides => "guides",
            Command::Loop => "loop",
            Command::LastFrames => "last-frames",
            Command::MoreLastFrames => "more-last-frames",
            Command::FewerLastFrames => "fewer-last-frames",
            Command::HighRes => "high-res",
            Command::Timeline => "timeline",
            Command::XSheet => "xsheet",
            Command::Reference => "reference",
            Command::Drawing => "drawing",
            Command::Drawings => "drawings",
            Command::Notes => "notes",
            Command::Mute => "mute",
            Command::Undo => "undo",
            Command::Redo => "redo",
            Command::ExportPlay => "export-play-stop",
            Command::ExportFirst => "export-first-frame",
            Command::ExportPrevious => "export-previous-frame",
            Command::ExportNext => "export-next-frame",
            Command::ExportLast => "export-last-frame",
        }
    }

    /// Whether holding a shortcut down repeats the command.
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Command::Previous
                | Command::Next
                | Command::LongerHold
                | Command::ShorterHold
                | Command::WiderFrames
                | Command::NarrowerFrames
                | Command::MoreLastFrames
                | Command::FewerLastFrames
                | Command::StrongerOnion
                | Command::FainterOnion
                | Command::AudioPrevious
                | Command::AudioNext
                | Command::AudioEarlier
                | Command::AudioLater
                | Command::AudioLaneAbove
                | Command::AudioLaneBelow
                | Command::LightingPrevious
                | Command::LightingNext
                | Command::LightingEarlier
                | Command::LightingLater
                | Command::LightingPreviousKey
                | Command::LightingNextKey
                | Command::LightingLaneAbove
                | Command::LightingLaneBelow
                | Command::MocoPrevious
                | Command::MocoNext
                | Command::MocoPreviousKey
                | Command::MocoNextKey
                | Command::MocoLaneAbove
                | Command::MocoLaneBelow
                | Command::MocoIncrease
                | Command::MocoDecrease
                | Command::MocoEarlier
                | Command::MocoLater
                | Command::ExportPrevious
                | Command::ExportNext
        )
    }

    /// The shortcuts the command has until the user changes them (F10,
    /// F19, CT15, K2). Ctrl on Linux and Windows is Cmd on macOS.
    pub fn defaults(self) -> Vec<Shortcut> {
        let key = Shortcut::key;
        let command = |k| Shortcut::key(k).with_command();
        let control = |k| Shortcut {
            command: !cfg!(target_os = "macos"),
            ctrl: cfg!(target_os = "macos"),
            ..Shortcut::key(k)
        };
        match self {
            Command::NewProject => vec![command(Key::N)],
            Command::OpenProject => vec![command(Key::O)],
            Command::SaveProjectAs => vec![command(Key::S).with_shift()],
            Command::CloseProject => vec![command(Key::W)],
            Command::Settings => vec![command(Key::Comma)],
            Command::Quit => vec![command(Key::Q)],
            Command::Tab(tab) => {
                let digit = match tab {
                    Tab::Direct => Key::Num1,
                    Tab::Audio => Key::Num2,
                    Tab::Lighting => Key::Num3,
                    Tab::Cinematography => Key::Num4,
                    Tab::Moco => Key::Num5,
                    Tab::Animation => Key::Num6,
                    Tab::Export => Key::Num7,
                };
                vec![command(digit).with_shift()]
            }
            // As in browsers, with the Control key on macOS too.
            Command::NextTab => vec![control(Key::Tab)],
            Command::PreviousTab => vec![control(Key::Tab).with_shift()],
            // One key to hit in a hurry, and one for keyboards whose
            // function keys do something else.
            Command::EmergencyStop => vec![key(Key::F12), command(Key::Period)],
            Command::CaptureTestShot | Command::Capture => vec![key(Key::Enter)],
            // Alt and the digit of the count, 0 for 10, read by its place on
            // the keyboard, so a stray press of a digit never starts one
            // (F40).
            Command::CaptureFrames(count) => {
                let digit = match count {
                    2 => Key::Num2,
                    3 => Key::Num3,
                    4 => Key::Num4,
                    5 => Key::Num5,
                    6 => Key::Num6,
                    7 => Key::Num7,
                    8 => Key::Num8,
                    9 => Key::Num9,
                    _ => Key::Num0,
                };
                vec![key(digit).with_alt()]
            }
            Command::CaptureCustom => vec![key(Key::Enter).with_alt()],
            Command::PlayStop
            | Command::PlayAudio
            | Command::PlayLighting
            | Command::PlayMoco
            | Command::ExportPlay => vec![key(Key::Space)],
            Command::Previous
            | Command::AudioPrevious
            | Command::LightingPrevious
            | Command::MocoPrevious
            | Command::ExportPrevious => vec![key(Key::ArrowLeft)],
            Command::Next
            | Command::AudioNext
            | Command::LightingNext
            | Command::MocoNext
            | Command::ExportNext => vec![key(Key::ArrowRight)],
            Command::First
            | Command::AudioFirst
            | Command::LightingFirst
            | Command::MocoFirst
            | Command::ExportFirst => {
                vec![key(Key::Home)]
            }
            Command::Last
            | Command::AudioLast
            | Command::LightingLast
            | Command::MocoLast
            | Command::ExportLast => vec![key(Key::End)],
            Command::Live => vec![key(Key::Escape)],
            // The key labeled delete on a Mac keyboard is Backspace, which
            // on the Animation tab removes the previous frame instead.
            Command::AudioRemove | Command::LightingRemove | Command::MocoRemove
                if cfg!(target_os = "macos") =>
            {
                vec![key(Key::Delete), key(Key::Backspace)]
            }
            Command::Remove
            | Command::AudioRemove
            | Command::LightingRemove
            | Command::MocoRemove => vec![key(Key::Delete)],
            Command::RemovePrevious => vec![key(Key::Backspace)],
            Command::Replace | Command::MocoMoveRig => vec![key(Key::R)],
            Command::AudioEarlier | Command::LightingEarlier | Command::MocoEarlier => {
                vec![key(Key::ArrowLeft).with_alt()]
            }
            Command::AudioLater | Command::LightingLater | Command::MocoLater => {
                vec![key(Key::ArrowRight).with_alt()]
            }
            Command::AudioDeselect | Command::LightingDeselect | Command::MocoDeselect => {
                vec![key(Key::Escape)]
            }
            Command::AudioPreviousCharacter | Command::MocoIncrease => vec![key(Key::ArrowUp)],
            Command::AudioNextCharacter | Command::MocoDecrease => vec![key(Key::ArrowDown)],
            // In the order of the chart, as a keyboard's digits run.
            Command::AudioMouth(mouth) => vec![key(match mouth {
                Mouth::Ai => Key::Num1,
                Mouth::E => Key::Num2,
                Mouth::O => Key::Num3,
                Mouth::U => Key::Num4,
                Mouth::Consonant => Key::Num5,
                Mouth::Fv => Key::Num6,
                Mouth::L => Key::Num7,
                Mouth::Mbp => Key::Num8,
                Mouth::Wq => Key::Num9,
                Mouth::Rest => Key::Num0,
            })],
            Command::LightingAddKey | Command::MocoAddKey => vec![key(Key::K)],
            Command::MocoKeyAll => vec![key(Key::K).with_shift()],
            Command::LightingSelectAll | Command::MocoSelectAll => vec![command(Key::A)],
            Command::LightingPreviousKey | Command::MocoPreviousKey => {
                vec![key(Key::ArrowLeft).with_shift()]
            }
            Command::LightingNextKey | Command::MocoNextKey => {
                vec![key(Key::ArrowRight).with_shift()]
            }
            Command::Overlay => vec![key(Key::O)],
            Command::Guides => vec![key(Key::G)],
            Command::Loop => vec![key(Key::L)],
            // For controllers, and for the user to give shortcuts to.
            Command::AudioLaneAbove
            | Command::AudioLaneBelow
            | Command::LightingLaneAbove
            | Command::LightingLaneBelow
            | Command::MocoLaneAbove
            | Command::MocoLaneBelow
            | Command::LongerHold
            | Command::ShorterHold
            | Command::WiderFrames
            | Command::NarrowerFrames
            | Command::LastFrames
            | Command::MoreLastFrames
            | Command::FewerLastFrames
            | Command::StrongerOnion
            | Command::FainterOnion
            | Command::ResetOnion
            | Command::Drawings => Vec::new(),
            Command::HighRes => vec![key(Key::H)],
            Command::Timeline => vec![key(Key::T)],
            Command::XSheet
            | Command::AudioXSheet
            | Command::LightingXSheet
            | Command::MocoXSheet => vec![key(Key::X)],
            Command::Reference => vec![key(Key::V)],
            Command::Drawing => vec![key(Key::D)],
            Command::Notes
            | Command::AudioNotes
            | Command::LightingNotes
            | Command::CinematographyNotes
            | Command::MocoNotes => vec![key(Key::N)],
            Command::Mute => vec![key(Key::M)],
            Command::Undo | Command::AudioUndo | Command::LightingUndo | Command::MocoUndo => {
                vec![command(Key::Z)]
            }
            Command::Redo | Command::AudioRedo | Command::LightingRedo | Command::MocoRedo => {
                vec![command(Key::Z).with_shift()]
            }
        }
    }
}

/// The most keys, besides modifiers, a shortcut can hold together (K3).
pub const MAX_KEYS: usize = 3;

/// One key, or several held together, with the modifiers held with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    /// Ctrl on Linux and Windows, Cmd on macOS.
    pub command: bool,
    /// The Control key on macOS, where it is not [`Self::command`]. Always
    /// false elsewhere.
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The keys held together, in [`Key`] order with the unused places
    /// last, so the order they are pressed in does not matter.
    keys: [Option<Key>; MAX_KEYS],
}

impl Shortcut {
    pub const fn key(key: Key) -> Self {
        Self {
            command: false,
            ctrl: false,
            alt: false,
            shift: false,
            keys: [Some(key), None, None],
        }
    }

    pub const fn with_command(mut self) -> Self {
        self.command = true;
        self
    }

    pub const fn with_shift(mut self) -> Self {
        self.shift = true;
        self
    }

    pub const fn with_alt(mut self) -> Self {
        self.alt = true;
        self
    }

    /// The shortcut with `key` held too. Returns `None` when it already
    /// holds [`MAX_KEYS`] keys.
    pub fn with_key(mut self, key: Key) -> Option<Self> {
        if self.keys().any(|k| k == key) {
            return Some(self);
        }
        *self.keys.iter_mut().find(|k| k.is_none())? = Some(key);
        // Somes before Nones, each in key order.
        self.keys.sort_by_key(|k| (k.is_none(), *k));
        Some(self)
    }

    /// The keys held together, in [`Key`] order.
    pub fn keys(&self) -> impl Iterator<Item = Key> + '_ {
        self.keys.iter().flatten().copied()
    }

    /// Whether the shortcut's keys are all held down, so a long press of
    /// it can be told from a short one (AT46). Modifiers are not checked.
    pub fn held(&self, input: &egui::InputState) -> bool {
        let mut keys = self.keys().peekable();
        keys.peek().is_some() && keys.all(|key| input.key_down(key))
    }

    /// The key, when the shortcut holds only one.
    #[cfg(any(test, target_os = "macos"))]
    pub fn single_key(&self) -> Option<Key> {
        match self.keys {
            [Some(key), None, None] => Some(key),
            _ => None,
        }
    }

    /// The modifiers of a key press, with `key` as the only key held.
    /// Digits are read by their place on the keyboard, since Shift turns
    /// them into other characters (`!` for 1 on a US layout, other ones
    /// elsewhere) (F19).
    pub fn from_event(key: Key, physical_key: Option<Key>, modifiers: Modifiers) -> Self {
        let key = match physical_key {
            Some(digit) if is_digit(digit) => digit,
            _ => key,
        };
        let mac = cfg!(target_os = "macos");
        Self {
            command: if mac {
                modifiers.mac_cmd || modifiers.command
            } else {
                modifiers.ctrl || modifiers.command
            },
            ctrl: mac && modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
            keys: [Some(key), None, None],
        }
    }

    fn modifiers(self) -> Modifiers {
        Modifiers {
            alt: self.alt,
            ctrl: self.ctrl,
            shift: self.shift,
            mac_cmd: false,
            command: self.command,
        }
    }

    /// The shortcut as the platform shows it, for example `Ctrl+Shift+S`,
    /// `⇧⌘S`, `Ctrl+,`, or `A+S` for keys held together.
    pub fn format(self, ctx: &egui::Context) -> String {
        let modifiers = ctx.format_modifiers(self.modifiers());
        let keys = self.keys().map(key_label).collect::<Vec<_>>().join("+");
        match modifiers.as_str() {
            "" => keys,
            // Symbols such as ⇧⌘ run straight into the key.
            symbols if !symbols.is_ascii() => format!("{symbols}{keys}"),
            names => format!("{names}+{keys}"),
        }
    }

    /// Whether the shortcut can work while a text field has focus without
    /// taking a key from typing: it holds Ctrl (Cmd on macOS), Control, or
    /// Alt, or only function keys (K4).
    pub fn leaves_typing_alone(self) -> bool {
        self.command || self.ctrl || self.alt || self.keys().all(is_function_key)
    }

    /// Reads a shortcut written by [`Shortcut`]'s `Display`, such as
    /// `Command+Shift+S` or `A+S`. `Ctrl` is the Control key on macOS and
    /// the same as `Command` elsewhere.
    fn parse(text: &str) -> Option<Self> {
        let mut shortcut: Option<Self> = None;
        let mut modifiers = Self::key(Key::A);
        for part in text.split('+').map(str::trim) {
            match part {
                "Command" => modifiers.command = true,
                "Ctrl" if cfg!(target_os = "macos") => modifiers.ctrl = true,
                "Ctrl" => modifiers.command = true,
                "Alt" => modifiers.alt = true,
                "Shift" => modifiers.shift = true,
                name => {
                    let key = Key::from_name(name).filter(|key| !is_modifier(*key))?;
                    shortcut = Some(match shortcut {
                        None => Self::key(key),
                        Some(held) if held.keys().any(|k| k == key) => return None,
                        Some(held) => held.with_key(key)?,
                    });
                }
            }
        }
        let mut shortcut = shortcut?;
        shortcut.command = modifiers.command;
        shortcut.ctrl = modifiers.ctrl;
        shortcut.alt = modifiers.alt;
        shortcut.shift = modifiers.shift;
        Some(shortcut)
    }
}

/// How a shortcut is saved in the application settings (P11), for example
/// `Command+Shift+S` or `A+S`. Not translated (L6).
impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modifiers = [
            (self.command, "Command"),
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ];
        let names = modifiers
            .into_iter()
            .filter(|(held, _)| *held)
            .map(|(_, name)| name)
            .chain(self.keys().map(Key::name));
        for (index, name) in names.enumerate() {
            if index > 0 {
                f.write_str("+")?;
            }
            f.write_str(name)?;
        }
        Ok(())
    }
}

/// How a key is shown: its character where it types one, such as `,` or
/// `[`, and its name otherwise, such as `Space` or `Left`.
pub(crate) fn key_label(key: Key) -> &'static str {
    match key {
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        _ => {
            let symbol = key.symbol_or_name();
            if symbol.len() == 1 && symbol.is_ascii() && !symbol.starts_with(' ') {
                symbol
            } else {
                key.name()
            }
        }
    }
}

/// Whether the key is a modifier or lock key, which is never a key of a
/// shortcut: modifiers are held with keys (K3).
pub fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
            | Key::CapsLock
            | Key::NumLock
            | Key::ScrollLock
    )
}

fn is_digit(key: Key) -> bool {
    matches!(
        key,
        Key::Num0
            | Key::Num1
            | Key::Num2
            | Key::Num3
            | Key::Num4
            | Key::Num5
            | Key::Num6
            | Key::Num7
            | Key::Num8
            | Key::Num9
    )
}

fn is_function_key(key: Key) -> bool {
    let name = key.name();
    name.len() > 1 && name.starts_with('F') && name[1..].bytes().all(|b| b.is_ascii_digit())
}

/// Why a shortcut cannot be given to a command (K4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Another command that works at the same time has it.
    Taken(Command),
    /// The command works while typing, so the shortcut would take a key
    /// from text fields.
    Typing,
    /// The command already has the most shortcuts it can.
    Full,
    /// Controller firmware sends it (K10).
    Reserved,
}

impl Refusal {
    pub fn message(self, ctx: &egui::Context, shortcut: Shortcut) -> String {
        let keys = shortcut.format(ctx);
        match self {
            Refusal::Taken(other) => t!(
                "keymap-error-taken",
                shortcut = keys,
                command = other.label(),
                group = other.group().title()
            ),
            Refusal::Typing => t!("keymap-error-typing", shortcut = keys),
            Refusal::Full => t!("keymap-error-full", count = MAX_SHORTCUTS),
            Refusal::Reserved => t!("keymap-error-reserved", shortcut = keys),
        }
    }
}

/// The shortcuts of every command (K3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    pub controllers: crate::controllers::Controllers,
    /// The shortcuts of each command, in [`Command::ALL`] order.
    shortcuts: Vec<Vec<Shortcut>>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            controllers: Default::default(),
            shortcuts: Command::ALL.iter().map(|c| c.defaults()).collect(),
        }
    }
}

#[expect(
    clippy::expect_used,
    reason = "Command::ALL lists every command, which every_command_is_listed_once checks"
)]
fn index(command: Command) -> usize {
    Command::ALL
        .iter()
        .position(|c| *c == command)
        .expect("every command is listed")
}

impl Keymap {
    /// The command's shortcuts, the first one shown in menus (K5).
    pub fn get(&self, command: Command) -> &[Shortcut] {
        &self.shortcuts[index(command)]
    }

    /// Whether the command has the shortcuts it has by default.
    pub fn is_default(&self, command: Command) -> bool {
        self.get(command) == command.defaults()
    }

    /// Restore keyboard shortcuts without changing controller assignments.
    pub fn reset_shortcuts(&mut self) {
        self.shortcuts = Self::default().shortcuts;
    }

    /// Whether every command has its default shortcuts.
    pub fn all_default(&self) -> bool {
        self.shortcuts == Self::default().shortcuts
    }

    /// Gives the command back its default shortcuts, or changes nothing when
    /// another that works at the same time was given one of them, returned
    /// with why (K3, K4).
    pub fn reset(&mut self, command: Command) -> Result<(), (Shortcut, Refusal)> {
        let own = std::mem::take(&mut self.shortcuts[index(command)]);
        for shortcut in command.defaults() {
            if let Err(refusal) = self.add(command, shortcut) {
                self.shortcuts[index(command)] = own;
                return Err((shortcut, refusal));
            }
        }
        Ok(())
    }

    pub fn remove(&mut self, command: Command, shortcut: Shortcut) {
        self.shortcuts[index(command)].retain(|s| *s != shortcut);
    }

    /// Whether `shortcut` can be given to `command` (K4). A shortcut the
    /// command already has can always be given again.
    pub fn check(&self, command: Command, shortcut: Shortcut) -> Result<(), Refusal> {
        let own = self.get(command);
        if own.contains(&shortcut) {
            return Ok(());
        }
        if own.len() >= MAX_SHORTCUTS {
            return Err(Refusal::Full);
        }
        if firmware_keys::reserves(shortcut) {
            return Err(Refusal::Reserved);
        }
        if command.group().everywhere() && !shortcut.leaves_typing_alone() {
            return Err(Refusal::Typing);
        }
        let taken = Command::ALL.iter().find(|other| {
            **other != command
                && other.group().overlaps(command.group())
                && self.get(**other).contains(&shortcut)
        });
        match taken {
            Some(other) => Err(Refusal::Taken(*other)),
            None => Ok(()),
        }
    }

    /// Gives `shortcut` to `command` if [`Self::check`] allows it.
    pub fn add(&mut self, command: Command, shortcut: Shortcut) -> Result<(), Refusal> {
        self.check(command, shortcut)?;
        let own = &mut self.shortcuts[index(command)];
        if !own.contains(&shortcut) {
            own.push(shortcut);
        }
        Ok(())
    }

    /// The first command `wanted` accepts that has `shortcut`.
    pub fn find(&self, shortcut: Shortcut, wanted: impl Fn(Command) -> bool) -> Option<Command> {
        Command::ALL
            .iter()
            .copied()
            .find(|command| wanted(*command) && self.get(*command).contains(&shortcut))
    }

    /// Whether a shortcut of the command, or the key controller firmware
    /// sends for it (K10), is held down.
    pub fn held(&self, command: Command, input: &egui::InputState) -> bool {
        let firmware = firmware_keys::of(command).map(firmware_keys::FirmwareKey::shortcut);
        self.get(command)
            .iter()
            .chain(&firmware)
            .any(|shortcut| shortcut.held(input))
    }

    /// Removes the key presses of the shortcuts `wanted` accepts, and of the
    /// keys controller firmware sends for them (K10), from `input`, and
    /// returns their commands in order, with whether the key was held down
    /// and repeated.
    pub fn consume(
        &self,
        input: &mut egui::InputState,
        wanted: impl Fn(Command, Shortcut) -> bool,
    ) -> Vec<(Command, bool)> {
        let mut found = Vec::new();
        let held: Vec<Key> = input
            .keys_down
            .iter()
            .copied()
            .filter(|key| !is_modifier(*key))
            .collect();
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
            } = event
            else {
                return true;
            };
            if is_modifier(*key) {
                return true;
            }
            if let Some(firmware) = firmware_keys::pressed(*key, *physical_key, *modifiers) {
                let shortcut = firmware.shortcut();
                let mut commands = firmware.commands.iter().copied();
                let command = commands.find(|command| wanted(*command, shortcut));
                found.extend(command.map(|command| (command, *repeat)));
                return command.is_none();
            }
            let single = Shortcut::from_event(*key, *physical_key, *modifiers);
            // The keys held with it make a shortcut of keys held together,
            // and failing that the key counts on its own, so holding an
            // unrelated key never blocks a shortcut (K3).
            let together = held
                .iter()
                .try_fold(single, |shortcut, held| shortcut.with_key(*held))
                .filter(|together| *together != single);
            let command = together
                .into_iter()
                .chain([single])
                .find_map(|shortcut| self.find(shortcut, |command| wanted(command, shortcut)));
            match command {
                Some(command) => {
                    found.push((command, *repeat));
                    false
                }
                None => true,
            }
        });
        found
    }

    /// Takes the shortcuts of `group` pressed out of `input` and returns
    /// their commands in order. A key held down repeats only the commands
    /// that do.
    pub fn pressed(&self, input: &mut egui::InputState, group: Group) -> Vec<Command> {
        self.consume(input, |command, _| command.group() == group)
            .into_iter()
            .filter(|(command, repeat)| !repeat || command.repeats())
            .map(|(command, _)| command)
            .collect()
    }

    /// Reads the shortcuts saved in the application settings (P11). A
    /// command that is not saved has its defaults, and a shortcut that
    /// cannot be read or given to the command is left out. A saved shortcut
    /// that became the default of a command that is not saved stays with the
    /// command the user gave it to.
    pub fn from_config(config: &BTreeMap<String, Vec<String>>) -> Self {
        let mut keymap = Self::default();
        let saved: Vec<(Command, &Vec<String>)> = Command::ALL
            .iter()
            .filter_map(|command| Some((*command, config.get(command.id())?)))
            .collect();
        // Cleared first, so a command can take a default of one listed
        // after it.
        for (command, _) in &saved {
            keymap.shortcuts[index(*command)].clear();
        }
        for (command, shortcuts) in saved {
            for shortcut in shortcuts.iter().filter_map(|s| Shortcut::parse(s)) {
                while let Err(Refusal::Taken(other)) = keymap.check(command, shortcut)
                    && !config.contains_key(other.id())
                {
                    keymap.remove(other, shortcut);
                }
                let _ = keymap.add(command, shortcut);
            }
        }
        keymap
    }

    /// The shortcuts to save in the application settings: only those of
    /// commands the user changed, so changed defaults reach everyone else.
    pub fn to_config(&self) -> BTreeMap<String, Vec<String>> {
        Command::ALL
            .iter()
            .filter(|command| !self.is_default(**command))
            .map(|command| {
                let saved = self
                    .get(*command)
                    .iter()
                    .map(std::string::ToString::to_string)
                    .collect();
                (command.id().to_owned(), saved)
            })
            .collect()
    }
}

/// A clipboard command, from Ctrl+C, Ctrl+X, and Ctrl+V (Cmd on macOS),
/// which the system sends as such rather than as keys (AT40, LT15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clip {
    Copy,
    Cut,
    Paste(String),
}

/// Takes the clipboard commands out of `input`.
pub fn take_clips(input: &mut egui::InputState) -> Vec<Clip> {
    let mut clips = Vec::new();
    input.events.retain(|event| {
        let clip = match event {
            egui::Event::Copy => Clip::Copy,
            egui::Event::Cut => Clip::Cut,
            egui::Event::Paste(text) => Clip::Paste(text.clone()),
            _ => return true,
        };
        clips.push(clip);
        false
    });
    clips
}

fn id() -> egui::Id {
    egui::Id::unique("brick_keymap")
}

/// Makes `keymap` the shortcuts the program reads and shows.
pub fn install(ctx: &egui::Context, keymap: Keymap) {
    ctx.data_mut(|data| data.insert_temp(id(), Arc::new(keymap)));
}

/// The shortcuts the program reads and shows: the defaults until
/// [`install`] is called.
pub fn current(ctx: &egui::Context) -> Arc<Keymap> {
    ctx.data(|data| data.get_temp::<Arc<Keymap>>(id()))
        .unwrap_or_default()
}

/// A command's shortcuts as text, for example `Delete, Backspace`, or
/// `None` when it has none.
pub fn format(ctx: &egui::Context, command: Command) -> Option<String> {
    let keymap = current(ctx);
    let shortcuts = keymap.get(command);
    (!shortcuts.is_empty()).then(|| {
        shortcuts
            .iter()
            .map(|s| s.format(ctx))
            .collect::<Vec<_>>()
            .join(", ")
    })
}

/// A tooltip naming the command's shortcuts after `text` (AT14, CT15, K5).
pub fn hint(ctx: &egui::Context, command: Command, text: impl Into<String>) -> String {
    let text = text.into();
    match format(ctx, command) {
        Some(shortcut) => t!("shortcut-hint", action = text, shortcut = shortcut),
        None => text,
    }
}

/// The command's first shortcut as a menu or the project picker (P2) shows
/// it, or nothing (K5). The macOS menu bar shows its own.
pub fn menu_text(ctx: &egui::Context, command: Command) -> String {
    current(ctx)
        .get(command)
        .first()
        .map(|s| s.format(ctx))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_is_listed_once() {
        let all = Command::ALL;
        for (i, command) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(command), "{command:?} twice");
        }
        for tab in Tab::ALL {
            assert!(all.contains(&Command::Tab(tab)));
        }
        let mut ids: Vec<_> = all.iter().map(|c| c.id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
    }

    #[test]
    fn defaults_follow_the_spec() {
        let keymap = Keymap::default();
        let find = |shortcut| keymap.find(shortcut, |_| true);
        assert_eq!(
            find(Shortcut::key(Key::N).with_command()),
            Some(Command::NewProject)
        );
        assert_eq!(
            find(Shortcut::key(Key::Num3).with_command().with_shift()),
            Some(Command::Tab(Tab::Lighting))
        );
        assert_eq!(
            find(Shortcut::key(Key::Num5).with_command().with_shift()),
            Some(Command::Tab(Tab::Moco))
        );
        assert_eq!(
            find(Shortcut::key(Key::Num6).with_command().with_shift()),
            Some(Command::Tab(Tab::Animation))
        );
        // The MOCO tab plays, steps, and keys as the Lighting tab does (MC4,
        // MC6).
        let moco = |shortcut| keymap.find(shortcut, |c| c.group() == Group::Moco);
        assert_eq!(moco(Shortcut::key(Key::Space)), Some(Command::PlayMoco));
        assert_eq!(moco(Shortcut::key(Key::K)), Some(Command::MocoAddKey));
        assert_eq!(
            moco(Shortcut::key(Key::K).with_shift()),
            Some(Command::MocoKeyAll)
        );
        assert_eq!(
            moco(Shortcut::key(Key::ArrowRight).with_shift()),
            Some(Command::MocoNextKey)
        );
        // The Lighting tab plays, steps, and keys as the Audio tab does
        // (LT7, LT9).
        let lighting = |shortcut| keymap.find(shortcut, |c| c.group() == Group::Lighting);
        assert_eq!(
            lighting(Shortcut::key(Key::Space)),
            Some(Command::PlayLighting)
        );
        assert_eq!(
            lighting(Shortcut::key(Key::K)),
            Some(Command::LightingAddKey)
        );
        assert_eq!(
            lighting(Shortcut::key(Key::ArrowRight).with_alt()),
            Some(Command::LightingLater)
        );
        assert_eq!(
            lighting(Shortcut::key(Key::ArrowRight).with_shift()),
            Some(Command::LightingNextKey)
        );
        assert_eq!(
            lighting(Shortcut::key(Key::A).with_command()),
            Some(Command::LightingSelectAll)
        );
        // Undo and redo work on both the Animation and the Audio tab.
        let redo = Shortcut::key(Key::Z).with_command().with_shift();
        assert_eq!(
            keymap.find(redo, |c| c.group() == Group::Animation),
            Some(Command::Redo)
        );
        assert_eq!(
            keymap.find(redo, |c| c.group() == Group::Audio),
            Some(Command::AudioRedo)
        );
        // Space plays on both the Animation and the Audio tab.
        let space = Shortcut::key(Key::Space);
        assert_eq!(
            keymap.find(space, |c| c.group() == Group::Animation),
            Some(Command::PlayStop)
        );
        assert_eq!(
            keymap.find(space, |c| c.group() == Group::Audio),
            Some(Command::PlayAudio)
        );
        // The arrows step on both tabs.
        assert_eq!(
            keymap.find(Shortcut::key(Key::ArrowLeft), |c| c.group() == Group::Audio),
            Some(Command::AudioPrevious)
        );
        assert_eq!(
            keymap.find(Shortcut::key(Key::End), |c| c.group() == Group::Audio),
            Some(Command::AudioLast)
        );
        assert_eq!(
            find(Shortcut::key(Key::Num2).with_command().with_shift()),
            Some(Command::Tab(Tab::Audio))
        );
        assert_eq!(find(Shortcut::key(Key::M)), Some(Command::Mute));
        assert_eq!(find(Shortcut::key(Key::V)), Some(Command::Reference));
        // Enter captures on both tabs.
        assert_eq!(
            keymap.find(Shortcut::key(Key::Enter), |c| c.group()
                == Group::Cinematography),
            Some(Command::CaptureTestShot)
        );
        assert_eq!(
            keymap.find(Shortcut::key(Key::Enter), |c| c.group() == Group::Animation),
            Some(Command::Capture)
        );
        assert_eq!(find(Shortcut::key(Key::A)), None);
    }

    #[test]
    fn defaults_can_be_given_back() {
        // Every default would pass the rules a user's shortcut must follow.
        let mut keymap = Keymap::default();
        for command in Command::ALL {
            keymap.shortcuts[index(command)].clear();
        }
        for command in Command::ALL {
            for shortcut in command.defaults() {
                assert_eq!(keymap.add(command, shortcut), Ok(()), "{command:?}");
            }
        }
        assert!(keymap.all_default());
    }

    #[test]
    fn digits_follow_their_place_on_the_keyboard() {
        let shift_command = Modifiers::COMMAND.plus(Modifiers::SHIFT);
        // Shift+1 types `!` on a US layout.
        let pressed = Shortcut::from_event(Key::Exclamationmark, Some(Key::Num1), shift_command);
        assert_eq!(
            pressed,
            Shortcut::key(Key::Num1).with_command().with_shift()
        );
        // Letters follow the layout, not their place.
        let pressed = Shortcut::from_event(Key::A, Some(Key::Q), Modifiers::COMMAND);
        assert_eq!(pressed, Shortcut::key(Key::A).with_command());
    }

    #[test]
    fn a_command_takes_up_to_three_shortcuts() {
        let mut keymap = Keymap::default();
        let play = Command::PlayStop;
        assert_eq!(keymap.add(play, Shortcut::key(Key::K)), Ok(()));
        assert_eq!(keymap.add(play, Shortcut::key(Key::P)), Ok(()));
        assert_eq!(keymap.add(play, Shortcut::key(Key::J)), Err(Refusal::Full));
        assert_eq!(keymap.get(play).len(), MAX_SHORTCUTS);
        let animation = |c: Command| c.group() == Group::Animation;
        for key in [Key::Space, Key::K, Key::P] {
            assert_eq!(keymap.find(Shortcut::key(key), animation), Some(play));
        }
        keymap.remove(play, Shortcut::key(Key::Space));
        assert_eq!(keymap.find(Shortcut::key(Key::Space), animation), None);
        assert_eq!(keymap.reset(play), Ok(()));
        assert!(keymap.is_default(play));
    }

    /// K4: resetting a command never takes a shortcut the user gave another
    /// since, nor leaves both with it.
    #[test]
    fn resetting_refuses_a_default_given_to_another_command() {
        let mut keymap = Keymap::default();
        let l = Shortcut::key(Key::L);
        let own = Shortcut::key(Key::J);
        keymap.remove(Command::Loop, l);
        keymap.add(Command::Loop, own).unwrap();
        keymap.add(Command::PlayStop, l).unwrap();
        assert_eq!(
            keymap.reset(Command::Loop),
            Err((l, Refusal::Taken(Command::PlayStop)))
        );
        assert_eq!(keymap.get(Command::Loop), [own]);
        keymap.remove(Command::PlayStop, l);
        assert_eq!(keymap.reset(Command::Loop), Ok(()));
        assert_eq!(keymap.get(Command::Loop), [l]);
    }

    #[test]
    fn shortcuts_are_never_shared_where_both_work() {
        let mut keymap = Keymap::default();
        // Taken on the same tab.
        assert_eq!(
            keymap.add(Command::Loop, Shortcut::key(Key::Space)),
            Err(Refusal::Taken(Command::PlayStop))
        );
        // A File menu shortcut works on every tab.
        let undo = Shortcut::key(Key::Z).with_command();
        assert!(matches!(
            keymap.add(Command::Quit, undo),
            Err(Refusal::Taken(Command::Undo | Command::AudioUndo))
        ));
        let new = Shortcut::key(Key::N).with_command();
        assert_eq!(
            keymap.add(Command::Undo, new),
            Err(Refusal::Taken(Command::NewProject))
        );
        // The tabs never work at the same time.
        assert_eq!(
            keymap.add(Command::CaptureTestShot, Shortcut::key(Key::Space)),
            Ok(())
        );
    }

    #[test]
    fn the_keys_of_controller_firmware_are_never_given() {
        let undo = firmware_keys::of(Command::Undo).unwrap().shortcut();
        let mut keymap = Keymap::default();
        assert_eq!(keymap.add(Command::Loop, undo), Err(Refusal::Reserved));
        let together = undo.with_key(Key::R).unwrap();
        assert_eq!(keymap.add(Command::Loop, together), Err(Refusal::Reserved));
        // Those firmware does not send are free.
        let free = Shortcut {
            alt: true,
            ..Shortcut::key(Key::R).with_command().with_shift()
        };
        assert_eq!(keymap.add(Command::Loop, free), Ok(()));
    }

    #[test]
    fn shortcuts_on_every_tab_leave_typing_alone() {
        let mut keymap = Keymap::default();
        assert_eq!(
            keymap.add(Command::Quit, Shortcut::key(Key::Q)),
            Err(Refusal::Typing)
        );
        assert_eq!(
            keymap.add(Command::Quit, Shortcut::key(Key::Q).with_shift()),
            Err(Refusal::Typing)
        );
        assert_eq!(keymap.add(Command::Quit, Shortcut::key(Key::F9)), Ok(()));
        let mut alt = Shortcut::key(Key::Q);
        alt.alt = true;
        assert_eq!(keymap.add(Command::Settings, alt), Ok(()));
        assert!(!is_function_key(Key::F));
    }

    #[test]
    fn saved_shortcuts_are_read_back() {
        let mut keymap = Keymap::default();
        keymap.remove(Command::Loop, Shortcut::key(Key::L));
        keymap
            .add(Command::PlayStop, Shortcut::key(Key::K))
            .unwrap();
        let mut alt = Shortcut::key(Key::Num7).with_command();
        alt.alt = true;
        keymap.add(Command::Tab(Tab::Export), alt).unwrap();

        let config = keymap.to_config();
        assert_eq!(config.len(), 3, "only changed commands are saved");
        assert_eq!(config["play-stop"], ["Space", "K"]);
        assert_eq!(config["loop"], Vec::<String>::new());
        assert_eq!(config["tab-export"], ["Command+Shift+7", "Command+Alt+7"]);
        assert_eq!(Keymap::from_config(&config), keymap);
    }

    #[test]
    fn unreadable_or_refused_saved_shortcuts_are_left_out() {
        let config = BTreeMap::from([
            (
                "play-stop".to_owned(),
                vec!["Hyper+K".to_owned(), "Banana".to_owned(), "K".to_owned()],
            ),
            // K is taken by the command saved above.
            ("loop".to_owned(), vec!["K".to_owned()]),
            ("no-such-command".to_owned(), vec!["J".to_owned()]),
        ]);
        let keymap = Keymap::from_config(&config);
        assert_eq!(keymap.get(Command::PlayStop), [Shortcut::key(Key::K)]);
        assert!(keymap.get(Command::Loop).is_empty());
        assert!(keymap.is_default(Command::Undo));
    }

    #[test]
    fn a_saved_shortcut_wins_over_a_default_added_since() {
        // Enter is a default of Capture, which was not changed.
        let config = BTreeMap::from([("loop".to_owned(), vec!["Enter".to_owned()])]);
        let keymap = Keymap::from_config(&config);
        let enter = Shortcut::key(Key::Enter);
        assert_eq!(keymap.get(Command::Loop), [enter]);
        assert!(!keymap.get(Command::Capture).contains(&enter));
    }

    #[test]
    fn hints_name_every_shortcut() {
        let ctx = egui::Context::default();
        crate::ui_test::run(&ctx, egui::RawInput::default(), |ui| {
            let ctx = ui.ctx();
            let mut keymap = Keymap::default();
            keymap.add(Command::Loop, Shortcut::key(Key::K)).unwrap();
            install(ctx, keymap);
            assert_eq!(
                hint(ctx, Command::Loop, "Loop"),
                t!("shortcut-hint", action = "Loop", shortcut = "L, K")
            );
            assert_eq!(menu_text(ctx, Command::Loop), "L");
            let mut keymap = Keymap::default();
            keymap.remove(Command::Loop, Shortcut::key(Key::L));
            install(ctx, keymap);
            assert_eq!(hint(ctx, Command::Loop, "Loop"), "Loop");
            assert_eq!(menu_text(ctx, Command::Loop), "");
        });
    }

    #[test]
    fn keys_held_together_are_one_shortcut() {
        let a_s = Shortcut::key(Key::S).with_key(Key::A).unwrap();
        // The order they are pressed in does not matter.
        assert_eq!(a_s, Shortcut::key(Key::A).with_key(Key::S).unwrap());
        assert_eq!(a_s.keys().collect::<Vec<_>>(), [Key::A, Key::S]);
        assert_eq!(a_s.single_key(), None);
        assert_eq!(a_s.with_key(Key::A), Some(a_s));
        let three = a_s.with_key(Key::D).unwrap();
        assert_eq!(three.with_key(Key::F), None, "at most {MAX_KEYS} keys");

        // Saved and read back, modifiers first.
        let saved = a_s.with_command().with_shift();
        assert_eq!(saved.to_string(), "Command+Shift+A+S");
        assert_eq!(Shortcut::parse("Command+Shift+A+S"), Some(saved));
        assert_eq!(Shortcut::parse("S+Shift+A+Command"), Some(saved));
        assert_eq!(Shortcut::parse("A+A"), None);
        assert_eq!(Shortcut::parse("A+S+D+F"), None);
        assert_eq!(Shortcut::parse("Shift"), None);

        // Plain keys held together would still take keys from typing.
        assert!(!a_s.leaves_typing_alone());
        assert!(a_s.with_command().leaves_typing_alone());
        let functions = Shortcut::key(Key::F1).with_key(Key::F2).unwrap();
        assert!(functions.leaves_typing_alone());
    }

    #[test]
    fn keys_held_together_run_their_command() {
        let ctx = egui::Context::default();
        let mut keymap = Keymap::default();
        let space_right = Shortcut::key(Key::Space).with_key(Key::ArrowRight).unwrap();
        keymap.add(Command::Last, space_right).unwrap();
        let event = |key, pressed| crate::ui_test::key(key, Modifiers::NONE, pressed);
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut found = Vec::new();
            crate::ui_test::run(&ctx, input, |ui| {
                found = ui
                    .input_mut(|input| keymap.consume(input, |c, _| c.group() == Group::Animation));
            });
            found.into_iter().map(|(c, _)| c).collect::<Vec<_>>()
        };
        // Space alone plays; Right pressed while it is held runs the
        // shortcut holding both.
        assert_eq!(frame(vec![event(Key::Space, true)]), [Command::PlayStop]);
        assert_eq!(frame(vec![event(Key::ArrowRight, true)]), [Command::Last]);
        frame(vec![
            event(Key::Space, false),
            event(Key::ArrowRight, false),
        ]);
        // Holding a key that makes no shortcut with it leaves a key alone.
        frame(vec![event(Key::A, true)]);
        assert_eq!(frame(vec![event(Key::Space, true)]), [Command::PlayStop]);
    }
}

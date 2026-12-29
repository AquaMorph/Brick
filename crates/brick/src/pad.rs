//! A controller pad linked to the program (CL1): its keys run their commands
//! as the keys Brick keeps for firmware do when they are typed (K10), and it
//! is told what the program shows.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use brick_moco::RigStopper;
use brick_pad_link::{Action, Battery, Event, PadLink, State};
use eframe::egui;

use crate::app::Tab;
use crate::firmware_keys::{self, FirmwareKey};
use crate::keymap::Command;

/// How long a key is held before it repeats, and how often it then does, as
/// keyboards do.
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(40);
/// How long a press waits for the program to draw before it is dropped, so
/// none runs once a window hidden for a while is shown again.
const STALE: Duration = Duration::from_secs(1);

/// At this many percent or fewer a pad's battery is low (CL7), a little
/// before the pad's own light says so.
const LOW_BATTERY: u8 = 20;

/// The number of `tab` in what a pad is told, which never changes (CL3).
fn tab_number(tab: Tab) -> u8 {
    match tab {
        Tab::Direct => 1,
        Tab::Audio => 2,
        Tab::Lighting => 3,
        Tab::Cinematography => 4,
        Tab::Moco => 5,
        Tab::Animation => 6,
        Tab::Export => 7,
    }
}

/// What a pad did, and when.
type Heard = (Event, Instant);

pub struct Pad {
    /// None in the tests, which leave the computer's own pads alone.
    link: Option<PadLink>,
    heard: mpsc::Receiver<Heard>,
    /// What a test's pad says goes in here.
    #[cfg(test)]
    says: mpsc::Sender<Heard>,
    /// Whether the pad pressed the emergency stop since last asked.
    stopped: bool,
    /// How bright the pad's lights were set on it since last asked.
    brightness: Option<u8>,
    /// The pad linked, with its battery if its firmware says (CL7).
    linked: Option<Option<Battery>>,
    /// The keys held down.
    held: Vec<&'static FirmwareKey>,
    /// The last key pressed, while it is held, and when it next repeats.
    repeating: Option<(&'static FirmwareKey, Instant)>,
}

impl Pad {
    /// Looks for a pad, unless `alone`. Its emergency stop goes to `rig`
    /// from the link's own thread, and `wake` asks the program to draw.
    pub fn new(rig: RigStopper, wake: impl Fn() + Send + Sync + 'static, alone: bool) -> Self {
        let (says, heard) = mpsc::channel();
        #[cfg(test)]
        let pad = says.clone();
        let link = (!alone).then(|| {
            PadLink::open(move |event| {
                if is_emergency_stop(event) {
                    rig.stop();
                }
                let _ = says.send((event, Instant::now()));
                wake();
            })
        });
        Self {
            link,
            heard,
            #[cfg(test)]
            says: pad,
            stopped: false,
            brightness: None,
            linked: None,
            held: Vec::new(),
            repeating: None,
        }
    }

    /// Tells the pad what the program shows (CL3), and how bright its lights
    /// are, in percent, if that is known (F44). `tab` is none without a
    /// project.
    pub fn show(
        &mut self,
        tab: Option<Tab>,
        capturing: bool,
        emergency: bool,
        number: bool,
        brightness: Option<u8>,
    ) {
        if let Some(link) = &mut self.link {
            link.show(State {
                tab: tab.map_or(0, tab_number),
                capturing,
                emergency,
                number,
                brightness,
            });
        }
    }

    /// The keys pressed and let go since last asked, as if they were typed
    /// (CL4). `focused` is whether the keyboard is the program's: without
    /// it only the emergency stop does anything.
    pub fn take_keys(&mut self, focused: bool, now: Instant) -> Vec<egui::Event> {
        let mut keys = Vec::new();
        if !focused {
            // Every key typed counts as let go when the window loses the
            // keyboard, and so do these.
            self.held.clear();
            self.repeating = None;
        }
        while let Ok((event, at)) = self.heard.try_recv() {
            self.stopped |= is_emergency_stop(event);
            match event {
                Event::Action(Action { number, pressed }) => {
                    let Some(key) = FirmwareKey::of_action(number) else {
                        continue;
                    };
                    if !pressed {
                        self.let_go(key, &mut keys);
                    } else if focused && now.saturating_duration_since(at) < STALE {
                        self.let_go(key, &mut keys);
                        keys.push(key.event(true));
                        self.held.push(key);
                        self.repeating = Some((key, now + REPEAT_AFTER));
                    }
                }
                Event::Brightness(percent) => self.brightness = Some(percent),
                Event::Linked(battery) => self.linked = Some(battery),
                Event::Lost => {
                    self.linked = None;
                    for key in std::mem::take(&mut self.held) {
                        keys.push(key.event(false));
                    }
                    self.repeating = None;
                }
            }
        }
        if let Some((key, due)) = &mut self.repeating
            && now >= *due
        {
            keys.push(key.event(true));
            *due = now + REPEAT_EVERY;
        }
        keys
    }

    fn let_go(&mut self, key: &'static FirmwareKey, keys: &mut Vec<egui::Event>) {
        if let Some(at) = self.held.iter().position(|held| *held == key) {
            self.held.remove(at);
            keys.push(key.event(false));
        }
        if self
            .repeating
            .is_some_and(|(repeating, _)| repeating == key)
        {
            self.repeating = None;
        }
    }

    /// How long until the key held repeats.
    pub fn repeats_in(&self, now: Instant) -> Option<Duration> {
        self.repeating
            .map(|(_, due)| due.saturating_duration_since(now))
    }

    /// Whether the pad pressed the emergency stop since last asked.
    pub fn take_stop(&mut self) -> bool {
        std::mem::take(&mut self.stopped)
    }

    /// How bright the pad's lights were set on it since last asked, in
    /// percent (F44).
    pub fn take_brightness(&mut self) -> Option<u8> {
        self.brightness.take()
    }

    /// What Settings says of the pad's battery (F45).
    pub fn battery_text(&self) -> String {
        match self.linked {
            None => t!("app-settings-pad-battery-no-pad"),
            Some(None) => t!("app-settings-pad-battery-unknown"),
            Some(Some(battery)) if battery.plugged_in => {
                t!(
                    "app-settings-pad-battery-plugged-in",
                    percent = battery.percent
                )
            }
            Some(Some(battery)) => t!("percent", percent = battery.percent),
        }
    }

    /// How full the pad's battery is, in percent, once it is low and running
    /// down (CL7).
    pub fn low_battery(&self) -> Option<u8> {
        self.linked
            .flatten()
            .filter(|battery| !battery.plugged_in && battery.percent <= LOW_BATTERY)
            .map(|battery| battery.percent)
    }

    /// Acts as a pad that says `event`.
    #[cfg(test)]
    pub fn say(&self, event: Event) {
        self.says.send((event, Instant::now())).unwrap();
    }
}

fn is_emergency_stop(event: Event) -> bool {
    let Event::Action(Action {
        number,
        pressed: true,
    }) = event
    else {
        return false;
    };
    FirmwareKey::of_action(number) == firmware_keys::of(Command::EmergencyStop)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAY: u16 = 0x2c;
    const STOP: u16 = 0x08;

    fn pad() -> Pad {
        Pad::new(RigStopper::default(), || {}, true)
    }

    fn say(pad: &Pad, number: u16, pressed: bool) {
        pad.say(Event::Action(Action { number, pressed }));
    }

    fn typed(number: u16, pressed: bool) -> egui::Event {
        FirmwareKey::of_action(number).unwrap().event(pressed)
    }

    /// CL4: a key held repeats until it is let go, or the pad is gone.
    #[test]
    fn a_key_held_repeats_until_it_is_let_go() {
        for ends in [
            Event::Action(Action {
                number: PLAY,
                pressed: false,
            }),
            Event::Lost,
        ] {
            let mut pad = pad();
            let start = Instant::now();
            say(&pad, PLAY, true);
            assert_eq!(pad.take_keys(true, start), [typed(PLAY, true)]);
            assert_eq!(pad.repeats_in(start), Some(REPEAT_AFTER));
            assert!(pad.take_keys(true, start + REPEAT_AFTER / 2).is_empty());
            let late = start + REPEAT_AFTER;
            assert_eq!(pad.take_keys(true, late), [typed(PLAY, true)]);
            assert_eq!(pad.repeats_in(late), Some(REPEAT_EVERY));
            pad.say(ends);
            assert_eq!(pad.take_keys(true, late), [typed(PLAY, false)]);
            assert!(pad.take_keys(true, late + REPEAT_AFTER * 2).is_empty());
            assert_eq!(pad.repeats_in(late), None);
        }
    }

    /// CL4: without the keyboard only the emergency stop does anything, and
    /// a press that waited too long does nothing.
    #[test]
    fn keys_run_nothing_without_the_keyboard() {
        let mut pad = pad();
        let now = Instant::now();
        say(&pad, PLAY, true);
        say(&pad, STOP, true);
        assert!(pad.take_keys(false, now).is_empty());
        assert!(pad.take_stop());
        assert!(!pad.take_stop());
        say(&pad, PLAY, false);
        say(&pad, PLAY, true);
        say(&pad, STOP, true);
        assert!(pad.take_keys(true, now + STALE * 2).is_empty());
        assert!(pad.take_stop());
        // One held as the keyboard went elsewhere does not go on.
        say(&pad, PLAY, true);
        assert_eq!(pad.take_keys(true, now), [typed(PLAY, true)]);
        assert!(pad.take_keys(false, now + REPEAT_AFTER).is_empty());
        assert!(pad.take_keys(true, now + REPEAT_AFTER * 2).is_empty());
    }

    /// CL7: a battery is low only while it runs down, and only while its pad
    /// is linked.
    #[test]
    fn a_battery_is_low_until_it_is_plugged_in_or_the_pad_is_gone() {
        let mut pad = pad();
        let mut low = |event| {
            pad.say(event);
            pad.take_keys(false, Instant::now());
            pad.low_battery()
        };
        let mut linked = |percent, plugged_in| {
            low(Event::Linked(Some(Battery {
                percent,
                plugged_in,
            })))
        };
        assert_eq!(linked(21, false), None);
        assert_eq!(linked(20, false), Some(20));
        assert_eq!(linked(20, true), None);
        assert_eq!(linked(0, false), Some(0));
        assert_eq!(low(Event::Lost), None);
        assert_eq!(low(Event::Linked(None)), None);
    }

    #[test]
    fn numbers_no_version_knows_yet_do_nothing() {
        let mut pad = pad();
        say(&pad, 0x15, true);
        say(&pad, 0x100, true);
        assert!(pad.take_keys(true, Instant::now()).is_empty());
        assert!(!pad.take_stop());
    }
}

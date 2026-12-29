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
    /// Whether the keyboard was the program's when last asked for keys.
    focused: bool,
    /// When the oldest keys the program has not read yet were handed to it.
    unread: Option<Instant>,
    /// When a key last did something while another program had the keyboard.
    background_key: Option<Instant>,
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
            focused: false,
            unread: None,
            background_key: None,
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
    /// (CL4), whichever program has the keyboard. `focused` is whether it is
    /// this one.
    pub fn take_keys(&mut self, focused: bool, now: Instant) -> Vec<egui::Event> {
        let mut keys = Vec::new();
        if self.focused && !focused {
            // Every key typed counts as let go when the window loses the
            // keyboard, and so do these.
            self.held.clear();
            self.repeating = None;
        }
        self.focused = focused;
        while let Ok((event, at)) = self.heard.try_recv() {
            self.stopped |= is_emergency_stop(event);
            match event {
                Event::Action(Action { number, pressed }) => {
                    let Some(key) = FirmwareKey::of_action(number) else {
                        continue;
                    };
                    if !pressed {
                        self.let_go(key, &mut keys);
                    } else if now.saturating_duration_since(at) < STALE {
                        if !focused {
                            self.background_key = Some(now);
                        }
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
        // Repeats do not pile up while the program reads none.
        if self.unread.is_none()
            && let Some((key, due)) = &mut self.repeating
            && now >= *due
        {
            keys.push(key.event(true));
            *due = now + REPEAT_EVERY;
        }
        if !keys.is_empty() {
            self.unread.get_or_insert(now);
        }
        keys
    }

    /// The program has read the keys handed to it.
    pub fn keys_read(&mut self) {
        self.unread = None;
    }

    /// Takes the keys out of `events` that a hidden window did not get to
    /// read in time, so none runs once it is shown again (CL4).
    pub fn drop_stale(&mut self, events: &mut Vec<egui::Event>, now: Instant) {
        if self
            .unread
            .is_none_or(|at| now.saturating_duration_since(at) < STALE)
        {
            return;
        }
        events.retain(|event| !firmware_keys::is_press(event));
        self.unread = None;
        self.repeating = None;
    }

    /// Whether a pad is linked.
    pub fn is_linked(&self) -> bool {
        self.linked.is_some()
    }

    /// Whether keys wait to be read, or one ran in the background less than
    /// `within` ago.
    pub fn ran_in_background(&self, within: Duration, now: Instant) -> bool {
        self.unread.is_some()
            || self
                .background_key
                .is_some_and(|at| now.saturating_duration_since(at) < within)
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

    /// What the program reads.
    fn read(pad: &mut Pad, focused: bool, now: Instant) -> Vec<egui::Event> {
        let keys = pad.take_keys(focused, now);
        pad.keys_read();
        keys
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
            assert_eq!(read(&mut pad, true, start), [typed(PLAY, true)]);
            assert_eq!(pad.repeats_in(start), Some(REPEAT_AFTER));
            assert!(read(&mut pad, true, start + REPEAT_AFTER / 2).is_empty());
            let late = start + REPEAT_AFTER;
            assert_eq!(read(&mut pad, true, late), [typed(PLAY, true)]);
            assert_eq!(pad.repeats_in(late), Some(REPEAT_EVERY));
            pad.say(ends);
            assert_eq!(read(&mut pad, true, late), [typed(PLAY, false)]);
            assert!(read(&mut pad, true, late + REPEAT_AFTER * 2).is_empty());
            assert_eq!(pad.repeats_in(late), None);
        }
    }

    /// CL4: the keys work whichever program has the keyboard, and a press
    /// that waited too long does nothing but stop the rig.
    #[test]
    fn keys_run_without_the_keyboard() {
        let mut pad = pad();
        let now = Instant::now();
        say(&pad, PLAY, true);
        assert_eq!(read(&mut pad, false, now), [typed(PLAY, true)]);
        assert!(pad.ran_in_background(REPEAT_AFTER, now));
        let late = now + REPEAT_AFTER;
        assert!(!pad.ran_in_background(REPEAT_AFTER, late));
        assert_eq!(read(&mut pad, false, late), [typed(PLAY, true)]);
        // Still held as the program gets the keyboard, but not as it loses it.
        let later = late + REPEAT_EVERY;
        assert_eq!(read(&mut pad, true, later), [typed(PLAY, true)]);
        assert!(read(&mut pad, false, later + REPEAT_AFTER).is_empty());
        say(&pad, PLAY, true);
        say(&pad, STOP, true);
        assert!(read(&mut pad, false, now + STALE * 2).is_empty());
        assert!(pad.take_stop());
        assert!(!pad.take_stop());
    }

    /// CL4: keys a hidden window never read are dropped, and do not pile up.
    #[test]
    fn keys_not_read_in_time_are_dropped() {
        let mut pad = pad();
        let now = Instant::now();
        say(&pad, PLAY, true);
        let mut events = pad.take_keys(false, now);
        assert_eq!(events, [typed(PLAY, true)]);
        assert!(pad.take_keys(false, now + REPEAT_AFTER).is_empty());
        pad.drop_stale(&mut events, now + STALE / 2);
        assert_eq!(events.len(), 1);
        events.push(egui::Event::PointerGone);
        pad.drop_stale(&mut events, now + STALE);
        assert_eq!(events, [egui::Event::PointerGone]);
        assert!(pad.take_keys(true, now + STALE).is_empty());
    }

    /// CL7: a battery is low only while it runs down, and only while its pad
    /// is linked.
    #[test]
    fn a_battery_is_low_until_it_is_plugged_in_or_the_pad_is_gone() {
        let mut pad = pad();
        let mut low = |event| {
            pad.say(event);
            read(&mut pad, false, Instant::now());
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
        assert!(read(&mut pad, true, Instant::now()).is_empty());
        assert!(!pad.take_stop());
    }
}

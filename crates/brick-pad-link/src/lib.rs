//! The link to controller pads with Brick's firmware (CL1): the pad is told
//! what the program shows, and says which of its keys are pressed, over a
//! channel of its own that no other program reads, rather than by typing.
//!
//! The pad is looked for and talked to on threads of their own, so the UI
//! never waits for it. It is found on a cable and a 2.4 GHz receiver
//! everywhere, and over Bluetooth on Linux and macOS; a pad without the link
//! types the keys Brick keeps for firmware instead (K10).

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
mod protocol;
mod raw_hid;
mod session;

use std::sync::{Arc, mpsc};

pub use protocol::{Action, Battery, State};
use session::Way;

/// What a pad does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Action(Action),
    /// The user set how bright its lights are on the pad, in percent.
    Brightness(u8),
    /// The pad is linked, with how full its battery is, or none if its
    /// firmware does not say. Said again as that changes.
    Linked(Option<Battery>),
    /// The pad is gone, and with it every key it held.
    Lost,
}

/// Told of what a pad does, on a thread of the link.
type Listener = Arc<dyn Fn(Event) + Send + Sync>;

/// Something for the thread that talks to the pad.
enum Order {
    Show(State),
    /// The pad of this session said hello, with the version it speaks and its
    /// battery.
    Hello(u64, u8, Option<Battery>),
    /// The pad of this session is gone.
    Lost(u64),
    Close,
}

/// The link to whichever pad is connected, looked for until this is dropped.
pub struct PadLink {
    shown: State,
    orders: mpsc::Sender<Order>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl PadLink {
    /// Starts looking for a pad. `listener` is called from another thread as
    /// soon as a key is pressed, and must not wait for anything.
    pub fn open(listener: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let (orders, received) = mpsc::channel();
        let own = orders.clone();
        let listener: Listener = Arc::new(listener);
        let spawned = std::thread::Builder::new()
            .name("pad link".to_owned())
            .spawn(move || session::run(&mut ways(), &received, &own, &listener));
        if let Err(e) = &spawned {
            brick_log::info(&format!("Could not look for controller pads: {e}"));
        }
        PadLink {
            shown: State::default(),
            orders,
            thread: spawned.ok(),
        }
    }

    /// Tells the pad what the program shows, if that changed.
    pub fn show(&mut self, state: State) {
        if state == self.shown {
            return;
        }
        self.shown = state;
        let _ = self.orders.send(Order::Show(state));
    }
}

/// How long closing waits for the pad to be told, so a pad that does not
/// answer never holds up quitting.
const GOODBYE: std::time::Duration = std::time::Duration::from_millis(100);

impl Drop for PadLink {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Close);
        let until = std::time::Instant::now() + GOODBYE;
        while let Some(thread) = &self.thread
            && !thread.is_finished()
            && std::time::Instant::now() < until
        {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

/// The ways a pad may be connected here.
fn ways() -> Vec<Box<dyn Way>> {
    let mut ways: Vec<Box<dyn Way>> = Vec::new();
    match raw_hid::RawHid::new() {
        Ok(way) => ways.push(Box::new(way)),
        Err(e) => brick_log::info(&format!("Could not look for controller pads on USB: {e}")),
    }
    #[cfg(target_os = "linux")]
    ways.push(Box::<linux::Bluetooth>::default());
    #[cfg(target_os = "macos")]
    match macos::Bluetooth::new() {
        Ok(way) => ways.push(Box::new(way)),
        Err(e) => brick_log::info(&format!("Could not look for pads over Bluetooth: {e}")),
    }
    ways
}

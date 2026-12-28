//! The link to controller pads with Brick's firmware (CL1): the pad is told
//! what the program shows, and says which of its keys are pressed, over a
//! channel of its own that no other program reads, rather than by typing.
//!
//! The pad is looked for and talked to on threads of their own, so the UI
//! never waits for it. Bluetooth on Linux is the only way there so far, and
//! elsewhere nothing is looked for; a pad without the link types the keys
//! Brick keeps for firmware instead (K10).

#[cfg(target_os = "linux")]
mod linux;
#[cfg_attr(not(any(target_os = "linux", test)), expect(dead_code))]
mod protocol;

#[cfg(target_os = "linux")]
use std::sync::{Arc, mpsc};

pub use protocol::{Action, State};

/// What a pad does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Action(Action),
    /// The pad is gone, and with it every key it held.
    Lost,
}

/// Told of what a pad does, on a thread of the link.
#[cfg(target_os = "linux")]
type Listener = Arc<dyn Fn(Event) + Send + Sync>;

/// Something for the thread that talks to the pad.
#[cfg(target_os = "linux")]
enum Order {
    Show(State),
    /// The pad of this session is gone.
    Lost(u64),
    Close,
}

/// The link to whichever pad is connected, looked for until this is dropped.
pub struct PadLink {
    shown: State,
    #[cfg(target_os = "linux")]
    orders: mpsc::Sender<Order>,
}

impl PadLink {
    /// Starts looking for a pad. `listener` is called from another thread as
    /// soon as a key is pressed, and must not wait for anything.
    #[cfg_attr(not(target_os = "linux"), expect(unused_variables))]
    pub fn open(listener: impl Fn(Event) + Send + Sync + 'static) -> Self {
        #[cfg(target_os = "linux")]
        let orders = {
            let (orders, received) = mpsc::channel();
            let own = orders.clone();
            let listener: Listener = Arc::new(listener);
            let spawned = std::thread::Builder::new()
                .name("pad link".to_owned())
                .spawn(move || linux::run(&received, &own, &listener));
            if let Err(e) = spawned {
                brick_log::info(&format!("Could not look for controller pads: {e}"));
            }
            orders
        };
        PadLink {
            shown: State::default(),
            #[cfg(target_os = "linux")]
            orders,
        }
    }

    /// Tells the pad what the program shows, if that changed.
    pub fn show(&mut self, state: State) {
        if state == self.shown {
            return;
        }
        self.shown = state;
        #[cfg(target_os = "linux")]
        let _ = self.orders.send(Order::Show(state));
    }
}

#[cfg(target_os = "linux")]
impl Drop for PadLink {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Close);
    }
}

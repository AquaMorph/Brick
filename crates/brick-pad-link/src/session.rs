//! Looks for a pad every way there is and talks to it (CL1 to CL4), whatever
//! carries the messages.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::protocol::{self, Battery, FromPad, State};
use crate::{Event, Listener, Order};

/// How often a pad is looked for.
const LOOK_EVERY: Duration = Duration::from_millis(if cfg!(test) { 50 } else { 2000 });
/// How long a pad has to say hello.
const HELLO: Duration = Duration::from_secs(3);
const PACE: Pace = Pace {
    state_every: Duration::from_secs(2),
    gone_after: Duration::from_secs(6),
};

/// How closely the program and a pad follow each other.
#[derive(Clone, Copy)]
struct Pace {
    /// How often the pad is told the state again, which tells it the program
    /// is still there (CL3), and is asked to say hello.
    state_every: Duration,
    /// How long a pad may be quiet before it is gone, as one turned off or
    /// taken out of reach of its 2.4 GHz receiver is.
    gone_after: Duration,
}

/// What comes from a pad.
pub(crate) enum Heard<'a> {
    Message(&'a [u8]),
    Gone,
}

/// Told of what comes from a pad, on any thread.
pub(crate) type Hear = Box<dyn Fn(Heard) + Send + Sync>;

/// A way pads are connected.
pub(crate) trait Way {
    /// The pads there may be.
    fn find(&mut self) -> Vec<Found>;
}

/// Starts to talk to a pad.
pub(crate) type Opener = Box<dyn FnOnce(Hear) -> Result<Box<dyn Talk>, String>>;

pub(crate) struct Found {
    /// The same each time it is found.
    pub id: String,
    /// How long it is left alone when it does not answer.
    pub pass_over: Duration,
    pub open: Opener,
}

/// A pad being talked to, until this is dropped.
pub(crate) trait Talk {
    fn write(&mut self, message: &[u8]) -> Result<(), String>;
}

/// Why the thread stopped talking to a pad.
enum Ended {
    Closed,
    /// The pad is gone, or went quiet.
    Lost,
    /// It never answered.
    Unanswered(String),
}

/// What the program shows, and what it wants of the link.
struct Orders<'a> {
    received: &'a mpsc::Receiver<Order>,
    state: State,
}

/// Looks for a pad and talks to it until the program closes the link.
pub(crate) fn run(
    ways: &mut [Box<dyn Way>],
    received: &mpsc::Receiver<Order>,
    own: &mpsc::Sender<Order>,
    listener: &Listener,
) {
    let mut orders = Orders {
        received,
        state: State::default(),
    };
    // When each pad that did not answer is tried again. One is only ever
    // logged once, as what is not a pad never answers.
    let mut passed: HashMap<String, Instant> = HashMap::new();
    let mut session = 0;
    loop {
        for way in &mut *ways {
            for found in way.find() {
                if passed
                    .get(&found.id)
                    .is_some_and(|until| Instant::now() < *until)
                {
                    continue;
                }
                let (id, pass_over) = (found.id.clone(), found.pass_over);
                session += 1;
                match talk(found.open, session, &mut orders, own, listener, PACE) {
                    Ended::Closed => return,
                    Ended::Lost => {
                        brick_log::info("The controller pad is gone");
                        passed.remove(&id);
                    }
                    Ended::Unanswered(why) => {
                        let until = Instant::now() + pass_over;
                        if passed.insert(id, until).is_none() {
                            brick_log::info(&format!(
                                "Could not talk to a possible controller pad: {why}"
                            ));
                        }
                    }
                }
            }
        }
        if !orders.wait(LOOK_EVERY) {
            return;
        }
    }
}

impl Orders<'_> {
    /// Waits before looking for a pad again, keeping the state up to date.
    /// Returns false once the program closed the link.
    fn wait(&mut self, time: Duration) -> bool {
        let until = Instant::now() + time;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.received.recv_timeout(left) {
                Ok(Order::Show(new)) => self.state = new,
                Ok(Order::Lost(_) | Order::Hello(..)) => {}
                Ok(Order::Close) | Err(RecvTimeoutError::Disconnected) => return false,
                Err(RecvTimeoutError::Timeout) => return true,
            }
        }
    }
}

/// Tells the program the pad is gone when dropped, and nothing after that.
struct Session {
    open: Arc<AtomicBool>,
    listener: Listener,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.open.store(false, Ordering::Release);
        (self.listener)(Event::Lost);
    }
}

/// Talks to a pad until it is gone or the program closes the link.
fn talk(
    open: Opener,
    session: u64,
    orders: &mut Orders,
    own: &mpsc::Sender<Order>,
    listener: &Listener,
    pace: Pace,
) -> Ended {
    let guard = Session {
        open: Arc::new(AtomicBool::new(true)),
        listener: listener.clone(),
    };
    let hear: Hear = {
        let (open, listener, own) = (guard.open.clone(), listener.clone(), own.clone());
        Box::new(move |heard| match heard {
            _ if !open.load(Ordering::Acquire) => {}
            Heard::Message(message) => match FromPad::read(message) {
                Some(FromPad::Hello(version, battery)) => {
                    let _ = own.send(Order::Hello(session, version, battery));
                }
                Some(FromPad::Action(action)) => listener(Event::Action(action)),
                Some(FromPad::Brightness(percent)) => listener(Event::Brightness(percent)),
                None => {}
            },
            Heard::Gone => {
                let _ = own.send(Order::Lost(session));
            }
        })
    };
    let mut pad = match open(hear) {
        Ok(pad) => pad,
        Err(e) => return Ended::Unanswered(e),
    };
    if let Err(e) = pad.write(&protocol::hello()) {
        return Ended::Unanswered(e);
    }
    let started = Instant::now();
    // When the pad last said hello.
    let mut greeted: Option<Instant> = None;
    // What it last said of its battery.
    let mut said: Option<Option<Battery>> = None;
    let mut sent: Option<(State, Instant)> = None;
    loop {
        let due = match (greeted, sent) {
            (None, _) => HELLO.saturating_sub(started.elapsed()),
            (Some(_), None) => Duration::ZERO,
            (Some(_), Some((_, at))) => pace.state_every.saturating_sub(at.elapsed()),
        };
        // Only the newest of the states waiting, as writing one can take a
        // while.
        let mut order = orders.received.recv_timeout(due);
        loop {
            match order {
                Ok(Order::Show(new)) => orders.state = new,
                Ok(Order::Hello(from, version, battery)) if from == session => {
                    if greeted.replace(Instant::now()).is_none() {
                        brick_log::info(&format!(
                            "Linked to a controller pad, which speaks version {version}"
                        ));
                    }
                    if said.replace(battery) != Some(battery) {
                        listener(Event::Linked(battery));
                    }
                }
                Ok(Order::Lost(ended)) if ended == session => return Ended::Lost,
                Ok(Order::Lost(_) | Order::Hello(..)) => {}
                Ok(Order::Close) | Err(RecvTimeoutError::Disconnected) => {
                    // So it types at once rather than once it misses the
                    // program (CL3).
                    let _ = pad.write(&protocol::bye());
                    return Ended::Closed;
                }
                Err(RecvTimeoutError::Timeout) => break,
            }
            order = orders.received.recv_timeout(Duration::ZERO);
        }
        match greeted {
            None if started.elapsed() >= HELLO => {
                return Ended::Unanswered("it did not say hello".to_owned());
            }
            None => continue,
            Some(at) if at.elapsed() >= pace.gone_after => return Ended::Lost,
            Some(_) => {}
        }
        let again = sent.is_none_or(|(_, at)| at.elapsed() >= pace.state_every);
        if again || sent.is_some_and(|(last, _)| last != orders.state) {
            let at = Instant::now();
            let mut told = pad.write(&orders.state.message());
            if again && told.is_ok() {
                told = pad.write(&protocol::hello());
            }
            if told.is_err() {
                return Ended::Lost;
            }
            sent = Some((orders.state, at));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Action;
    use std::sync::Mutex;

    /// What the program wrote, and how to say something as the pad.
    #[derive(Default)]
    struct Fake {
        written: Mutex<Vec<Vec<u8>>>,
        hear: Mutex<Option<Arc<Hear>>>,
        /// Whether it answers.
        there: AtomicBool,
    }

    struct Line(Arc<Fake>);

    impl Way for Line {
        fn find(&mut self) -> Vec<Found> {
            let fake = self.0.clone();
            vec![Found {
                id: "fake".to_owned(),
                pass_over: Duration::ZERO,
                open: Box::new(move |hear| {
                    *fake.hear.lock().unwrap() = Some(Arc::new(hear));
                    Ok(Box::new(Line(fake)))
                }),
            }]
        }
    }

    impl Talk for Line {
        fn write(&mut self, message: &[u8]) -> Result<(), String> {
            self.0.written.lock().unwrap().push(message.to_vec());
            if message == protocol::hello() && self.0.there.load(Ordering::Relaxed) {
                self.0.say(Heard::Message(&[0x81, 1]));
            }
            Ok(())
        }
    }

    impl Fake {
        fn say(&self, heard: Heard) {
            let hear = self.hear.lock().unwrap().clone().unwrap();
            hear(heard);
        }

        fn until(&self, wanted: &[u8]) {
            let until = Instant::now() + Duration::from_secs(10);
            while !self.written.lock().unwrap().iter().any(|m| m == wanted) {
                assert!(Instant::now() < until, "never sent {wanted:?}");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    /// CL2 to CL4: the pad is greeted, told what is shown, heard, and told as
    /// the program closes.
    #[test]
    fn a_pad_is_talked_to_until_the_link_is_closed() {
        let fake = Arc::new(Fake::default());
        fake.there.store(true, Ordering::Relaxed);
        let (orders, received) = mpsc::channel();
        let (events, heard) = mpsc::channel();
        let own = orders.clone();
        let line = fake.clone();
        let link = std::thread::spawn(move || {
            let listener: Listener = Arc::new(move |event| {
                let _ = events.send(event);
            });
            run(&mut [Box::new(Line(line))], &received, &own, &listener);
        });
        fake.until(&[0x02, 0, 0, 0]);
        let state = State {
            tab: 3,
            ..State::default()
        };
        orders.send(Order::Show(state)).unwrap();
        fake.until(&[0x02, 3, 0, 0]);
        assert_eq!(heard.recv().unwrap(), Event::Linked(None));
        // Its battery is told once, and again as it changes (CL7).
        for (hello, percent) in [([0x81, 1, 51, 0], 50), ([0x81, 1, 50, 0], 49)] {
            fake.say(Heard::Message(&hello));
            fake.say(Heard::Message(&hello));
            let battery = Battery {
                percent,
                plugged_in: false,
            };
            assert_eq!(heard.recv().unwrap(), Event::Linked(Some(battery)));
        }
        fake.say(Heard::Message(&[0x82, 0x28, 0, 1]));
        let action = Action {
            number: 0x28,
            pressed: true,
        };
        assert_eq!(heard.recv().unwrap(), Event::Action(action));
        // Gone, and found again.
        fake.written.lock().unwrap().clear();
        fake.say(Heard::Gone);
        assert_eq!(heard.recv().unwrap(), Event::Lost);
        fake.until(&[0x02, 3, 0, 0]);
        assert_eq!(heard.recv().unwrap(), Event::Linked(None));
        orders.send(Order::Close).unwrap();
        link.join().unwrap();
        assert_eq!(*fake.written.lock().unwrap().last().unwrap(), [0x03]);
        assert_eq!(heard.recv().unwrap(), Event::Lost);
        // Nothing is heard once it is closed.
        fake.say(Heard::Message(&[0x82, 0x28, 0, 1]));
        assert!(heard.try_recv().is_err());
    }

    /// CL3: a pad that goes quiet is gone.
    #[test]
    fn a_quiet_pad_is_gone() {
        let fake = Arc::new(Fake::default());
        fake.there.store(true, Ordering::Relaxed);
        let (own, received) = mpsc::channel();
        let (events, heard) = mpsc::channel();
        let listener: Listener = Arc::new(move |event| {
            let _ = events.send(event);
        });
        let mut orders = Orders {
            received: &received,
            state: State::default(),
        };
        let quiet = fake.clone();
        std::thread::spawn(move || {
            quiet.until(&[0x02, 0, 0, 0]);
            quiet.there.store(false, Ordering::Relaxed);
        });
        let open = Line(fake).find().remove(0).open;
        let pace = Pace {
            state_every: Duration::from_millis(50),
            gone_after: Duration::from_millis(150),
        };
        let ended = talk(open, 1, &mut orders, &own, &listener, pace);
        assert!(matches!(ended, Ended::Lost));
        assert_eq!(heard.recv().unwrap(), Event::Linked(None));
        assert_eq!(heard.recv().unwrap(), Event::Lost);
    }
}

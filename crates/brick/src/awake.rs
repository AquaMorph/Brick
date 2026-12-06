//! Keeps the display on and the computer from sleeping when idle while a
//! project is open (F25), so a long session at the set never finds the
//! screen dark or the camera disconnected by sleep (C6).
//!
//! The operating system is asked on a thread of its own, so a slow answer
//! never holds up the UI, and on Windows the request, which belongs to the
//! thread that made it, lasts until it is released there.

use std::sync::mpsc;
use std::thread;

/// What keeps the computer awake until it is dropped.
trait Hold: Sized {
    fn acquire(reason: &str) -> Result<Self, String>;
}

/// Asks the operating system to keep the computer awake while it is wanted.
pub struct KeepAwake {
    wanted: bool,
    requests: mpsc::Sender<bool>,
    errors: mpsc::Receiver<String>,
}

impl KeepAwake {
    /// `reason` is shown by the operating system where it lists what keeps
    /// the computer awake.
    pub fn new(reason: String) -> Self {
        Self::with::<sys::Inhibitor>(reason)
    }

    fn with<H: Hold + 'static>(reason: String) -> Self {
        let (requests, wanted) = mpsc::channel();
        let (failed, errors) = mpsc::channel();
        thread::Builder::new()
            .name("keep-awake".to_owned())
            .spawn(move || hold::<H>(&reason, &wanted, &failed))
            .ok();
        Self {
            wanted: false,
            requests,
            errors,
        }
    }

    /// Keeps the computer awake, or lets it sleep again.
    pub fn set(&mut self, wanted: bool) {
        if wanted != self.wanted {
            self.wanted = wanted;
            let _ = self.requests.send(wanted);
        }
    }

    /// Why the computer could not be kept awake, once.
    pub fn error(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }
}

/// Holds the computer awake while the last request wants it, until the
/// requests end with the program. A failure is reported the first time
/// only, so reopening projects does not repeat it.
fn hold<H: Hold>(reason: &str, wanted: &mpsc::Receiver<bool>, failed: &mpsc::Sender<String>) {
    let mut held: Option<H> = None;
    let mut reported = false;
    while let Ok(on) = wanted.recv() {
        if !on {
            held = None;
        } else if held.is_none() {
            match H::acquire(reason) {
                Ok(hold) => held = Some(hold),
                Err(e) if !reported => {
                    reported = true;
                    let _ = failed.send(e);
                }
                Err(_) => {}
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod sys {
    pub struct Inhibitor {
        _held: keepawake::KeepAwake,
    }

    impl super::Hold for Inhibitor {
        fn acquire(reason: &str) -> Result<Self, String> {
            keepawake::Builder::default()
                .display(true)
                .idle(true)
                .reason(reason)
                .create()
                .map(|held| Inhibitor { _held: held })
                .map_err(|e| e.to_string())
        }
    }
}

/// Through the desktop portal, which works inside the Flatpak sandbox (B6)
/// without further permissions, or the older screen saver interface where
/// there is no portal.
#[cfg(target_os = "linux")]
mod sys {
    use std::collections::HashMap;

    use zbus::{Connection, OwnedObjectPath, Variant, block_on};

    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const SCREEN_SAVER: &str = "org.freedesktop.ScreenSaver";
    /// The portal's flag for the session going idle, which blanks the
    /// screen and suspends the computer.
    const IDLE: u32 = 8;

    /// zbus has no blocking API, so each call runs on the keep-awake
    /// thread in a [`block_on`] of its own. The connection only has to stay
    /// open in between, which needs no runtime driving it.
    pub enum Inhibitor {
        Portal(Connection, OwnedObjectPath),
        ScreenSaver(Connection, u32),
    }

    impl super::Hold for Inhibitor {
        fn acquire(reason: &str) -> Result<Self, String> {
            block_on(async {
                let conn = Connection::session().await.map_err(|e| e.to_string())?;
                let options = HashMap::from([("reason", Variant::from(reason))]);
                let portal = match conn
                    .call_method(
                        Some(PORTAL),
                        "/org/freedesktop/portal/desktop",
                        Some("org.freedesktop.portal.Inhibit"),
                        "Inhibit",
                        &("", IDLE, options),
                    )
                    .await
                {
                    Ok(reply) => reply.body().deserialize::<OwnedObjectPath>(),
                    Err(e) => Err(e),
                };
                match portal {
                    Ok(handle) => Ok(Inhibitor::Portal(conn, handle)),
                    Err(portal) => match conn
                        .call_method(
                            Some(SCREEN_SAVER),
                            "/org/freedesktop/ScreenSaver",
                            Some(SCREEN_SAVER),
                            "Inhibit",
                            &("Brick", reason),
                        )
                        .await
                        .and_then(|reply| reply.body().deserialize::<u32>())
                    {
                        Ok(cookie) => Ok(Inhibitor::ScreenSaver(conn, cookie)),
                        Err(_) => Err(portal.to_string()),
                    },
                }
            })
        }
    }

    impl Drop for Inhibitor {
        /// Both are also released when the connection closes, so a failure
        /// here leaves nothing behind once the program quits.
        fn drop(&mut self) {
            let _ = block_on(async {
                match self {
                    Inhibitor::Portal(conn, handle) => {
                        conn.call_method(
                            Some(PORTAL),
                            handle.as_str(),
                            Some("org.freedesktop.portal.Request"),
                            "Close",
                            &(),
                        )
                        .await
                    }
                    Inhibitor::ScreenSaver(conn, cookie) => {
                        conn.call_method(
                            Some(SCREEN_SAVER),
                            "/org/freedesktop/ScreenSaver",
                            Some(SCREEN_SAVER),
                            "UnInhibit",
                            &(*cookie,),
                        )
                        .await
                    }
                }
            });
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod sys {
    pub struct Inhibitor;

    impl super::Hold for Inhibitor {
        fn acquire(_: &str) -> Result<Self, String> {
            Ok(Inhibitor)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;

    static HELD: AtomicUsize = AtomicUsize::new(0);
    static ACQUIRED: AtomicUsize = AtomicUsize::new(0);
    static REFUSE: AtomicBool = AtomicBool::new(false);
    /// The tests share the counters above, so they run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    struct Fake;

    impl Hold for Fake {
        fn acquire(_: &str) -> Result<Self, String> {
            ACQUIRED.fetch_add(1, Ordering::SeqCst);
            if REFUSE.load(Ordering::SeqCst) {
                return Err("refused".to_owned());
            }
            HELD.fetch_add(1, Ordering::SeqCst);
            Ok(Fake)
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            HELD.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn wait_for(mut what: impl FnMut() -> bool) {
        for _ in 0..500 {
            if what() {
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!("timed out");
    }

    #[test]
    fn held_while_wanted_and_released_after() {
        let _serial = SERIAL.lock().unwrap();
        REFUSE.store(false, Ordering::SeqCst);
        ACQUIRED.store(0, Ordering::SeqCst);
        let mut awake = KeepAwake::with::<Fake>("test".to_owned());
        awake.set(true);
        awake.set(true);
        wait_for(|| HELD.load(Ordering::SeqCst) == 1);
        awake.set(false);
        wait_for(|| HELD.load(Ordering::SeqCst) == 0);
        awake.set(true);
        wait_for(|| HELD.load(Ordering::SeqCst) == 1);
        assert_eq!(ACQUIRED.load(Ordering::SeqCst), 2, "asked once each time");
        assert!(awake.error().is_none());
        // Released when the program ends.
        drop(awake);
        wait_for(|| HELD.load(Ordering::SeqCst) == 0);
    }

    #[test]
    fn a_refusal_is_reported_once() {
        let _serial = SERIAL.lock().unwrap();
        REFUSE.store(true, Ordering::SeqCst);
        ACQUIRED.store(0, Ordering::SeqCst);
        let mut awake = KeepAwake::with::<Fake>("test".to_owned());
        awake.set(true);
        wait_for(|| ACQUIRED.load(Ordering::SeqCst) == 1);
        awake.set(false);
        awake.set(true);
        wait_for(|| ACQUIRED.load(Ordering::SeqCst) == 2);
        let mut errors = Vec::new();
        wait_for(|| {
            errors.extend(awake.error());
            !errors.is_empty()
        });
        thread::sleep(Duration::from_millis(20));
        errors.extend(awake.error());
        assert_eq!(errors, ["refused"]);
        REFUSE.store(false, Ordering::SeqCst);
    }
}

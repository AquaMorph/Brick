//! Staying awake through the desktop portal, which works inside the Flatpak
//! sandbox (B6) without further permissions, or the older screen saver
//! interface where there is no portal.

use std::collections::HashMap;

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const SCREEN_SAVER: &str = "org.freedesktop.ScreenSaver";
/// The portal's flag for the session going idle, which blanks the
/// screen and suspends the computer.
const IDLE: u32 = 8;

/// Keeps the computer awake until it is dropped.
pub enum Inhibitor {
    Portal(Connection, OwnedObjectPath),
    ScreenSaver(Connection, u32),
}

impl Inhibitor {
    pub fn new(reason: &str) -> Result<Self, String> {
        let conn = Connection::session().map_err(|e| e.to_string())?;
        let options = HashMap::from([("reason", Value::from(reason))]);
        let portal = conn
            .call_method(
                Some(PORTAL),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.Inhibit"),
                "Inhibit",
                &("", IDLE, options),
            )
            .and_then(|reply| reply.body().deserialize::<OwnedObjectPath>());
        match portal {
            Ok(handle) => Ok(Inhibitor::Portal(conn, handle)),
            Err(portal) => conn
                .call_method(
                    Some(SCREEN_SAVER),
                    "/org/freedesktop/ScreenSaver",
                    Some(SCREEN_SAVER),
                    "Inhibit",
                    &("Brick", reason),
                )
                .and_then(|reply| reply.body().deserialize::<u32>())
                .map(|cookie| Inhibitor::ScreenSaver(conn, cookie))
                .map_err(|_| portal.to_string()),
        }
    }
}

impl Drop for Inhibitor {
    /// Both are also released when the connection closes, so a failure
    /// here leaves nothing behind once the program quits.
    fn drop(&mut self) {
        let _ = match self {
            Inhibitor::Portal(conn, handle) => conn.call_method(
                Some(PORTAL),
                handle.as_str(),
                Some("org.freedesktop.portal.Request"),
                "Close",
                &(),
            ),
            Inhibitor::ScreenSaver(conn, cookie) => conn.call_method(
                Some(SCREEN_SAVER),
                "/org/freedesktop/ScreenSaver",
                Some(SCREEN_SAVER),
                "UnInhibit",
                &(*cookie,),
            ),
        };
    }
}

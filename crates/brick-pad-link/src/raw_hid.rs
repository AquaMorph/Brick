//! Pads on a cable or a 2.4 GHz receiver, through the raw HID reports the
//! Keychron Launcher uses (CL6). A receiver passes them on to its pad.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use hidapi::{HidApi, HidDevice};

use crate::session::{Found, Hear, Heard, Talk, Way};

/// Keychron, whose receivers have other products than the pad.
pub(crate) const VENDOR: u16 = 0x3434;
/// The interface for raw reports, as QMK and ZMK keyboards have.
const USAGE_PAGE: u16 = 0xff60;
const USAGE: u16 = 0x61;
/// How long a report is, and the first byte of one with a message, which no
/// command of the Launcher starts with.
const REPORT: usize = 32;
const MARK: u8 = 0xbc;
/// How long a device that did not answer is left alone: another keyboard, or
/// a receiver whose pad is off.
const PASS_OVER: Duration = Duration::from_secs(5);
/// How often the thread that listens looks whether it still should.
const LISTEN: i32 = 500;

pub(crate) struct RawHid {
    api: HidApi,
}

impl RawHid {
    pub fn new() -> Result<Self, String> {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        // Other programs, such as the Launcher, keep the pad too.
        #[cfg(target_os = "macos")]
        api.set_open_exclusive(false);
        Ok(Self { api })
    }

    /// Whether a device of `product` is connected over Bluetooth.
    #[cfg(target_os = "macos")]
    pub fn has_bluetooth(&mut self, product: u16) -> bool {
        self.look();
        self.api.device_list().any(|device| {
            device.product_id() == product
                && matches!(device.bus_type(), hidapi::BusType::Bluetooth)
        })
    }

    fn look(&mut self) {
        let _ = self.api.reset_devices();
        let _ = self.api.add_devices(VENDOR, 0);
    }
}

impl Way for RawHid {
    fn find(&mut self) -> Vec<Found> {
        self.look();
        self.api
            .device_list()
            .filter(|device| (device.usage_page(), device.usage()) == (USAGE_PAGE, USAGE))
            .map(|device| {
                // Opened twice, as one can only be used by one thread, and a
                // key, above all the emergency stop, never waits for a write.
                let opened = device.open_device(&self.api).and_then(|reader| {
                    let writer = device.open_device(&self.api)?;
                    Ok((reader, writer))
                });
                Found {
                    id: device.path().to_string_lossy().into_owned(),
                    pass_over: PASS_OVER,
                    open: Box::new(move |hear| {
                        let (reader, writer) = opened.map_err(|e| e.to_string())?;
                        open(reader, writer, hear)
                    }),
                }
            })
            .collect()
    }
}

struct Open {
    writer: HidDevice,
    open: Arc<AtomicBool>,
}

fn open(reader: HidDevice, writer: HidDevice, hear: Hear) -> Result<Box<dyn Talk>, String> {
    let open = Arc::new(AtomicBool::new(true));
    let listening = open.clone();
    thread::Builder::new()
        .name("pad keys".to_owned())
        .spawn(move || {
            let mut report = [0; REPORT];
            while listening.load(Ordering::Acquire) {
                match reader.read_timeout(&mut report, LISTEN) {
                    Ok(length) => {
                        if let Some(message) = message(&report[..length]) {
                            hear(Heard::Message(message));
                        }
                    }
                    Err(_) => {
                        hear(Heard::Gone);
                        return;
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Box::new(Open { writer, open }))
}

impl Talk for Open {
    fn write(&mut self, message: &[u8]) -> Result<(), String> {
        self.writer
            .write(&report(message))
            .map(drop)
            .map_err(|e| e.to_string())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.open.store(false, Ordering::Release);
    }
}

/// A message as a report, after the number of the report, which is none.
fn report(message: &[u8]) -> [u8; REPORT + 1] {
    let mut report = [0; REPORT + 1];
    report[1] = MARK;
    report[2..2 + message.len()].copy_from_slice(message);
    report
}

/// The message in a report, unless it is one of the Launcher's.
fn message(report: &[u8]) -> Option<&[u8]> {
    report.strip_prefix(&[MARK])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes themselves, since pads people have flashed read them.
    #[test]
    fn a_report_is_marked() {
        let sent = report(&[0x02, 6, 1]);
        assert_eq!(sent.len(), 33);
        assert_eq!(sent[..6], [0, 0xbc, 0x02, 6, 1, 0]);
        assert_eq!(message(&sent[1..]).unwrap()[..3], [0x02, 6, 1]);
        // The Launcher's, one no keyboard knows, and none.
        for other in [&[0x01, 0, 9][..], &[0xff], &[]] {
            assert_eq!(message(other), None);
        }
    }
}

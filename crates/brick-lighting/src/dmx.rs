//! DMX output (LT3): the looks of fixtures as channel values, sent by
//! Art-Net or sACN (E1.31) over the network, or through an ENTTEC DMX USB
//! Pro on a serial port, from a thread of its own so the UI never waits for
//! it.

use std::collections::BTreeMap;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use brick_project::{Channel, Color, Fixture, Look};

/// The channels of a universe.
pub const UNIVERSE_SIZE: usize = 512;

/// A universe's channel values.
pub type Universe = [u8; UNIVERSE_SIZE];

/// The port Art-Net is sent to.
const ART_NET_PORT: u16 = 6454;
/// The port sACN is sent to.
const SACN_PORT: u16 = 5568;

/// The shortest time between two sends of the universes, about 40 a second,
/// as fast as DMX refreshes.
const MIN_INTERVAL: Duration = Duration::from_millis(25);

/// How often unchanged universes are sent again, well within the 2.5
/// seconds after which an sACN receiver takes its source as lost.
const REFRESH: Duration = Duration::from_secs(1);

/// How long a serial port that could not be opened is left before trying
/// it again.
const REOPEN: Duration = Duration::from_secs(2);

/// How the program sends DMX, picked in Settings (F31).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    /// DMX fixtures are not sent anything.
    #[default]
    Off,
    ArtNet,
    Sacn,
    /// An ENTTEC DMX USB Pro, or an interface that speaks its protocol.
    UsbPro,
}

impl Protocol {
    pub const ALL: [Protocol; 4] = [
        Protocol::Off,
        Protocol::ArtNet,
        Protocol::Sacn,
        Protocol::UsbPro,
    ];

    pub fn label(self) -> String {
        match self {
            Protocol::Off => t!("app-settings-off"),
            Protocol::ArtNet => t!("dmx-art-net"),
            Protocol::Sacn => t!("dmx-sacn"),
            Protocol::UsbPro => t!("dmx-usb-pro"),
        }
    }
}

/// The DMX output picked in Settings (F31).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmxSettings {
    #[serde(default)]
    pub protocol: Protocol,
    /// Where Art-Net is sent: a node's address, or empty to broadcast.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub art_net_address: String,
    /// Where sACN is sent: a receiver's address, or empty for multicast.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sacn_address: String,
    /// The serial port of the USB interface.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub port: String,
}

/// A serial port an interface may be on: its path, and a name for it
/// with the product the port says it is, if it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerialPort {
    pub path: String,
    pub label: String,
}

/// The serial ports found, USB ones first, as the USB interface's port is
/// picked from them (F31).
pub fn serial_ports() -> Vec<SerialPort> {
    // Without libudev, ports are read from sysfs, which a sandbox may hide.
    if cfg!(target_os = "linux") && !std::path::Path::new("/sys/class/tty").is_dir() {
        return Vec::new();
    }
    let mut ports: Vec<(bool, SerialPort)> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|port| {
            let (usb, label) = match &port.port_type {
                serialport::SerialPortType::UsbPort(usb) => {
                    let product = [usb.manufacturer.as_deref(), usb.product.as_deref()]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" ");
                    let label = if product.is_empty() {
                        port.port_name.clone()
                    } else {
                        format!("{}  ({product})", port.port_name)
                    };
                    (true, label)
                }
                _ => (false, port.port_name.clone()),
            };
            (
                usb,
                SerialPort {
                    path: port.port_name,
                    label,
                },
            )
        })
        .collect();
    ports.sort_by(|(a_usb, a), (b_usb, b)| b_usb.cmp(a_usb).then_with(|| a.path.cmp(&b.path)));
    ports.into_iter().map(|(_, port)| port).collect()
}

/// Writes how `fixture` looks into `universe`, its channels from its
/// address on (LT3). Without an intensity channel its colors and white are
/// dimmed instead, and a white channel beside red, green, and blue gives as
/// much of the light as the color has in white.
pub fn encode(fixture: &Fixture, look: &Look, universe: &mut Universe) {
    let has = |channel: Channel| fixture.channels.iter().any(|c| c.same_kind(channel));
    let dimmer = has(Channel::Intensity);
    let mixes = has(Channel::Red) && has(Channel::Green) && has(Channel::Blue);
    let level = look.level();
    let [mut red, mut green, mut blue] = look.color.map_or([1.0; 3], Color::rgb);
    let mut white = 0.0;
    if has(Channel::White) {
        if mixes {
            white = red.min(green).min(blue);
            red -= white;
            green -= white;
            blue -= white;
        } else {
            white = 1.0;
        }
    }
    let scale = if dimmer { 1.0 } else { level };
    let temperature = match look.color {
        Some(Color::Kelvin(kelvin)) => {
            let [low, high] = fixture.kelvin.map(|k| k as f32);
            if (high - low).abs() < 1.0 {
                0.0
            } else {
                ((kelvin as f32 - low) / (high - low)).clamp(0.0, 1.0)
            }
        }
        _ => 0.5,
    };
    let fine = (level * 65_535.0).round() as u16;
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    let start = usize::from(fixture.address.max(1)) - 1;
    for (offset, channel) in fixture.channels.iter().enumerate() {
        let Some(slot) = universe.get_mut(start + offset) else {
            break;
        };
        *slot = match channel {
            Channel::Intensity if has(Channel::IntensityFine) => (fine >> 8) as u8,
            Channel::Intensity => byte(level),
            Channel::IntensityFine => (fine & 0xff) as u8,
            Channel::Red => byte(red * scale),
            Channel::Green => byte(green * scale),
            Channel::Blue => byte(blue * scale),
            Channel::White => byte(white * scale),
            Channel::Temperature => byte(temperature),
            Channel::Fixed(value) => *value,
        };
    }
}

/// The addresses of `fixture` in its universe, from 0, cut short at its
/// end.
pub fn slots(fixture: &Fixture) -> std::ops::Range<usize> {
    let start = (usize::from(fixture.address.max(1)) - 1).min(UNIVERSE_SIZE);
    start..(start + fixture.channels.len()).min(UNIVERSE_SIZE)
}

/// Art-Net's last universe (LT3), of the 32,768 its 15 bit addresses reach.
const ART_NET_UNIVERSES: u16 = 32_768;

/// An ArtDmx packet of `universe`, numbered from 1, so Art-Net's
/// Port-Address is one less (LT3).
pub fn art_dmx(universe: u16, sequence: u8, data: &Universe) -> Vec<u8> {
    let port = universe.saturating_sub(1);
    let mut packet = Vec::with_capacity(18 + UNIVERSE_SIZE);
    packet.extend_from_slice(b"Art-Net\0");
    // OpDmx, low byte first.
    packet.extend_from_slice(&0x5000u16.to_le_bytes());
    // Protocol version 14, high byte first.
    packet.extend_from_slice(&[0, 14]);
    packet.push(sequence);
    // The physical port it came from.
    packet.push(0);
    // SubUni, then Net: the Port-Address's low byte and its top 7 bits.
    packet.push((port & 0xff) as u8);
    packet.push(((port >> 8) & 0x7f) as u8);
    packet.extend_from_slice(&(UNIVERSE_SIZE as u16).to_be_bytes());
    packet.extend_from_slice(data);
    packet
}

/// An E1.31 data packet of `universe` from the source `cid` (LT3).
pub fn sacn(universe: u16, cid: &[u8; 16], sequence: u8, data: &Universe) -> Vec<u8> {
    const LENGTH: u16 = 638;
    let flags_length = |from: u16| (0x7000 | (LENGTH - from)).to_be_bytes();
    let mut packet = Vec::with_capacity(usize::from(LENGTH));
    // Root layer.
    packet.extend_from_slice(&0x0010u16.to_be_bytes());
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(b"ASC-E1.17\0\0\0");
    packet.extend_from_slice(&flags_length(16));
    packet.extend_from_slice(&4u32.to_be_bytes());
    packet.extend_from_slice(cid);
    // Framing layer.
    packet.extend_from_slice(&flags_length(38));
    packet.extend_from_slice(&2u32.to_be_bytes());
    let mut name = [0u8; 64];
    let source = b"Brick";
    name[..source.len()].copy_from_slice(source);
    packet.extend_from_slice(&name);
    // Priority, synchronization address, sequence, and options.
    packet.push(100);
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.push(sequence);
    packet.push(0);
    packet.extend_from_slice(&universe.to_be_bytes());
    // DMP layer.
    packet.extend_from_slice(&flags_length(115));
    packet.push(0x02);
    packet.push(0xa1);
    packet.extend_from_slice(&0u16.to_be_bytes());
    packet.extend_from_slice(&1u16.to_be_bytes());
    packet.extend_from_slice(&(UNIVERSE_SIZE as u16 + 1).to_be_bytes());
    // The start code, then the channels.
    packet.push(0);
    packet.extend_from_slice(data);
    packet
}

/// The multicast group an sACN universe is sent to.
pub fn sacn_group(universe: u16) -> Ipv4Addr {
    let [high, low] = universe.to_be_bytes();
    Ipv4Addr::new(239, 255, high, low)
}

/// An ENTTEC DMX USB Pro message sending `data` to its DMX port (LT3).
pub fn usb_pro(data: &Universe) -> Vec<u8> {
    let length = (UNIVERSE_SIZE as u16 + 1).to_le_bytes();
    let mut message = Vec::with_capacity(UNIVERSE_SIZE + 6);
    // Start of message, then label 6, Output Only Send DMX Packet Request.
    message.extend_from_slice(&[0x7e, 6, length[0], length[1], 0]);
    message.extend_from_slice(data);
    message.push(0xe7);
    message
}

/// What the sending thread shares with the program.
#[derive(Default)]
struct Shared {
    /// The universes to send, by number from 1.
    universes: BTreeMap<u16, Box<Universe>>,
    /// Counts the changes asked for.
    changed: u64,
    /// The change last sent, or tried and failed.
    sent: u64,
    stop: bool,
}

/// Sends universes in the background, again whenever they change and every
/// second meanwhile (LT3).
pub struct DmxSender {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    errors: mpsc::Receiver<String>,
    thread: Option<thread::JoinHandle<()>>,
}

impl DmxSender {
    /// Starts sending as `settings` picks, or `None` while DMX is off.
    pub fn start(settings: &DmxSettings) -> Option<Self> {
        let transport = match settings.protocol {
            Protocol::Off => return None,
            Protocol::ArtNet => Transport::ArtNet {
                address: settings.art_net_address.trim().to_owned(),
                socket: None,
            },
            Protocol::Sacn => Transport::Sacn {
                address: settings.sacn_address.trim().to_owned(),
                socket: None,
                cid: source_id(),
            },
            Protocol::UsbPro => Transport::UsbPro {
                path: settings.port.trim().to_owned(),
                port: None,
                retry: None,
            },
        };
        let shared = Arc::new((Mutex::new(Shared::default()), Condvar::new()));
        let (report, errors) = mpsc::channel();
        let worker = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("dmx".into())
            .spawn(move || run(&worker, transport, &report))
            .ok()?;
        Some(Self {
            shared,
            errors,
            thread: Some(thread),
        })
    }

    /// Sends `universes` from now on.
    pub fn send(&self, universes: &BTreeMap<u16, Box<Universe>>) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.universes = universes.clone();
        shared.changed += 1;
        wake.notify_one();
    }

    /// Whether the universes last asked for have been sent, or failed to
    /// be.
    pub fn settled(&self) -> bool {
        let shared = self
            .shared
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.sent >= shared.changed
    }

    /// Why sending failed, once for each time it starts failing.
    pub fn errors(&self) -> Vec<String> {
        self.errors.try_iter().collect()
    }
}

impl Drop for DmxSender {
    fn drop(&mut self) {
        {
            let (lock, wake) = &*self.shared;
            lock.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .stop = true;
            wake.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Where the universes go, opened when first sent to.
enum Transport {
    ArtNet {
        address: String,
        socket: Option<(UdpSocket, SocketAddr)>,
    },
    Sacn {
        address: String,
        socket: Option<(UdpSocket, Option<IpAddr>)>,
        cid: [u8; 16],
    },
    UsbPro {
        path: String,
        port: Option<Box<dyn serialport::SerialPort>>,
        /// When a port that could not be opened is tried again.
        retry: Option<Instant>,
    },
}

impl Transport {
    fn send(
        &mut self,
        universes: &BTreeMap<u16, Box<Universe>>,
        sequences: &mut BTreeMap<u16, u8>,
    ) -> Result<(), String> {
        let mut next = |universe: u16| {
            // 0 turns sequencing off, so it is skipped.
            let sequence = sequences.entry(universe).or_insert(0);
            *sequence = sequence.wrapping_add(1).max(1);
            *sequence
        };
        match self {
            Transport::ArtNet { address, socket } => {
                let (udp, target) = match socket {
                    Some(open) => &*open,
                    None => socket.insert(open_art_net(address)?),
                };
                for (universe, data) in universes {
                    // Its number would be sent as another universe's.
                    if *universe > ART_NET_UNIVERSES {
                        return Err(t!(
                            "error-dmx-universe",
                            universe = *universe,
                            last = ART_NET_UNIVERSES
                        ));
                    }
                    let packet = art_dmx(*universe, next(*universe), data);
                    if let Err(e) = udp.send_to(&packet, *target) {
                        *socket = None;
                        return Err(t!("error-dmx-send", error = e.to_string()));
                    }
                }
                Ok(())
            }
            Transport::Sacn {
                address,
                socket,
                cid,
            } => {
                let (udp, unicast) = match socket {
                    Some(open) => &*open,
                    None => socket.insert(open_sacn(address)?),
                };
                for (universe, data) in universes {
                    let target = unicast.unwrap_or(IpAddr::V4(sacn_group(*universe)));
                    let packet = sacn(*universe, cid, next(*universe), data);
                    if let Err(e) = udp.send_to(&packet, SocketAddr::new(target, SACN_PORT)) {
                        *socket = None;
                        return Err(t!("error-dmx-send", error = e.to_string()));
                    }
                }
                Ok(())
            }
            Transport::UsbPro { path, port, retry } => {
                let open = match port {
                    Some(open) => open,
                    None => {
                        if retry.is_some_and(|at| Instant::now() < at) {
                            return Err(String::new());
                        }
                        if path.is_empty() {
                            *retry = Some(Instant::now() + REOPEN);
                            return Err(t!("error-dmx-no-port"));
                        }
                        match serialport::new(path.as_str(), 115_200)
                            .timeout(Duration::from_millis(500))
                            .open()
                        {
                            Ok(opened) => port.insert(opened),
                            Err(e) => {
                                *retry = Some(Instant::now() + REOPEN);
                                return Err(t!(
                                    "error-dmx-open-port",
                                    port = path.as_str(),
                                    error = e.to_string()
                                ));
                            }
                        }
                    }
                };
                // The interface has one DMX port, universe 1's.
                let data = universes.get(&1).map_or([0; UNIVERSE_SIZE], |data| **data);
                let written = open.write_all(&usb_pro(&data)).and_then(|()| open.flush());
                if let Err(e) = written {
                    *port = None;
                    *retry = Some(Instant::now() + REOPEN);
                    return Err(t!(
                        "error-dmx-write-port",
                        port = path.as_str(),
                        error = e.to_string()
                    ));
                }
                Ok(())
            }
        }
    }
}

/// A socket that broadcasts Art-Net, or sends it to the node at `address`.
fn open_art_net(address: &str) -> Result<(UdpSocket, SocketAddr), String> {
    let target = if address.is_empty() {
        SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), ART_NET_PORT)
    } else {
        resolve(address, ART_NET_PORT)?
    };
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|e| t!("error-dmx-socket", error = e.to_string()))?;
    socket
        .set_broadcast(true)
        .map_err(|e| t!("error-dmx-socket", error = e.to_string()))?;
    Ok((socket, target))
}

/// A socket that multicasts sACN, or sends it to the receiver at `address`.
fn open_sacn(address: &str) -> Result<(UdpSocket, Option<IpAddr>), String> {
    let target = if address.is_empty() {
        None
    } else {
        Some(resolve(address, SACN_PORT)?.ip())
    };
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|e| t!("error-dmx-socket", error = e.to_string()))?;
    Ok((socket, target))
}

/// The address a name or IP address typed in Settings stands for.
fn resolve(address: &str, port: u16) -> Result<SocketAddr, String> {
    (address, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut found| found.find(SocketAddr::is_ipv4))
        .ok_or_else(|| t!("error-dmx-address", address = address))
}

/// An sACN source's id, made fresh each time the program runs.
fn source_id() -> [u8; 16] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut id = (nanos ^ (u128::from(std::process::id()) << 64)).to_be_bytes();
    // A version 4 UUID's marks.
    id[6] = (id[6] & 0x0f) | 0x40;
    id[8] = (id[8] & 0x3f) | 0x80;
    id
}

/// Sends the universes whenever they change, and every [`REFRESH`]
/// meanwhile, no faster than [`MIN_INTERVAL`], until told to stop.
fn run(shared: &(Mutex<Shared>, Condvar), mut transport: Transport, report: &mpsc::Sender<String>) {
    let (lock, wake) = shared;
    let mut sequences = BTreeMap::new();
    let mut last: Option<Instant> = None;
    let mut failing = false;
    loop {
        let (universes, change) = {
            let mut state = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            loop {
                if state.stop {
                    return;
                }
                let since = last.map_or(REFRESH, |at| at.elapsed());
                let changed = state.changed > state.sent;
                if !state.universes.is_empty() && (changed || since >= REFRESH) {
                    break;
                }
                let wait = if state.universes.is_empty() {
                    REFRESH
                } else {
                    REFRESH.saturating_sub(since)
                };
                state = wake
                    .wait_timeout(state, wait)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0;
            }
            (state.universes.clone(), state.changed)
        };
        if let Some(at) = last {
            thread::sleep(MIN_INTERVAL.saturating_sub(at.elapsed()));
        }
        last = Some(Instant::now());
        match transport.send(&universes, &mut sequences) {
            Ok(()) => failing = false,
            Err(error) => {
                if !failing && !error.is_empty() {
                    let _ = report.send(error);
                }
                failing = true;
            }
        }
        // A failure is reported rather than waited on, so it never holds up
        // a capture (LT11).
        lock.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .sent = change;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use brick_project::{Color, Preset, Rgb};

    fn fixture(preset: Preset) -> Fixture {
        Fixture {
            device: Some(1),
            universe: 1,
            address: 10,
            channels: preset.channels(),
            kelvin: [2_700, 6_500],
        }
    }

    fn look(intensity: f32, color: Option<Color>) -> Look {
        Look { intensity, color }
    }

    #[test]
    fn a_dimmer_takes_the_intensity() {
        let mut universe = [0; UNIVERSE_SIZE];
        encode(&fixture(Preset::Dimmer), &look(50.0, None), &mut universe);
        assert_eq!(universe[9], 128);
        assert_eq!(universe[8], 0);
        assert_eq!(universe[10], 0);
    }

    #[test]
    fn sixteen_bit_dimming_splits_the_intensity() {
        let mut universe = [0; UNIVERSE_SIZE];
        encode(&fixture(Preset::Dimmer16), &look(50.0, None), &mut universe);
        assert_eq!(u16::from_be_bytes([universe[9], universe[10]]), 32_768);
    }

    #[test]
    fn colors_are_dimmed_without_an_intensity_channel() {
        let orange = Some(Color::Rgb(Rgb([255, 128, 0])));
        let mut universe = [0; UNIVERSE_SIZE];
        encode(&fixture(Preset::Rgb), &look(50.0, orange), &mut universe);
        assert_eq!(&universe[9..12], &[128, 64, 0]);
        let mut universe = [0; UNIVERSE_SIZE];
        encode(
            &fixture(Preset::DimmerRgb),
            &look(50.0, orange),
            &mut universe,
        );
        assert_eq!(&universe[9..13], &[128, 255, 128, 0]);
    }

    #[test]
    fn white_comes_from_the_white_channel() {
        let white = Some(Color::Rgb(Rgb([255, 255, 255])));
        let mut universe = [0; UNIVERSE_SIZE];
        encode(
            &fixture(Preset::DimmerRgbw),
            &look(100.0, white),
            &mut universe,
        );
        assert_eq!(&universe[9..14], &[255, 0, 0, 0, 255]);
    }

    #[test]
    fn color_temperature_spans_the_fixtures_range() {
        let mut universe = [0; UNIVERSE_SIZE];
        let warm = look(100.0, Some(Color::Kelvin(2_700)));
        encode(&fixture(Preset::DimmerTemperature), &warm, &mut universe);
        assert_eq!(&universe[9..11], &[255, 0]);
        let middle = look(100.0, Some(Color::Kelvin(4_600)));
        encode(&fixture(Preset::DimmerTemperature), &middle, &mut universe);
        assert_eq!(universe[10], 128);
        let past = look(100.0, Some(Color::Kelvin(9_000)));
        encode(&fixture(Preset::DimmerTemperature), &past, &mut universe);
        assert_eq!(universe[10], 255);
    }

    #[test]
    fn fixed_channels_keep_their_value_and_the_end_is_kept() {
        let fixture = Fixture {
            address: 511,
            channels: vec![Channel::Fixed(7), Channel::Intensity, Channel::Red],
            ..fixture(Preset::Dimmer)
        };
        let mut universe = [0; UNIVERSE_SIZE];
        encode(&fixture, &look(100.0, None), &mut universe);
        assert_eq!(&universe[510..], &[7, 255]);
        assert_eq!(slots(&fixture), 510..512);
    }

    #[test]
    fn art_net_numbers_universes_from_zero() {
        let mut data = [0; UNIVERSE_SIZE];
        data[0] = 9;
        let packet = art_dmx(1, 3, &data);
        assert_eq!(packet.len(), 530);
        assert_eq!(&packet[..8], b"Art-Net\0");
        assert_eq!(&packet[8..10], &[0x00, 0x50]);
        assert_eq!(&packet[10..12], &[0, 14]);
        assert_eq!(packet[12], 3);
        assert_eq!(&packet[14..16], &[0, 0]);
        assert_eq!(&packet[16..18], &[2, 0]);
        assert_eq!(packet[18], 9);
        // Universe 300 is Port-Address 299: Net 1, SubUni 43.
        let packet = art_dmx(300, 1, &data);
        assert_eq!(&packet[14..16], &[43, 1]);
    }

    #[test]
    fn sacn_packets_follow_e131() {
        let mut data = [0; UNIVERSE_SIZE];
        data[0] = 9;
        data[511] = 255;
        let cid = [7; 16];
        let packet = sacn(258, &cid, 5, &data);
        assert_eq!(packet.len(), 638);
        // Every byte before the channels, layer by layer as E1.31 lays them
        // out: a receiver drops a packet with any of them wrong.
        let mut name = [0; 64];
        name[..5].copy_from_slice(b"Brick");
        let header: [&[u8]; 8] = [
            // Root layer: preamble and postamble sizes, the packet
            // identifier, flags and length, VECTOR_ROOT_E131_DATA, the CID.
            &[0x00, 0x10, 0x00, 0x00],
            b"ASC-E1.17\0\0\0",
            &[0x72, 0x6e, 0x00, 0x00, 0x00, 0x04],
            &cid,
            // Framing layer: flags and length, VECTOR_E131_DATA_PACKET, the
            // source name, priority, synchronization address, sequence
            // number, options, universe.
            &[0x72, 0x58, 0x00, 0x00, 0x00, 0x02],
            &name,
            &[100, 0x00, 0x00, 5, 0x00, 0x01, 0x02],
            // DMP layer: flags and length, VECTOR_DMP_SET_PROPERTY, address
            // and data type, first address, increment, property count, and
            // the start code.
            &[
                0x72, 0x0b, 0x02, 0xa1, 0x00, 0x00, 0x00, 0x01, 0x02, 0x01, 0x00,
            ],
        ];
        assert_eq!(&packet[..126], header.concat().as_slice());
        assert_eq!(&packet[126..], &data);
        assert_eq!(sacn_group(258), Ipv4Addr::new(239, 255, 1, 2));
    }

    #[test]
    fn usb_pro_messages_frame_the_channels() {
        let mut data = [0; UNIVERSE_SIZE];
        data[0] = 1;
        let message = usb_pro(&data);
        assert_eq!(message.len(), 518);
        assert_eq!(&message[..6], &[0x7e, 6, 0x01, 0x02, 0, 1]);
        assert_eq!(message[517], 0xe7);
    }

    #[test]
    fn universes_reach_the_network() {
        let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let port = receiver.local_addr().unwrap().port();
        let mut transport = Transport::ArtNet {
            address: String::new(),
            socket: Some((
                UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap(),
                SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            )),
        };
        let mut universes = BTreeMap::new();
        universes.insert(2, Box::new([42; UNIVERSE_SIZE]));
        transport.send(&universes, &mut BTreeMap::new()).unwrap();
        let mut buffer = [0; 1024];
        let read = receiver.recv(&mut buffer).unwrap();
        assert_eq!(read, 530);
        assert_eq!(buffer[14], 1);
        assert_eq!(buffer[18], 42);
    }

    #[test]
    fn a_missing_serial_port_is_reported_and_does_not_hold_up() {
        let sender = DmxSender::start(&DmxSettings {
            protocol: Protocol::UsbPro,
            port: "/nonexistent/brick-dmx".into(),
            ..DmxSettings::default()
        })
        .unwrap();
        let mut universes = BTreeMap::new();
        universes.insert(1, Box::new([0; UNIVERSE_SIZE]));
        sender.send(&universes);
        let started = Instant::now();
        while !sender.settled() {
            assert!(started.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(5));
        }
        let started = Instant::now();
        let mut errors = Vec::new();
        while errors.is_empty() && started.elapsed() < Duration::from_secs(5) {
            errors = sender.errors();
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    /// LT3, LT12: Art-Net's addresses are 15 bits, so a universe past them
    /// would be sent as another one's and set that one's lights.
    #[test]
    fn a_universe_art_net_does_not_have_is_an_error() {
        let node = UdpSocket::bind("127.0.0.1:0").unwrap();
        node.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut transport = Transport::ArtNet {
            address: String::new(),
            socket: Some((socket, node.local_addr().unwrap())),
        };
        let data = Box::new([7; UNIVERSE_SIZE]);
        let last = BTreeMap::from([(ART_NET_UNIVERSES, data.clone())]);
        transport.send(&last, &mut BTreeMap::new()).unwrap();
        let mut packet = [0; 1024];
        let (length, _) = node.recv_from(&mut packet).unwrap();
        assert_eq!((length, &packet[14..16]), (530, &[0xff, 0x7f][..]));

        let past = BTreeMap::from([(ART_NET_UNIVERSES + 1, data)]);
        assert_eq!(
            transport.send(&past, &mut BTreeMap::new()),
            Err(t!("error-dmx-universe", universe = 32_769, last = 32_768))
        );
        node.set_nonblocking(true).unwrap();
        assert!(node.recv_from(&mut packet).is_err(), "it was sent");
    }
}

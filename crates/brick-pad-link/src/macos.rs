//! Pads over Bluetooth on macOS, through Core Bluetooth (CL5).
//!
//! macOS asks the user before a program may use Bluetooth, so this is only
//! begun once a pad is connected over it, which IOKit tells anyone.
//!
//! Core Bluetooth answers on a queue of its own. What it says goes to the
//! thread of the link through a channel, and what the pad says goes straight
//! to the listener.

use std::rc::Rc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_bluetooth::{
    CBCentralManager, CBCentralManagerDelegate, CBCharacteristic, CBCharacteristicWriteType,
    CBManagerState, CBPeripheral, CBPeripheralDelegate, CBService, CBUUID,
};
use objc2_foundation::{NSArray, NSData, NSError, NSObject, NSObjectProtocol, NSString};

use crate::raw_hid::RawHid;
use crate::session::{Found, Hear, Heard, Talk, Way};

/// The pad's service, where the program writes to it, and where it hears
/// from it (CL5).
const SERVICE: &str = "73445e20-f475-47b7-a344-f757c673e848";
const TO_PAD: &str = "73445e21-f475-47b7-a344-f757c673e848";
const FROM_PAD: &str = "73445e22-f475-47b7-a344-f757c673e848";
/// The Keychron V0 Ultra 8K.
const PRODUCT: u16 = 0x0c00;

/// How long each step of connecting may take.
const STEP: Duration = Duration::from_secs(5);
/// How long a pad that did not answer is left alone, such as one with
/// firmware from before the messages.
const PASS_OVER: Duration = Duration::from_secs(30);

/// Something Core Bluetooth finished, and why not if it failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Connected,
    Services,
    Characteristics,
    Listening,
}

type Done = (Step, Result<(), String>);

struct Heed {
    steps: mpsc::Sender<Done>,
    /// Who hears the pad being talked to.
    hear: Mutex<Option<Hear>>,
}

impl Heed {
    fn step(&self, step: Step, error: Option<&NSError>) {
        let result = error.map_or(Ok(()), |e| Err(e.localizedDescription().to_string()));
        let _ = self.steps.send((step, result));
    }

    fn tell(&self, heard: Heard) {
        let hear = self.hear.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(hear) = &*hear {
            hear(heard);
        }
    }

    fn set(&self, hear: Option<Hear>) {
        *self.hear.lock().unwrap_or_else(PoisonError::into_inner) = hear;
    }
}

define_class!(
    /// Hears from Core Bluetooth on its queue.
    // SAFETY: NSObject has no subclassing requirements, and the class does
    // not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "BrickPadDelegate"]
    #[ivars = Heed]
    struct Delegate;

    // SAFETY: NSObjectProtocol has no extra requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the methods below have the signatures the protocol declares.
    unsafe impl CBCentralManagerDelegate for Delegate {
        #[unsafe(method(centralManagerDidUpdateState:))]
        fn state_changed(&self, _central: &CBCentralManager) {
            // Asked for each time a pad is looked for. A pad being talked to
            // is gone when Bluetooth is turned off.
            self.ivars().tell(Heard::Gone);
        }

        #[unsafe(method(centralManager:didConnectPeripheral:))]
        fn connected(&self, _central: &CBCentralManager, _peripheral: &CBPeripheral) {
            self.ivars().step(Step::Connected, None);
        }

        #[unsafe(method(centralManager:didFailToConnectPeripheral:error:))]
        fn not_connected(
            &self,
            _central: &CBCentralManager,
            _peripheral: &CBPeripheral,
            error: Option<&NSError>,
        ) {
            let why = error.map_or_else(
                || "it did not connect".to_owned(),
                |e| e.localizedDescription().to_string(),
            );
            let _ = self.ivars().steps.send((Step::Connected, Err(why)));
        }

        #[unsafe(method(centralManager:didDisconnectPeripheral:error:))]
        fn disconnected(
            &self,
            _central: &CBCentralManager,
            _peripheral: &CBPeripheral,
            _error: Option<&NSError>,
        ) {
            self.ivars().tell(Heard::Gone);
        }
    }

    // SAFETY: the methods below have the signatures the protocol declares.
    unsafe impl CBPeripheralDelegate for Delegate {
        #[unsafe(method(peripheral:didDiscoverServices:))]
        fn found_services(&self, _peripheral: &CBPeripheral, error: Option<&NSError>) {
            self.ivars().step(Step::Services, error);
        }

        #[unsafe(method(peripheral:didDiscoverCharacteristicsForService:error:))]
        fn found_characteristics(
            &self,
            _peripheral: &CBPeripheral,
            _service: &CBService,
            error: Option<&NSError>,
        ) {
            self.ivars().step(Step::Characteristics, error);
        }

        #[unsafe(method(peripheral:didUpdateNotificationStateForCharacteristic:error:))]
        fn listening(
            &self,
            _peripheral: &CBPeripheral,
            _characteristic: &CBCharacteristic,
            error: Option<&NSError>,
        ) {
            self.ivars().step(Step::Listening, error);
        }

        #[unsafe(method(peripheral:didUpdateValueForCharacteristic:error:))]
        fn said(
            &self,
            _peripheral: &CBPeripheral,
            characteristic: &CBCharacteristic,
            error: Option<&NSError>,
        ) {
            if error.is_some() {
                return;
            }
            // SAFETY: a plain property read on a valid characteristic.
            if let Some(value) = unsafe { characteristic.value() } {
                self.ivars().tell(Heard::Message(&value.to_vec()));
            }
        }

        #[unsafe(method(peripheral:didWriteValueForCharacteristic:error:))]
        fn written(
            &self,
            _peripheral: &CBPeripheral,
            _characteristic: &CBCharacteristic,
            error: Option<&NSError>,
        ) {
            if error.is_some() {
                self.ivars().tell(Heard::Gone);
            }
        }

        #[unsafe(method(peripheral:didModifyServices:))]
        fn services_changed(&self, _peripheral: &CBPeripheral, _gone: &NSArray<CBService>) {
            self.ivars().tell(Heard::Gone);
        }
    }
);

impl Delegate {
    fn new(steps: mpsc::Sender<Done>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Heed {
            steps,
            hear: Mutex::new(None),
        });
        // SAFETY: NSObject's init has this signature and always succeeds.
        unsafe { msg_send![super(this), init] }
    }
}

fn uuid(text: &str) -> Retained<CBUUID> {
    // SAFETY: the text is one of the valid UUIDs above.
    unsafe { CBUUID::UUIDWithString(&NSString::from_str(text)) }
}

struct Central {
    manager: Retained<CBCentralManager>,
    /// The manager and the pad do not keep it.
    delegate: Retained<Delegate>,
    steps: mpsc::Receiver<Done>,
}

impl Central {
    fn new() -> Self {
        let (sender, steps) = mpsc::channel();
        let delegate = Delegate::new(sender);
        let queue = DispatchQueue::new("com.aquamorph.brick.pad", None);
        // SAFETY: the delegate lives as long as the manager, and hears on a
        // serial queue of its own.
        let manager = unsafe {
            CBCentralManager::initWithDelegate_queue(
                CBCentralManager::alloc(),
                Some(ProtocolObject::from_ref(&*delegate)),
                Some(&queue),
            )
        };
        Self {
            manager,
            delegate,
            steps,
        }
    }

    /// The pads macOS is connected to, once the user allowed Bluetooth.
    fn pads(&self) -> Vec<Retained<CBPeripheral>> {
        // SAFETY: a plain property read, then a query, which only needs the
        // manager to be on.
        unsafe {
            if self.manager.state() != CBManagerState::PoweredOn {
                return Vec::new();
            }
            self.manager
                .retrieveConnectedPeripheralsWithServices(&NSArray::from_retained_slice(&[uuid(
                    SERVICE,
                )]))
                .to_vec()
        }
    }

    /// Waits for Core Bluetooth to finish `wanted`.
    fn finish(&self, wanted: Step) -> Result<(), String> {
        let until = Instant::now() + STEP;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.steps.recv_timeout(left) {
                Ok((step, result)) if step == wanted => return result,
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    return Err(format!("it took too long ({wanted:?})"));
                }
            }
        }
    }
}

/// Pads over Bluetooth.
pub(crate) struct Bluetooth {
    hid: RawHid,
    central: Option<Rc<Central>>,
}

impl Bluetooth {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            hid: RawHid::new()?,
            central: None,
        })
    }
}

impl Way for Bluetooth {
    fn find(&mut self) -> Vec<Found> {
        if !self.hid.has_bluetooth(PRODUCT) {
            return Vec::new();
        }
        // On at the earliest the next time a pad is looked for.
        let central = self.central.get_or_insert_with(|| Rc::new(Central::new()));
        central
            .pads()
            .into_iter()
            .map(|pad| {
                let central = central.clone();
                Found {
                    // SAFETY: a plain property read on a valid peripheral.
                    id: unsafe { pad.identifier() }.UUIDString().to_string(),
                    pass_over: PASS_OVER,
                    open: Box::new(move |hear| open(central, pad, hear)),
                }
            })
            .collect()
    }
}

/// A pad being talked to.
struct Open {
    central: Rc<Central>,
    pad: Retained<CBPeripheral>,
    to_pad: Option<Retained<CBCharacteristic>>,
}

fn open(
    central: Rc<Central>,
    pad: Retained<CBPeripheral>,
    hear: Hear,
) -> Result<Box<dyn Talk>, String> {
    // What came too late for the last pad.
    while central.steps.try_recv().is_ok() {}
    let mut open = Open {
        central,
        pad,
        to_pad: None,
    };
    let central = &open.central;
    // SAFETY: the pad came from this manager, and `open` keeps it and the
    // delegate until the connection is let go of.
    unsafe {
        open.pad
            .setDelegate(Some(ProtocolObject::from_ref(&*central.delegate)));
        central.manager.connectPeripheral_options(&open.pad, None);
    }
    central.finish(Step::Connected)?;

    // SAFETY: the pad is connected.
    unsafe {
        open.pad
            .discoverServices(Some(&NSArray::from_retained_slice(&[uuid(SERVICE)])));
    }
    central.finish(Step::Services)?;
    let wanted = uuid(SERVICE);
    // SAFETY: plain property reads on what was discovered.
    let service = unsafe { open.pad.services() }
        .and_then(|all| {
            // SAFETY: as above.
            (all.to_vec().into_iter()).find(|s| unsafe { s.UUID() } == wanted)
        })
        .ok_or("it does not have the link")?;

    let both = NSArray::from_retained_slice(&[uuid(TO_PAD), uuid(FROM_PAD)]);
    // SAFETY: the service is one of the pad's.
    unsafe {
        open.pad
            .discoverCharacteristics_forService(Some(&both), &service);
    }
    central.finish(Step::Characteristics)?;
    let characteristic = |text: &str| {
        let wanted = uuid(text);
        // SAFETY: plain property reads on what was discovered.
        unsafe { service.characteristics() }
            .and_then(|all| {
                // SAFETY: as above.
                (all.to_vec().into_iter()).find(|c| unsafe { c.UUID() } == wanted)
            })
            .ok_or("it does not have the link")
    };
    let to_pad = characteristic(TO_PAD)?;
    let from_pad = characteristic(FROM_PAD)?;

    central.delegate.ivars().set(Some(hear));
    // SAFETY: the characteristic is one of the pad's, and can notify.
    unsafe { open.pad.setNotifyValue_forCharacteristic(true, &from_pad) };
    central.finish(Step::Listening)?;
    open.to_pad = Some(to_pad);
    Ok(Box::new(open))
}

impl Talk for Open {
    fn write(&mut self, message: &[u8]) -> Result<(), String> {
        let to_pad = self.to_pad.as_ref().ok_or("it is not connected")?;
        // SAFETY: the characteristic is one of the pad's, and takes writes
        // with an answer. One to a pad that is gone does nothing.
        unsafe {
            self.pad.writeValue_forCharacteristic_type(
                &NSData::with_bytes(message),
                to_pad,
                CBCharacteristicWriteType::WithResponse,
            );
        }
        Ok(())
    }
}

/// Lets go of the program's own connection. The keyboard keeps macOS's.
impl Drop for Open {
    fn drop(&mut self) {
        self.central.delegate.ivars().set(None);
        // SAFETY: the pad came from this manager.
        unsafe {
            self.pad.setDelegate(None);
            self.central.manager.cancelPeripheralConnection(&self.pad);
        }
    }
}

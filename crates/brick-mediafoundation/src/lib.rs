//! Safe access to Media Foundation video capture devices, the Windows webcam
//! API (C2).
//!
//! This crate holds all of the unsafe code needed to talk to Media Foundation
//! (R4). The rest of Brick only sees the safe API: [`devices`],
//! [`Device`] and its [`ExtensionUnit`]s, and [`video::VideoReader`] for
//! reference videos.
//!
//! Almost every Media Foundation call is `unsafe` in the Rust bindings only
//! because the bindings cannot check COM's rules for themselves. The
//! invariants the calls here rely on are:
//!
//! - Every thread that touches a Media Foundation object has joined the
//!   multithreaded COM apartment first ([`startup`]). Objects in that
//!   apartment may be used from any thread in it, which is what lets a
//!   [`Device`] move between threads and hand its reader to the thread that
//!   reads frames.
//! - Every interface pointer comes from a successful call, so it is valid,
//!   and the bindings release it exactly once when it is dropped.
//! - Memory Media Foundation allocates for the caller is freed with
//!   `CoTaskMemFree`, as its documentation requires, and only once.
//! - Media buffers are only read between their `Lock` and `Unlock` calls,
//!   and only within the bounds the lock reports.
//! - Kernel streaming property requests are given buffers exactly as long
//!   as the lengths passed with them.

#![cfg(target_os = "windows")]

pub mod video;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    E_ACCESSDENIED, ERROR_DEVICE_NOT_CONNECTED, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA,
    RPC_E_CHANGED_MODE,
};
use windows::Win32::Media::DirectShow::{
    CameraControl_Exposure, CameraControl_Flags_Auto, CameraControl_Flags_Manual,
    CameraControl_Focus, CameraControl_Zoom, IAMCameraControl, IAMVideoProcAmp,
    VideoProcAmp_BacklightCompensation, VideoProcAmp_Brightness, VideoProcAmp_Contrast,
    VideoProcAmp_Flags_Auto, VideoProcAmp_Flags_Manual, VideoProcAmp_Gain, VideoProcAmp_Saturation,
    VideoProcAmp_Sharpness, VideoProcAmp_WhiteBalance,
};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, IKsTopologyInfo, KSIDENTIFIER, KSNODETYPE_DEV_SPECIFIC, KSP_NODE,
    KSPROPERTY_DESCRIPTION, KSPROPERTY_MEMBER_FLAG_DEFAULT, KSPROPERTY_MEMBER_RANGES,
    KSPROPERTY_MEMBER_STEPPEDRANGES, KSPROPERTY_MEMBER_VALUES, KSPROPERTY_MEMBERSHEADER,
    KSPROPERTY_TYPE_BASICSUPPORT, KSPROPERTY_TYPE_DEFAULTVALUES, KSPROPERTY_TYPE_GET,
    KSPROPERTY_TYPE_SET, KSPROPERTY_TYPE_TOPOLOGY,
};
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer2, IMFActivate, IMFAttributes, IMFMediaBuffer, IMFMediaSource, IMFMediaType,
    IMFMediaTypeHandler, IMFSample, IMFSourceReader, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
    MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED, MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED,
    MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE,
    MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN,
    MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
    MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED, MF_SOURCE_READERF_ENDOFSTREAM,
    MF_SOURCE_READERF_ERROR, MF_VERSION, MF2DBuffer_LockFlags_Read, MFCreateAttributes,
    MFCreateDeviceSource, MFCreateMediaType, MFCreateSourceReaderFromMediaSource,
    MFEnumDeviceSources, MFMediaType_Video, MFSTARTUP_LITE, MFStartup, MFVideoFormat_I420,
    MFVideoFormat_IYUV, MFVideoFormat_MJPG, MFVideoFormat_NV12, MFVideoFormat_RGB24,
    MFVideoFormat_RGB32, MFVideoFormat_YUY2,
};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::core::{BOOL, GUID, HSTRING, Interface, PCWSTR, PWSTR};

/// The source reader's first video stream.
const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// Picture formats the source reader can turn into RGB with the decoders and
/// converters every Windows install has.
const READABLE: [GUID; 7] = [
    MFVideoFormat_NV12,
    MFVideoFormat_YUY2,
    MFVideoFormat_MJPG,
    MFVideoFormat_I420,
    MFVideoFormat_IYUV,
    MFVideoFormat_RGB32,
    MFVideoFormat_RGB24,
];

/// Membership of the multithreaded COM apartment for the current thread,
/// left when the thread ends.
struct Apartment {
    joined: bool,
}

impl Apartment {
    fn join() -> Self {
        // SAFETY: called once per thread, with no reserved pointer. A thread
        // already in a single threaded apartment gets RPC_E_CHANGED_MODE and
        // keeps it; Media Foundation's objects work from either.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            joined: result.is_ok() && result != RPC_E_CHANGED_MODE,
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.joined {
            // SAFETY: balances the successful CoInitializeEx on this thread.
            // Objects owned by the thread were dropped before thread local
            // storage is destroyed.
            unsafe { CoUninitialize() };
        }
    }
}

thread_local! {
    static APARTMENT: Apartment = Apartment::join();
}

/// Joins the COM apartment on this thread and starts Media Foundation, once
/// for the process. Every public entry point calls this first.
fn startup() -> io::Result<()> {
    APARTMENT.with(|_| ());
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    STARTED
        .get_or_init(|| {
            // SAFETY: MFStartup has no preconditions. It is never balanced
            // by MFShutdown, so Media Foundation stays up for the process.
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }.map_err(|e| e.message())
        })
        .clone()
        .map_err(io::Error::other)
}

/// A video capture device found by [`devices`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// The device's symbolic link. Stays the same while the device is
    /// plugged into the same port, across restarts and reboots.
    pub link: String,
    /// The device's name, such as "Integrated Camera".
    pub name: String,
}

/// The video capture devices currently connected.
pub fn devices() -> Vec<DeviceInfo> {
    activations()
        .unwrap_or_default()
        .iter()
        .filter_map(|activate| {
            Some(DeviceInfo {
                link: string(
                    activate,
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                )?,
                name: string(activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)?,
            })
        })
        .collect()
}

fn is_connected(link: &str) -> bool {
    devices().iter().any(|d| d.link.eq_ignore_ascii_case(link))
}

fn activations() -> io::Result<Vec<IMFActivate>> {
    startup()?;
    let attributes = capture_attributes(None)?;
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: both out pointers point at valid locals.
    unsafe { MFEnumDeviceSources(&attributes, &mut list, &mut count) }.map_err(error)?;
    if list.is_null() {
        return Ok(Vec::new());
    }
    // SAFETY: on success `list` is a CoTaskMemAlloc'd array of `count`
    // activation objects. Each is moved out, so it is released exactly once
    // when dropped, before the array itself is freed.
    let found = unsafe {
        let slice = std::slice::from_raw_parts_mut(list, count as usize);
        let found = slice.iter_mut().filter_map(Option::take).collect();
        CoTaskMemFree(Some(list.cast_const().cast()));
        found
    };
    Ok(found)
}

/// Attributes selecting video capture devices, and with `link`, one device.
fn capture_attributes(link: Option<&str>) -> io::Result<IMFAttributes> {
    let mut attributes = None;
    // SAFETY: the out pointer points at a valid local.
    unsafe { MFCreateAttributes(&mut attributes, 2) }.map_err(error)?;
    let attributes = attributes.ok_or_else(|| io::Error::other("no attribute store"))?;
    // SAFETY: both GUIDs are valid for the duration of the call.
    unsafe {
        attributes.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )
    }
    .map_err(error)?;
    if let Some(link) = link {
        let link = HSTRING::from(link);
        // SAFETY: `link` is a NUL terminated wide string that outlives the
        // call, which copies it.
        unsafe {
            attributes.SetString(
                &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
                PCWSTR(link.as_ptr()),
            )
        }
        .map_err(error)?;
    }
    Ok(attributes)
}

fn string(attributes: &IMFAttributes, key: &GUID) -> Option<String> {
    let mut value = PWSTR::null();
    let mut length = 0;
    // SAFETY: both out pointers point at valid locals.
    unsafe { attributes.GetAllocatedString(key, &mut value, &mut length) }.ok()?;
    // SAFETY: on success `value` is a NUL terminated string allocated with
    // CoTaskMemAlloc. It is copied, then freed once.
    unsafe {
        let text = value.to_string().ok();
        CoTaskMemFree(Some(value.0.cast_const().cast()));
        text
    }
}

/// One video frame, 8 bit RGBA.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A webcam setting offered through DirectShow's camera control and video
/// processing amplifier interfaces, which Media Foundation webcams provide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// Exposure time as a power of two in seconds: -6 is 1/64 s.
    Exposure,
    Focus,
    Gain,
    /// White balance in kelvin.
    WhiteBalance,
    Zoom,
    Brightness,
    Contrast,
    Saturation,
    Sharpness,
    BacklightCompensation,
}

/// The values a control accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub minimum: i32,
    pub maximum: i32,
    pub step: i32,
    /// The value the device starts with.
    pub default: i32,
    /// Whether the device can set the control itself.
    pub automatic: bool,
    /// Whether the control can be set by hand.
    pub manual: bool,
}

/// A picture format the device offers.
struct Format {
    width: u32,
    height: u32,
    frame_rate: f64,
    media_type: IMFMediaType,
}

/// Where the pixels of a frame are in the buffers the reader returns.
#[derive(Clone, Copy)]
struct Layout {
    width: u32,
    height: u32,
    /// Bytes from one row to the next, negative when the picture is stored
    /// bottom up.
    stride: i32,
}

/// Lets a COM object cross to another thread.
struct Mta<T>(T);

// SAFETY: every thread in this crate joins the multithreaded apartment
// before using an object (`startup`), and objects created in that apartment
// may be used from any thread in it.
unsafe impl<T> Send for Mta<T> {}

/// The thread reading frames while the device runs.
struct Stream {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

/// An open video capture device.
pub struct Device {
    link: String,
    source: IMFMediaSource,
    handler: IMFMediaTypeHandler,
    camera: Option<IAMCameraControl>,
    amplifier: Option<IAMVideoProcAmp>,
    /// Largest first, then fastest.
    formats: Vec<Format>,
    /// The format in use, an index into `formats`.
    format: usize,
    stream: Option<Stream>,
    frames: Arc<Frames>,
}

// SAFETY: see `Mta`. `Device` is not `Sync`, so it is only ever used from one
// thread at a time.
unsafe impl Send for Device {}

impl Device {
    /// Opens the device with the symbolic `link` from [`devices`].
    pub fn open(link: &str) -> io::Result<Device> {
        startup()?;
        if !is_connected(link) {
            return Err(disconnected());
        }
        let attributes = capture_attributes(Some(link))?;
        // SAFETY: the attributes name a video capture device.
        let source = unsafe { MFCreateDeviceSource(&attributes) }.map_err(error)?;
        // SAFETY: plain calls on the valid source and the objects it returns;
        // the out pointers point at valid locals.
        let handler = unsafe {
            let descriptor = source.CreatePresentationDescriptor().map_err(error)?;
            let mut selected = BOOL::default();
            let mut stream = None;
            descriptor
                .GetStreamDescriptorByIndex(0, &mut selected, &mut stream)
                .map_err(error)?;
            stream
                .ok_or_else(|| io::Error::other("the camera has no video stream"))?
                .GetMediaTypeHandler()
                .map_err(error)?
        };
        let formats = formats(&handler)?;
        if formats.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "the camera sends no picture format Brick can read",
            ));
        }
        Ok(Device {
            link: link.to_owned(),
            camera: source.cast().ok(),
            amplifier: source.cast().ok(),
            source,
            handler,
            formats,
            format: 0,
            stream: None,
            frames: Arc::new(Frames::default()),
        })
    }

    /// The frame sizes the device offers, largest first.
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        let mut sizes: Vec<(u32, u32)> = self.formats.iter().map(|f| (f.width, f.height)).collect();
        sizes.dedup();
        sizes
    }

    /// The size of the frames the device sends.
    pub fn size(&self) -> (u32, u32) {
        let format = &self.formats[self.format];
        (format.width, format.height)
    }

    /// Changes the frame size. Of the device's formats with that size, the
    /// one with the highest frame rate is used, so live view stays smooth.
    pub fn set_size(&mut self, width: u32, height: u32) -> io::Result<()> {
        let index = self
            .formats
            .iter()
            .position(|f| (f.width, f.height) == (width, height))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::Unsupported, "the size is not supported")
            })?;
        let was_running = self.is_running();
        if was_running {
            self.stop();
        }
        let previous = std::mem::replace(&mut self.format, index);
        if was_running && let Err(e) = self.start() {
            self.format = previous;
            let _ = self.start();
            return Err(e);
        }
        Ok(())
    }

    /// Starts or stops sending frames. Stopping turns off the camera's
    /// light.
    pub fn set_running(&mut self, on: bool) -> io::Result<()> {
        match (on, self.is_running()) {
            (true, false) => self.start(),
            (false, true) => {
                self.stop();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    pub fn is_running(&self) -> bool {
        self.stream.is_some()
    }

    fn start(&mut self) -> io::Result<()> {
        startup()?;
        let format = &self.formats[self.format];
        // SAFETY: the media type is one the handler listed itself.
        unsafe { self.handler.SetCurrentMediaType(&format.media_type) }.map_err(error)?;

        let mut attributes = None;
        // SAFETY: the out pointer points at a valid local.
        unsafe { MFCreateAttributes(&mut attributes, 2) }.map_err(error)?;
        let attributes = attributes.ok_or_else(|| io::Error::other("no attribute store"))?;
        // SAFETY: setting documented source reader attributes. Advanced video
        // processing converts the camera's format to RGB; keeping the source
        // alive when the reader is released lets it be read again later.
        unsafe {
            attributes
                .SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)
                .map_err(error)?;
            attributes
                .SetUINT32(&MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN, 1)
                .map_err(error)?;
        }
        // SAFETY: the source and attributes are valid.
        let reader = unsafe { MFCreateSourceReaderFromMediaSource(&self.source, &attributes) }
            .map_err(error)?;
        // SAFETY: a video media type with RGB32 at the camera's own frame size
        // is an output type the reader's video processor supports.
        let layout = unsafe {
            let output = MFCreateMediaType().map_err(error)?;
            output
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(error)?;
            output
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(error)?;
            output
                .SetUINT64(
                    &MF_MT_FRAME_SIZE,
                    (u64::from(format.width) << 32) | u64::from(format.height),
                )
                .map_err(error)?;
            reader
                .SetCurrentMediaType(STREAM, None, &output)
                .map_err(error)?;
            read_layout(&reader)?
        };

        self.frames.reset();
        let stop = Arc::new(AtomicBool::new(false));
        let reader = Mta(reader);
        let frames = Arc::clone(&self.frames);
        let thread_stop = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("brick-webcam-frames".into())
            .spawn(move || read_frames(reader, layout, &frames, &thread_stop))?;
        self.stream = Some(Stream { stop, thread });
        Ok(())
    }

    fn stop(&mut self) {
        let Some(stream) = self.stream.take() else {
            return;
        };
        // The thread notices between frames, which webcams send many times
        // a second, and releases the reader as it ends.
        stream.stop.store(true, Ordering::Release);
        let _ = stream.thread.join();
        // SAFETY: the source is valid; the reader that started it is gone,
        // and the source stays usable for a new reader after stopping.
        let _ = unsafe { self.source.Stop() };
    }

    /// Waits for the newest frame that has not been returned yet. Frames
    /// that arrived in the meantime are skipped, so live view never lags.
    pub fn latest_frame(&mut self, timeout: Duration) -> io::Result<Image> {
        let after = self.frames.taken();
        self.wait(after, timeout)
    }

    /// Waits for a frame the device sends after this call. Frames that were
    /// already waiting are skipped.
    pub fn next_frame(&mut self, timeout: Duration) -> io::Result<Image> {
        let after = self.frames.newest();
        self.wait(after, timeout)
    }

    fn wait(&mut self, after: u64, timeout: Duration) -> io::Result<Image> {
        if !self.is_running() {
            return Err(io::Error::other("the camera is not running"));
        }
        match self.frames.wait(after, timeout) {
            Ok(frame) => Ok(frame),
            Err(_) if !is_connected(&self.link) => Err(disconnected()),
            Err(Some(failure)) => Err(failure),
            Err(None) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the camera sent no frame",
            )),
        }
    }

    /// The values `control` accepts.
    pub fn range(&self, control: Control) -> io::Result<Range> {
        let (mut minimum, mut maximum, mut step, mut default, mut flags) = (0, 0, 0, 0, 0);
        let (auto, manual) = self.flags(control);
        // SAFETY: every out pointer points at a valid local.
        unsafe {
            match self.property(control)? {
                Property::Camera(camera, id) => camera.GetRange(
                    id,
                    &mut minimum,
                    &mut maximum,
                    &mut step,
                    &mut default,
                    &mut flags,
                ),
                Property::Amplifier(amplifier, id) => amplifier.GetRange(
                    id,
                    &mut minimum,
                    &mut maximum,
                    &mut step,
                    &mut default,
                    &mut flags,
                ),
            }
        }
        .map_err(error)?;
        Ok(Range {
            minimum,
            maximum,
            step,
            default,
            automatic: flags & auto != 0,
            manual: flags & manual != 0,
        })
    }

    /// The control's current value.
    pub fn get(&self, control: Control) -> io::Result<i32> {
        let (mut value, mut flags) = (0, 0);
        // SAFETY: both out pointers point at valid locals.
        unsafe {
            match self.property(control)? {
                Property::Camera(camera, id) => camera.Get(id, &mut value, &mut flags),
                Property::Amplifier(amplifier, id) => amplifier.Get(id, &mut value, &mut flags),
            }
        }
        .map_err(error)?;
        Ok(value)
    }

    /// Sets the control by hand, turning off the device's automatic setting.
    pub fn set(&self, control: Control, value: i32) -> io::Result<()> {
        let (_, manual) = self.flags(control);
        self.put(control, value, manual)
    }

    /// Fixes the control at its current value, turning off the device's
    /// automatic setting (C8).
    pub fn fix(&self, control: Control) -> io::Result<()> {
        self.set(control, self.get(control)?)
    }

    /// Lets the device set the control itself.
    pub fn set_automatic(&self, control: Control) -> io::Result<()> {
        let (auto, _) = self.flags(control);
        self.put(control, self.get(control)?, auto)
    }

    fn put(&self, control: Control, value: i32, flags: i32) -> io::Result<()> {
        // SAFETY: plain calls on a valid interface.
        unsafe {
            match self.property(control)? {
                Property::Camera(camera, id) => camera.Set(id, value, flags),
                Property::Amplifier(amplifier, id) => amplifier.Set(id, value, flags),
            }
        }
        .map_err(error)
    }

    /// The automatic and manual flags of a control's interface.
    fn flags(&self, control: Control) -> (i32, i32) {
        match control {
            Control::Exposure | Control::Focus | Control::Zoom => {
                (CameraControl_Flags_Auto.0, CameraControl_Flags_Manual.0)
            }
            Control::Gain
            | Control::WhiteBalance
            | Control::Brightness
            | Control::Contrast
            | Control::Saturation
            | Control::Sharpness
            | Control::BacklightCompensation => {
                (VideoProcAmp_Flags_Auto.0, VideoProcAmp_Flags_Manual.0)
            }
        }
    }

    fn property(&self, control: Control) -> io::Result<Property<'_>> {
        let unsupported =
            || io::Error::new(io::ErrorKind::Unsupported, "the camera has no such control");
        let camera = |id: i32| {
            self.camera
                .as_ref()
                .map(|c| Property::Camera(c, id))
                .ok_or_else(unsupported)
        };
        let amplifier = |id: i32| {
            self.amplifier
                .as_ref()
                .map(|a| Property::Amplifier(a, id))
                .ok_or_else(unsupported)
        };
        match control {
            Control::Exposure => camera(CameraControl_Exposure.0),
            Control::Focus => camera(CameraControl_Focus.0),
            Control::Gain => amplifier(VideoProcAmp_Gain.0),
            Control::WhiteBalance => amplifier(VideoProcAmp_WhiteBalance.0),
            Control::Zoom => camera(CameraControl_Zoom.0),
            Control::Brightness => amplifier(VideoProcAmp_Brightness.0),
            Control::Contrast => amplifier(VideoProcAmp_Contrast.0),
            Control::Saturation => amplifier(VideoProcAmp_Saturation.0),
            Control::Sharpness => amplifier(VideoProcAmp_Sharpness.0),
            Control::BacklightCompensation => amplifier(VideoProcAmp_BacklightCompensation.0),
        }
    }

    /// The USB video driver's filter-level power-line property. IAMVideoProcAmp
    /// does not include this control in its standard set of properties.
    pub fn power_line_frequency(&self, value: Option<i32>) -> io::Result<i32> {
        use windows::Win32::Media::KernelStreaming::{
            KSPROPERTY_VIDEOPROCAMP_FLAGS_MANUAL, KSPROPERTY_VIDEOPROCAMP_POWERLINE_FREQUENCY,
            KSPROPERTY_VIDEOPROCAMP_S, PROPSETID_VIDCAP_VIDEOPROCAMP,
        };
        let control: IKsControl = self.source.cast().map_err(error)?;
        let mut request = KSPROPERTY_VIDEOPROCAMP_S::default();
        request.Property.Anonymous.Anonymous.Set = PROPSETID_VIDCAP_VIDEOPROCAMP;
        request.Property.Anonymous.Anonymous.Id =
            KSPROPERTY_VIDEOPROCAMP_POWERLINE_FREQUENCY.0 as u32;
        request.Property.Anonymous.Anonymous.Flags = if value.is_some() {
            KSPROPERTY_TYPE_SET
        } else {
            KSPROPERTY_TYPE_GET
        };
        request.Value = value.unwrap_or_default();
        request.Flags = KSPROPERTY_VIDEOPROCAMP_FLAGS_MANUAL as u32;
        let mut data = request;
        let mut returned = 0;
        let size = size_of::<KSPROPERTY_VIDEOPROCAMP_S>() as u32;
        // SAFETY: Both structures are live for the call. The request starts
        // with KSIDENTIFIER, and each buffer has the supplied byte count.
        unsafe {
            control.KsProperty(
                &raw const request.Property,
                size,
                (&raw mut data).cast(),
                size,
                &mut returned,
            )
        }
        .map_err(error)?;
        if value.is_none() && returned < size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "short power-line property",
            ));
        }
        Ok(data.Value)
    }

    /// The webcam's USB Video Class extension unit whose GUID is `unit`, if
    /// it has one, found among the device specific nodes of its topology
    /// as the one that knows the length of any of the controls `probe`. Windows' USB
    /// Video Class driver offers each such unit as a node, its controls as
    /// properties of a set named by the unit's GUID.
    pub fn extension_unit(&self, unit: u128, probe: &[u8]) -> Option<ExtensionUnit> {
        APARTMENT.with(|_| ());
        let unit = GUID::from_u128(unit);
        let topology: IKsTopologyInfo = self.source.cast().ok()?;
        // SAFETY: plain call on a valid interface.
        let nodes = unsafe { topology.NumNodes() }.ok()?;
        (0..nodes).find_map(|node| {
            // SAFETY: the node is one of those the topology counted.
            let kind = unsafe { topology.get_NodeType(node) }.ok()?;
            if kind != KSNODETYPE_DEV_SPECIFIC {
                return None;
            }
            let mut instance: *mut std::ffi::c_void = std::ptr::null_mut();
            // SAFETY: the node is one the topology counted, the IID is that
            // of `IKsControl`, and the out pointer points at a valid local.
            unsafe { topology.CreateNodeInstance(node, &IKsControl::IID, &mut instance) }.ok()?;
            if instance.is_null() {
                return None;
            }
            // SAFETY: on success `instance` holds an `IKsControl` the call
            // added a reference to, which is taken over here and released
            // once, when it is dropped.
            let control = unsafe { IKsControl::from_raw(instance) };
            let found = ExtensionUnit {
                control,
                node,
                unit,
            };
            probe
                .iter()
                .any(|selector| found.length(*selector).is_ok())
                .then_some(found)
        })
    }
}

/// A USB Video Class extension unit of a webcam, through the kernel
/// streaming properties Windows' USB Video Class driver offers for it.
pub struct ExtensionUnit {
    control: IKsControl,
    node: u32,
    unit: GUID,
}

// SAFETY: see `Mta`. `ExtensionUnit` is not `Sync`, so it is only ever used
// from one thread at a time, and every request and its drop join the
// multithreaded apartment first, on whichever thread they run.
unsafe impl Send for ExtensionUnit {}

impl Drop for ExtensionUnit {
    fn drop(&mut self) {
        // The interface is released after this, on this thread.
        APARTMENT.with(|_| ());
    }
}

/// The minimum, maximum, and step of an extension unit control, each as
/// many bytes as its value, as the webcam sent them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionRange {
    pub minimum: Vec<u8>,
    pub maximum: Vec<u8>,
    pub step: Vec<u8>,
}

impl ExtensionUnit {
    /// How many bytes the value of control `selector` takes, as the USB
    /// Video Class's `GET_LEN` request tells: Windows answers a request
    /// for the value with no room for it with the room it needs.
    pub fn length(&self, selector: u8) -> io::Result<u16> {
        let mut returned = 0u32;
        let result = self.request(selector, KSPROPERTY_TYPE_GET, &mut [], &mut returned);
        match result {
            Err(e)
                if (e.code() == ERROR_MORE_DATA.to_hresult()
                    || e.code() == ERROR_INSUFFICIENT_BUFFER.to_hresult())
                    && returned > 0 =>
            {
                u16::try_from(returned).map_err(|_| io::Error::other("the value is too long"))
            }
            Err(e) => Err(error(e)),
            Ok(()) => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the camera gave no length for the control",
            )),
        }
    }

    /// The value of control `selector`, `length` bytes.
    pub fn get(&self, selector: u8, length: u16) -> io::Result<Vec<u8>> {
        let mut data = vec![0u8; usize::from(length)];
        let mut returned = 0u32;
        self.request(selector, KSPROPERTY_TYPE_GET, &mut data, &mut returned)
            .map_err(error)?;
        data.truncate(returned as usize);
        Ok(data)
    }

    /// Sets control `selector` to `value`, as many bytes as its value takes.
    pub fn set(&self, selector: u8, value: &[u8]) -> io::Result<()> {
        let mut data = value.to_vec();
        let mut returned = 0u32;
        self.request(selector, KSPROPERTY_TYPE_SET, &mut data, &mut returned)
            .map_err(error)
    }

    /// The values control `selector` takes, whose value is `length` bytes.
    pub fn range(&self, selector: u8, length: u16) -> io::Result<ExtensionRange> {
        let description = self.description(selector, KSPROPERTY_TYPE_BASICSUPPORT)?;
        let [step, minimum, maximum] =
            members(&description, usize::from(length), Members::Ranges).ok_or_else(unreadable)?;
        Ok(ExtensionRange {
            minimum,
            maximum,
            step,
        })
    }

    /// The value control `selector` starts with, `length` bytes.
    pub fn default(&self, selector: u8, length: u16) -> io::Result<Vec<u8>> {
        let description = self.description(selector, KSPROPERTY_TYPE_DEFAULTVALUES)?;
        let [value] =
            members(&description, usize::from(length), Members::Default).ok_or_else(unreadable)?;
        Ok(value)
    }

    /// The property description a `kind` request for control `selector`
    /// answers with: its size is asked for first, then the whole of it.
    fn description(&self, selector: u8, kind: u32) -> io::Result<Vec<u8>> {
        let mut head = vec![0u8; size_of::<KSPROPERTY_DESCRIPTION>()];
        let mut returned = 0u32;
        self.request(selector, kind, &mut head, &mut returned)
            .map_err(error)?;
        let size = description_size(&head).ok_or_else(unreadable)?;
        let mut whole = vec![0u8; size];
        self.request(selector, kind, &mut whole, &mut returned)
            .map_err(error)?;
        whole.truncate(returned as usize);
        Ok(whole)
    }

    /// Sends a property request of `kind` for control `selector`, with
    /// `data` for the value to set or the room for the answer.
    fn request(
        &self,
        selector: u8,
        kind: u32,
        data: &mut [u8],
        returned: &mut u32,
    ) -> windows::core::Result<()> {
        APARTMENT.with(|_| ());
        let mut property = KSP_NODE {
            Property: KSIDENTIFIER::default(),
            NodeId: self.node,
            Reserved: 0,
        };
        property.Property.Anonymous.Anonymous.Set = self.unit;
        property.Property.Anonymous.Anonymous.Id = u32::from(selector);
        property.Property.Anonymous.Anonymous.Flags = kind | KSPROPERTY_TYPE_TOPOLOGY;
        let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
        let pointer = if data.is_empty() {
            std::ptr::null_mut()
        } else {
            data.as_mut_ptr().cast()
        };
        // SAFETY: `property` is a valid `KSP_NODE`, which starts with the
        // `KSIDENTIFIER` the call takes, and its length is passed with it.
        // `pointer` is null with a length of 0, or points at `data`, whose
        // length is passed with it. `returned` points at a valid local.
        unsafe {
            self.control.KsProperty(
                (&raw const property).cast(),
                size_of::<KSP_NODE>() as u32,
                pointer,
                length,
                returned,
            )
        }
    }
}

/// Which members a property description holds.
#[derive(Clone, Copy)]
enum Members {
    /// The step, minimum, and maximum, of a basic support request.
    Ranges,
    /// The default, of a default values request.
    Default,
}

/// The size of the whole property description whose start is `head`.
fn description_size(head: &[u8]) -> Option<usize> {
    let size = u32::from_le_bytes(head.get(4..8)?.try_into().ok()?) as usize;
    (size >= size_of::<KSPROPERTY_DESCRIPTION>()).then_some(size)
}

/// The `N` values of `length` bytes after the first members header of a
/// property description, as Windows' USB Video Class driver answers for an
/// extension unit control: the step, minimum, and maximum for a basic
/// support request, and the default for a default values request. `None`
/// if the description holds something else, or is cut short.
fn members<const N: usize>(
    description: &[u8],
    length: usize,
    kind: Members,
) -> Option<[Vec<u8>; N]> {
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            description.get(at..at + 4)?.try_into().ok()?,
        ))
    };
    let header = size_of::<KSPROPERTY_DESCRIPTION>();
    let lists = u32_at(header - 8)?;
    let (flags, count, header_flags) = (u32_at(header)?, u32_at(header + 8)?, u32_at(header + 12)?);
    let expected = match kind {
        Members::Ranges => {
            flags == KSPROPERTY_MEMBER_RANGES || flags == KSPROPERTY_MEMBER_STEPPEDRANGES
        }
        Members::Default => {
            flags == KSPROPERTY_MEMBER_VALUES && header_flags & KSPROPERTY_MEMBER_FLAG_DEFAULT != 0
        }
    };
    if lists < 1 || count < 1 || !expected || length == 0 {
        return None;
    }
    let start = header + size_of::<KSPROPERTY_MEMBERSHEADER>();
    let values = description.get(start..start + N * length)?;
    let mut chunks = values.chunks_exact(length).map(<[u8]>::to_vec);
    Some(std::array::from_fn(|_| chunks.next().unwrap_or_default()))
}

fn unreadable() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "the camera described the control in a way Brick cannot read",
    )
}

impl Drop for Device {
    fn drop(&mut self) {
        APARTMENT.with(|_| ());
        self.stop();
        // SAFETY: nothing uses the source after this; shutting it down
        // releases the camera for other programs.
        let _ = unsafe { self.source.Shutdown() };
    }
}

enum Property<'a> {
    Camera(&'a IAMCameraControl, i32),
    Amplifier(&'a IAMVideoProcAmp, i32),
}

/// The formats the handler offers that Brick can read, largest first, and
/// of those the fastest first.
fn formats(handler: &IMFMediaTypeHandler) -> io::Result<Vec<Format>> {
    // SAFETY: plain call on a valid handler.
    let count = unsafe { handler.GetMediaTypeCount() }.map_err(error)?;
    let mut formats: Vec<Format> = (0..count)
        // SAFETY: the index is within the count the handler reported.
        .filter_map(|i| unsafe { handler.GetMediaTypeByIndex(i) }.ok())
        .filter_map(|media_type| {
            // SAFETY: plain attribute reads on a valid media type.
            let (major, subtype, size, rate) = unsafe {
                (
                    media_type.GetGUID(&MF_MT_MAJOR_TYPE).ok()?,
                    media_type.GetGUID(&MF_MT_SUBTYPE).ok()?,
                    media_type.GetUINT64(&MF_MT_FRAME_SIZE).ok()?,
                    media_type.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0),
                )
            };
            if major != MFMediaType_Video || !READABLE.contains(&subtype) {
                return None;
            }
            let (width, height) = unpack(size);
            let (numerator, denominator) = unpack(rate);
            Some(Format {
                width,
                height,
                frame_rate: f64::from(numerator) / f64::from(denominator.max(1)),
                media_type,
            })
        })
        .filter(|f| f.width > 0 && f.height > 0)
        .collect();
    formats.sort_by(|a, b| {
        let area = |f: &Format| u64::from(f.width) * u64::from(f.height);
        area(b)
            .cmp(&area(a))
            .then(b.width.cmp(&a.width))
            .then(b.frame_rate.total_cmp(&a.frame_rate))
    });
    Ok(formats)
}

/// Splits a Media Foundation attribute that packs two numbers in one.
fn unpack(value: u64) -> (u32, u32) {
    ((value >> 32) as u32, value as u32)
}

/// The size and row stride of the frames the reader sends.
fn read_layout(reader: &IMFSourceReader) -> io::Result<Layout> {
    // SAFETY: plain calls on a valid reader and media type.
    unsafe {
        let media_type = reader.GetCurrentMediaType(STREAM).map_err(error)?;
        let (width, height) = unpack(media_type.GetUINT64(&MF_MT_FRAME_SIZE).map_err(error)?);
        let stride = media_type
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .map(|s| s as i32)
            .unwrap_or_else(|_| width.saturating_mul(4) as i32);
        Ok(Layout {
            width,
            height,
            stride,
        })
    }
}

/// Reads frames until asked to stop or the camera fails, keeping the newest.
fn read_frames(
    reader: Mta<IMFSourceReader>,
    mut layout: Layout,
    frames: &Frames,
    stop: &AtomicBool,
) {
    APARTMENT.with(|_| ());
    let reader = reader.0;
    while !stop.load(Ordering::Acquire) {
        let mut flags = 0u32;
        let mut sample = None;
        // SAFETY: the reader is in synchronous mode, as no callback was
        // given, and only this thread reads from it. The out pointers point
        // at valid locals.
        let result = unsafe {
            reader.ReadSample(STREAM, 0, None, Some(&mut flags), None, Some(&mut sample))
        };
        if let Err(e) = result {
            frames.fail(error(e));
            return;
        }
        let flagged = |flag: i32| flags & flag as u32 != 0;
        if flagged(MF_SOURCE_READERF_ERROR.0) || flagged(MF_SOURCE_READERF_ENDOFSTREAM.0) {
            frames.fail(io::Error::other("the camera stopped sending pictures"));
            return;
        }
        if flagged(MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0)
            && let Ok(changed) = read_layout(&reader)
        {
            layout = changed;
        }
        if let Some(frame) = sample.and_then(|s| copy_frame(&s, layout)) {
            frames.put(frame);
        }
    }
}

/// Copies a sample's pixels out, so Media Foundation can reuse its buffer
/// right away.
fn copy_frame(sample: &IMFSample, layout: Layout) -> Option<Bgra> {
    // SAFETY: plain call on a valid sample.
    let buffer = unsafe { sample.ConvertToContiguousBuffer() }.ok()?;
    let width = layout.width as usize;
    let height = layout.height as usize;
    let row = width.checked_mul(4)?;
    let data = match buffer.cast::<IMF2DBuffer2>() {
        Ok(buffer) => copy_2d(&buffer, row, height),
        Err(_) => copy_1d(&buffer, layout.stride, row, height),
    }?;
    Some(Bgra {
        width: layout.width,
        height: layout.height,
        data,
    })
}

/// Copies from a buffer that knows its own row pitch.
fn copy_2d(buffer: &IMF2DBuffer2, row: usize, height: usize) -> Option<Vec<u8>> {
    let mut first = std::ptr::null_mut();
    let mut pitch = 0i32;
    let mut start = std::ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: all out pointers point at valid locals. The buffer is
    // unlocked below on every path.
    unsafe {
        buffer
            .Lock2DSize(
                MF2DBuffer_LockFlags_Read,
                &mut first,
                &mut pitch,
                &mut start,
                &mut length,
            )
            .ok()?;
    }
    let rows = Rows {
        start,
        length: length as usize,
        first,
        pitch: pitch as isize,
        row,
        height,
    };
    let data = rows.copy();
    // SAFETY: the buffer was locked above.
    let _ = unsafe { buffer.Unlock2D() };
    data
}

/// Copies from a plain buffer laid out with the media type's default stride.
fn copy_1d(buffer: &IMFMediaBuffer, stride: i32, row: usize, height: usize) -> Option<Vec<u8>> {
    let mut start = std::ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: both out pointers point at valid locals. The buffer is
    // unlocked below on every path.
    unsafe { buffer.Lock(&mut start, None, Some(&mut length)) }.ok()?;
    let pitch = stride as isize;
    // A bottom up picture's first row is the last one in memory.
    let first = if pitch < 0 {
        start.wrapping_offset(-pitch * (height as isize - 1))
    } else {
        start
    };
    let rows = Rows {
        start,
        length: length as usize,
        first,
        pitch,
        row,
        height,
    };
    let data = rows.copy();
    // SAFETY: the buffer was locked above.
    let _ = unsafe { buffer.Unlock() };
    data
}

/// The rows of a picture inside a locked buffer.
struct Rows {
    /// The locked buffer, `length` bytes long.
    start: *mut u8,
    length: usize,
    /// The first (top) row, `pitch` bytes before the next one.
    first: *mut u8,
    pitch: isize,
    /// Bytes of picture in each row.
    row: usize,
    height: usize,
}

impl Rows {
    /// Copies the rows out top to bottom, or `None` if any of them would
    /// fall outside the buffer.
    fn copy(&self) -> Option<Vec<u8>> {
        if self.start.is_null() || self.height == 0 || self.pitch.unsigned_abs() < self.row {
            return None;
        }
        let base = self.start as usize;
        let end = base.checked_add(self.length)?;
        let offset =
            |y: usize| (self.first as isize).checked_add(self.pitch.checked_mul(y as isize)?);
        let fits = |y: usize| {
            offset(y).is_some_and(|at| {
                let at = at as usize;
                at >= base && at.checked_add(self.row).is_some_and(|e| e <= end)
            })
        };
        // Rows are evenly spaced, so if the first and last fit, all do.
        if !fits(0) || !fits(self.height - 1) {
            return None;
        }
        let mut data = Vec::with_capacity(self.row * self.height);
        for y in 0..self.height {
            let at = offset(y)? as usize - base;
            // SAFETY: the buffer is locked, and the check above keeps every
            // row's `row` bytes within its `length` bytes.
            let line = unsafe { std::slice::from_raw_parts(self.start.add(at), self.row) };
            data.extend_from_slice(line);
        }
        Some(data)
    }
}

/// The newest frame from the device, shared between the thread reading
/// frames and the thread asking for them.
#[derive(Default)]
struct Frames {
    state: Mutex<FrameState>,
    arrived: Condvar,
}

#[derive(Default)]
struct FrameState {
    /// Counts the frames received.
    sequence: u64,
    /// The sequence number of the last frame returned.
    taken: u64,
    newest: Option<Bgra>,
    /// Why the reading thread stopped, if it did.
    failure: Option<io::Error>,
}

/// Rows of `width * 4` bytes, without padding, blue first.
struct Bgra {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Frames {
    fn reset(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.newest = None;
            state.failure = None;
        }
    }

    fn put(&self, frame: Bgra) {
        if let Ok(mut state) = self.state.lock() {
            state.sequence += 1;
            state.newest = Some(frame);
            self.arrived.notify_all();
        }
    }

    fn fail(&self, failure: io::Error) {
        if let Ok(mut state) = self.state.lock() {
            state.failure = Some(failure);
            self.arrived.notify_all();
        }
    }

    fn newest(&self) -> u64 {
        self.state.lock().map(|s| s.sequence).unwrap_or(0)
    }

    fn taken(&self) -> u64 {
        self.state.lock().map(|s| s.taken).unwrap_or(0)
    }

    /// Waits for a frame with a sequence number above `after`. Fails with
    /// the reading thread's error if it stopped, or with nothing on timeout.
    fn wait(&self, after: u64, timeout: Duration) -> Result<Image, Option<io::Error>> {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().map_err(|_| None)?;
        while state.sequence <= after || state.newest.is_none() {
            if let Some(failure) = &state.failure {
                return Err(Some(io::Error::new(failure.kind(), failure.to_string())));
            }
            let left = deadline
                .checked_duration_since(Instant::now())
                .ok_or(None)?;
            state = self.arrived.wait_timeout(state, left).map_err(|_| None)?.0;
        }
        state.taken = state.sequence;
        let frame = state.newest.take().ok_or(None)?;
        drop(state);
        Ok(frame.into_rgba())
    }
}

impl Bgra {
    fn into_rgba(mut self) -> Image {
        for pixel in self.data.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Image {
            width: self.width,
            height: self.height,
            rgba: self.data,
        }
    }
}

fn disconnected() -> io::Error {
    io::Error::new(io::ErrorKind::NotConnected, "the camera was disconnected")
}

fn error(e: windows::core::Error) -> io::Error {
    let code = e.code();
    if code == MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED
        || code == ERROR_DEVICE_NOT_CONNECTED.to_hresult()
    {
        disconnected()
    } else if code == E_ACCESSDENIED {
        io::Error::new(io::ErrorKind::PermissionDenied, e.message())
    } else if code == MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED {
        io::Error::new(io::ErrorKind::ResourceBusy, e.message())
    } else {
        io::Error::other(e.message())
    }
}

/// Whether an error means the device is gone.
pub fn is_disconnected(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotConnected
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A property description as Windows' USB Video Class driver answers
    /// for an extension unit control: the description, one members header,
    /// and the values.
    fn description(flags: u32, header_flags: u32, values: &[u8]) -> Vec<u8> {
        let size = size_of::<KSPROPERTY_DESCRIPTION>()
            + size_of::<KSPROPERTY_MEMBERSHEADER>()
            + values.len();
        let mut data = Vec::new();
        data.extend_from_slice(&3u32.to_le_bytes());
        data.extend_from_slice(&(size as u32).to_le_bytes());
        data.extend_from_slice(&[0; 24]);
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&flags.to_le_bytes());
        data.extend_from_slice(&(values.len() as u32).to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&header_flags.to_le_bytes());
        data.extend_from_slice(values);
        assert_eq!(data.len(), size);
        data
    }

    #[test]
    fn extension_unit_ranges_are_step_minimum_and_maximum() {
        // An MX Brio's tint: one byte, 0 to 100 in steps of 1.
        let tint = description(KSPROPERTY_MEMBER_RANGES, 0, &[1, 0, 100]);
        assert_eq!(description_size(&tint), Some(tint.len()));
        assert_eq!(
            members(&tint, 1, Members::Ranges),
            Some([vec![1], vec![0], vec![100]])
        );
        // Two byte values.
        let wide = description(KSPROPERTY_MEMBER_RANGES, 0, &[1, 0, 0, 0, 0x2c, 0x01]);
        assert_eq!(
            members(&wide, 2, Members::Ranges),
            Some([vec![1, 0], vec![0, 0], vec![0x2c, 0x01]])
        );
        // Cut short, or of another kind, it is not read.
        assert_eq!(
            members::<3>(&tint[..tint.len() - 1], 1, Members::Ranges),
            None
        );
        assert_eq!(members::<3>(&tint, 1, Members::Default), None);
        assert_eq!(members::<3>(&tint, 0, Members::Ranges), None);
        assert_eq!(description_size(&[0; 4]), None);
    }

    #[test]
    fn extension_unit_defaults_are_the_default_value() {
        let vibrance = description(
            KSPROPERTY_MEMBER_VALUES,
            KSPROPERTY_MEMBER_FLAG_DEFAULT,
            &[128],
        );
        assert_eq!(members(&vibrance, 1, Members::Default), Some([vec![128]]));
        let not_default = description(KSPROPERTY_MEMBER_VALUES, 0, &[128]);
        assert_eq!(members::<1>(&not_default, 1, Members::Default), None);
    }

    #[test]
    fn packed_attributes_split_high_then_low() {
        assert_eq!(unpack((1920u64 << 32) | 1080), (1920, 1080));
        assert_eq!(unpack((30u64 << 32) | 1), (30, 1));
    }

    fn rows(buffer: &mut [u8], first: usize, pitch: isize, row: usize, height: usize) -> Rows {
        Rows {
            start: buffer.as_mut_ptr(),
            length: buffer.len(),
            first: buffer.as_mut_ptr().wrapping_add(first),
            pitch,
            row,
            height,
        }
    }

    #[test]
    fn rows_drop_padding() {
        // Two rows of one pixel, padded to 8 bytes.
        let mut buffer = [1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0];
        let copied = rows(&mut buffer, 0, 8, 4, 2).copy();
        assert_eq!(copied, Some(vec![1, 2, 3, 4, 5, 6, 7, 8]));
    }

    #[test]
    fn bottom_up_rows_come_out_top_first() {
        let mut buffer = [5, 6, 7, 8, 1, 2, 3, 4];
        let copied = rows(&mut buffer, 4, -4, 4, 2).copy();
        assert_eq!(copied, Some(vec![1, 2, 3, 4, 5, 6, 7, 8]));
    }

    #[test]
    fn rows_outside_the_buffer_are_refused() {
        let mut buffer = [0u8; 12];
        assert!(rows(&mut buffer, 0, 8, 4, 2).copy().is_some());
        assert!(rows(&mut buffer, 0, 8, 4, 3).copy().is_none());
        assert!(rows(&mut buffer, 4, -4, 4, 3).copy().is_none());
        assert!(rows(&mut buffer, 0, 2, 4, 2).copy().is_none());
    }

    #[test]
    fn frames_report_why_reading_stopped() {
        let frames = Frames::default();
        frames.fail(io::Error::new(io::ErrorKind::NotConnected, "gone"));
        let failure = frames.wait(0, Duration::from_millis(10)).err().flatten();
        assert_eq!(failure.map(|e| e.kind()), Some(io::ErrorKind::NotConnected));
    }

    #[test]
    fn frames_convert_to_rgba() {
        let frames = Frames::default();
        frames.put(Bgra {
            width: 1,
            height: 1,
            data: vec![1, 2, 3, 0],
        });
        let image = frames
            .wait(0, Duration::from_millis(10))
            .ok()
            .map(|i| i.rgba);
        assert_eq!(image, Some(vec![3, 2, 1, 255]));
    }
}

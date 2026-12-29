//! Raw finger positions from a Windows Precision Touchpad, wherever the user is.
//! The touchpad describes its own reports, so nothing here depends on the maker.
use crate::core::{Point, Touch, p};
use std::collections::HashMap;
use std::ffi::c_void;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::UI::Input::*;

const DIGITIZER: u16 = 0x0D;
const TOUCHPAD: u16 = 0x05;
const TIP: u16 = 0x42;
const CONFIDENCE: u16 = 0x47;
const CONTACT_ID: u16 = 0x51;
const CONTACT_COUNT: u16 = 0x54;
const DESKTOP: u16 = 0x01;
const X: u16 = 0x30;
const Y: u16 = 0x31;

struct Axis {
    min: f64,
    max: f64,
    /// Length in millimetres.
    length: f64,
}

impl Axis {
    fn new(caps: &HIDP_VALUE_CAPS) -> Axis {
        // Units are 0x11 for centimetres and 0x13 for inches, times a power of ten in four signed bits.
        let unit = match caps.Units & 0xFF {
            0x11 => 10.0,
            0x13 => 25.4,
            _ => 0.0,
        };
        let exponent = ((caps.UnitsExp & 0xF) as i32 + 8) % 16 - 8;
        let physical = (caps.PhysicalMax - caps.PhysicalMin) as f64 * 10f64.powi(exponent) * unit;
        let (min, max) = (caps.LogicalMin as f64, caps.LogicalMax as f64);
        // Without a usable size, 20 steps to the millimetre is about right for most touchpads.
        let length = if (20.0..400.0).contains(&physical) { physical } else { (max - min) / 20.0 };
        Axis { min, max, length }
    }

    fn millimetres(&self, value: u32) -> f64 {
        (value as f64 - self.min) / (self.max - self.min) * self.length
    }
}

struct Pad {
    preparsed: Vec<u64>,
    x: Axis,
    y: Axis,
    /// One link collection for each finger a report can hold.
    fingers: Vec<u16>,
    /// A frame with many fingers can take several reports. These are the ones still to come.
    expected: usize,
    contacts: Vec<(Touch, bool)>,
}

impl Pad {
    fn data(&self) -> PHIDP_PREPARSED_DATA {
        PHIDP_PREPARSED_DATA(self.preparsed.as_ptr() as _)
    }

    fn open(device: HANDLE) -> Option<Pad> {
        unsafe {
            let mut size = 0;
            GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, None, &mut size);
            let mut preparsed = vec![0u64; (size as usize).div_ceil(8).max(1)];
            if size == 0 || GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, Some(preparsed.as_mut_ptr().cast()), &mut size) as i32 <= 0 {
                return None;
            }
            let data = PHIDP_PREPARSED_DATA(preparsed.as_ptr() as _);
            let mut caps = HIDP_CAPS::default();
            if HidP_GetCaps(data, &mut caps).is_err() || (caps.UsagePage, caps.Usage) != (DIGITIZER, TOUCHPAD) {
                return None;
            }
            let mut count = caps.NumberInputValueCaps;
            let mut values = vec![HIDP_VALUE_CAPS::default(); count as usize];
            HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut count, data).ok().ok()?;
            values.truncate(count as usize);
            let usage = |v: &HIDP_VALUE_CAPS| if v.IsRange != 0 { v.Anonymous.Range.UsageMin } else { v.Anonymous.NotRange.Usage };
            let axis = |wanted| values.iter().find(|v| v.UsagePage == DESKTOP && usage(v) == wanted && v.LinkCollection != 0).map(Axis::new);
            let mut fingers: Vec<u16> = values.iter().filter(|v| v.UsagePage == DIGITIZER && usage(v) == CONTACT_ID).map(|v| v.LinkCollection).collect();
            fingers.sort();
            fingers.dedup();
            let (x, y) = (axis(X)?, axis(Y)?);
            if fingers.is_empty() {
                return None;
            }
            Some(Pad { preparsed, x, y, fingers, expected: 0, contacts: vec![] })
        }
    }

    fn value(&self, page: u16, link: u16, usage: u16, report: &[u8]) -> Option<u32> {
        let mut value = 0;
        unsafe { HidP_GetUsageValue(HidP_Input, page, Some(link), usage, &mut value, self.data(), report) }.is_ok().then_some(value)
    }

    /// Takes one report. Returns the fingers in contact once a frame is complete.
    fn read(&mut self, report: &mut [u8]) -> Option<Vec<Touch>> {
        // Only the first report of a frame says how many contacts the whole frame has.
        let count = self.value(DIGITIZER, 0, CONTACT_COUNT, report)? as usize;
        if count > 0 {
            self.expected = count;
            self.contacts.clear();
        }
        for i in 0..self.fingers.len() {
            if self.contacts.len() >= self.expected {
                break;
            }
            let link = self.fingers[i];
            let (Some(id), Some(x), Some(y)) =
                (self.value(DIGITIZER, link, CONTACT_ID, report), self.value(DESKTOP, link, X, report), self.value(DESKTOP, link, Y, report))
            else {
                continue;
            };
            let mut usages = [0u16; 16];
            let mut length = usages.len() as u32;
            let status = unsafe { HidP_GetUsages(HidP_Input, DIGITIZER, Some(link), usages.as_mut_ptr(), &mut length, self.data(), report) };
            let pressed = if status.is_ok() { &usages[..length as usize] } else { &[] };
            // Without confidence it's a palm.
            let touching = pressed.contains(&TIP) && pressed.contains(&CONFIDENCE);
            // Windows counts down from the top, Squiggle up from the bottom.
            let position = p(self.x.millimetres(x), self.y.length - self.y.millimetres(y));
            self.contacts.push((Touch { id, position }, touching));
        }
        if self.contacts.len() < self.expected {
            return None;
        }
        self.expected = 0;
        Some(self.contacts.drain(..).filter(|c| c.1).map(|c| c.0).collect())
    }
}

pub type DeviceId = isize;

#[derive(Default)]
pub struct Touchpads {
    pads: HashMap<DeviceId, Option<Pad>>,
}

/// One moment on one touchpad.
pub struct Frame {
    pub device: DeviceId,
    /// Width and height in millimetres.
    pub size: Point,
    pub touches: Vec<Touch>,
}

impl Touchpads {
    /// Asks Windows to send touchpad reports to this window, even while other apps are in front.
    pub fn listen(window: HWND) -> windows::core::Result<()> {
        let device = RAWINPUTDEVICE { usUsagePage: DIGITIZER, usUsage: TOUCHPAD, dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, hwndTarget: window };
        unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }
    }

    /// Sizes of the touchpads that are connected now.
    pub fn sizes() -> Vec<Point> {
        Self::connected().iter().map(|(_, pad)| p(pad.x.length, pad.y.length)).collect()
    }

    fn connected() -> Vec<(HANDLE, Pad)> {
        unsafe {
            let entry = size_of::<RAWINPUTDEVICELIST>() as u32;
            let mut count = 0;
            GetRawInputDeviceList(None, &mut count, entry);
            let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize];
            let found = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, entry);
            list.truncate(if found == u32::MAX { 0 } else { found as usize });
            list.iter().filter(|d| d.dwType == RIM_TYPEHID).filter_map(|d| Some((d.hDevice, Pad::open(d.hDevice)?))).collect()
        }
    }

    /// Forget devices, because their handles are reused after unplugging.
    pub fn reset(&mut self) {
        self.pads.clear();
    }

    /// Takes the data of a WM_INPUT message from a touchpad.
    pub fn read(&mut self, input: &mut RawInput) -> Vec<Frame> {
        let Some((device, reports, size)) = input.hid() else { return vec![] };
        let Some(pad) = self.pads.entry(device.0 as DeviceId).or_insert_with(|| Pad::open(device)) else { return vec![] };
        let pad_size = p(pad.x.length, pad.y.length);
        reports.chunks_exact_mut(size).filter_map(|report| pad.read(report)).map(|touches| Frame { device: device.0 as DeviceId, size: pad_size, touches }).collect()
    }
}

/// The data of one WM_INPUT message.
pub struct RawInput(Vec<u64>);

impl RawInput {
    pub fn read(handle: HRAWINPUT) -> Option<RawInput> {
        unsafe {
            let header = size_of::<RAWINPUTHEADER>() as u32;
            let mut size = 0;
            GetRawInputData(handle, RID_INPUT, None, &mut size, header);
            let mut data = vec![0u64; (size as usize).div_ceil(8).max(size_of::<RAWINPUT>().div_ceil(8))];
            let read = GetRawInputData(handle, RID_INPUT, Some(data.as_mut_ptr().cast::<c_void>()), &mut size, header);
            (read != u32::MAX && read > 0).then_some(RawInput(data))
        }
    }

    fn raw(&self) -> &RAWINPUT {
        unsafe { &*self.0.as_ptr().cast() }
    }

    /// Key and flags, and whether a real keyboard sent it. Keys pressed by programs come from no device.
    pub fn keyboard(&self) -> Option<(RAWKEYBOARD, bool)> {
        let raw = self.raw();
        (raw.header.dwType == RIM_TYPEKEYBOARD.0).then(|| (unsafe { raw.data.keyboard }, !raw.header.hDevice.is_invalid()))
    }

    fn hid(&mut self) -> Option<(HANDLE, &mut [u8], usize)> {
        let raw = self.raw();
        if raw.header.dwType != RIM_TYPEHID.0 {
            return None;
        }
        let (device, size, count) = unsafe { (raw.header.hDevice, raw.data.hid.dwSizeHid as usize, raw.data.hid.dwCount as usize) };
        let start = unsafe { raw.data.hid.bRawData.as_ptr() } as usize - self.0.as_ptr() as usize;
        let bytes = unsafe { std::slice::from_raw_parts_mut(self.0.as_mut_ptr().cast::<u8>(), self.0.len() * 8) };
        if size == 0 { None } else { Some((device, bytes.get_mut(start..start + size * count)?, size)) }
    }
}

/// These build reports in the connected touchpad's own format, as if fingers were on it, and read them back.
/// Without a touchpad there is nothing to check.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::*;

    /// Contact ID, millimetres from the left and from the bottom, whether it touches, and whether it's a finger rather than a palm.
    type Contact = (u32, f64, f64, bool, bool);

    fn touchpads() -> Vec<(HANDLE, Pad)> {
        let found = Touchpads::connected();
        if found.is_empty() {
            println!("skipped: no touchpad here");
        }
        found
    }

    /// One frame, spread over as many reports as this touchpad needs for it.
    fn reports(pad: &Pad, contacts: &[Contact]) -> Vec<Vec<u8>> {
        unsafe {
            let mut caps = HIDP_CAPS::default();
            HidP_GetCaps(pad.data(), &mut caps).ok().unwrap();
            let mut count = caps.NumberInputValueCaps;
            let mut values = vec![HIDP_VALUE_CAPS::default(); count as usize];
            HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut count, pad.data()).ok().unwrap();
            let id = values.iter().find(|v| v.LinkCollection == pad.fingers[0]).unwrap().ReportID;
            contacts.chunks(pad.fingers.len()).enumerate().map(|(i, part)| {
                let mut report = vec![0u8; caps.InputReportByteLength as usize];
                HidP_InitializeReportForID(HidP_Input, id, pad.data(), &mut report).ok().unwrap();
                let mut set = |page, link, usage, value| HidP_SetUsageValue(HidP_Input, page, Some(link), usage, value, pad.data(), &mut report).ok().unwrap();
                set(DIGITIZER, 0, CONTACT_COUNT, if i == 0 { contacts.len() as u32 } else { 0 });
                let raw = |axis: &Axis, mm: f64| (axis.min + mm / axis.length * (axis.max - axis.min)).round() as u32;
                for (link, c) in pad.fingers.iter().zip(part) {
                    set(DIGITIZER, *link, CONTACT_ID, c.0);
                    set(DESKTOP, *link, X, raw(&pad.x, c.1));
                    set(DESKTOP, *link, Y, raw(&pad.y, pad.y.length - c.2));
                }
                for (link, c) in pad.fingers.iter().zip(part) {
                    let mut usages: Vec<u16> = [(c.3, TIP), (c.4, CONFIDENCE)].iter().filter(|u| u.0).map(|u| u.1).collect();
                    let mut length = usages.len() as u32;
                    if length > 0 {
                        HidP_SetUsages(HidP_Input, DIGITIZER, Some(*link), usages.as_mut_ptr(), &mut length, pad.data(), &report).ok().unwrap();
                    }
                }
                report
            }).collect()
        }
    }

    /// Everything read from one frame. Only the last report of a frame may give an answer.
    fn read(pad: &mut Pad, contacts: &[Contact]) -> Vec<Touch> {
        let mut answers: Vec<Option<Vec<Touch>>> = reports(pad, contacts).iter_mut().map(|r| pad.read(r)).collect();
        let last = answers.pop().unwrap();
        assert!(answers.iter().all(Option::is_none), "a frame was read before it was complete");
        last.expect("a complete frame")
    }

    #[test]
    fn positions_come_out_where_the_finger_is() {
        for (_, mut pad) in touchpads() {
            let (w, h) = (pad.x.length, pad.y.length);
            println!("{w} x {h} mm, {} fingers to a report", pad.fingers.len());
            for (x, y) in [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h), (w / 2.0, h / 2.0), (w - 1.5, 10.0), (33.3, 61.7)] {
                let touches = read(&mut pad, &[(3, x, y, true, true)]);
                assert_eq!(touches.len(), 1);
                assert_eq!(touches[0].id, 3);
                assert!(touches[0].position.distance(p(x, y)) < 0.2, "{x},{y} came out as {:?}", touches[0].position);
            }
        }
    }

    #[test]
    fn palms_and_lifted_fingers_dont_count() {
        for (_, mut pad) in touchpads() {
            assert!(read(&mut pad, &[(1, 40.0, 40.0, false, true)]).is_empty(), "a lifted finger");
            assert!(read(&mut pad, &[(1, 40.0, 40.0, true, false)]).is_empty(), "a palm");
            let both = read(&mut pad, &[(1, 20.0, 20.0, true, false), (2, 60.0, 30.0, true, true)]);
            assert_eq!(both.iter().map(|t| t.id).collect::<Vec<_>>(), [2], "a finger beside a palm");
        }
    }

    #[test]
    fn several_fingers_are_kept_apart() {
        for (_, mut pad) in touchpads() {
            for count in 1..=5 {
                let contacts: Vec<Contact> = (0..count).map(|i| (i, 10.0 + 20.0 * i as f64, 12.0 + 9.0 * i as f64, true, true)).collect();
                let touches = read(&mut pad, &contacts);
                assert_eq!(touches.len(), count as usize);
                for (touch, contact) in touches.iter().zip(&contacts) {
                    assert!(touch.id == contact.0 && touch.position.distance(p(contact.1, contact.2)) < 0.2);
                }
                assert!(read(&mut pad, &[(0, 10.0, 12.0, false, true)]).is_empty(), "and all gone after lifting");
            }
        }
    }

    /// The message Windows sends for reports from this device.
    fn message(device: HANDLE, reports: &[Vec<u8>]) -> RawInput {
        let size = reports[0].len();
        let mut data = vec![0u64; (size_of::<RAWINPUT>() + size * reports.len()).div_ceil(8)];
        unsafe {
            let raw = &mut *data.as_mut_ptr().cast::<RAWINPUT>();
            raw.header.dwType = RIM_TYPEHID.0;
            raw.header.hDevice = device;
            raw.data.hid.dwSizeHid = size as u32;
            raw.data.hid.dwCount = reports.len() as u32;
            let start = raw.data.hid.bRawData.as_mut_ptr();
            for (i, report) in reports.iter().enumerate() {
                std::ptr::copy_nonoverlapping(report.as_ptr(), start.add(i * size), size);
            }
        }
        RawInput(data)
    }

    #[test]
    fn a_drawing_on_this_touchpad_is_recognised() {
        for (device, pad) in touchpads() {
            for (name, shape) in [("S", shapes::s()), ("C", shapes::c()), ("Y", shapes::y()), ("N", shapes::n())] {
                let gestures: Vec<Gesture> = [("S", shapes::s()), ("C", shapes::c()), ("Y", shapes::y()), ("N", shapes::n())].into_iter().map(|(n, s)| Gesture::new(n, shapes::variants(s), Action::Mute)).collect();
                let settings = Configuration { gestures, edge: EdgeSettings::default(), dial_enabled: true, shows_mini_pad: true, hotkey: Hotkey::Alt, paused: false };
                let (mut pads, mut engine) = (Touchpads::default(), TouchEngine::new(p(pad.x.length, pad.y.length), settings.edge));
                let (mut time, mut drawn) = (0.0, None);
                let mut frames: Vec<Vec<Vec<u8>>> = shape.resampled(80).iter().map(|q| reports(&pad, &[(1, q.x + 40.0, q.y + 20.0, true, true)])).collect();
                frames.push(reports(&pad, &[(1, 60.0, 30.0, false, true)]));
                // Two reports to a message, as Windows sends them when a program is busy.
                for pair in frames.chunks(2) {
                    for frame in pads.read(&mut message(device, &pair.concat())) {
                        time += 0.008;
                        assert!((frame.size.x, frame.size.y) == (pad.x.length, pad.y.length));
                        if let Some(Event::StrokeFinished(stroke)) = engine.process(&frame.touches, HotkeyState::Armed, false, time) {
                            drawn = Some(stroke);
                        }
                    }
                }
                let found = settings.recognizer(None).recognize(&drawn.expect("the drawing ends when the finger lifts")).and_then(|m| settings.gesture(m.id).map(|g| g.name.clone()));
                assert_eq!(found.as_deref(), Some(name));
            }
        }
    }
}

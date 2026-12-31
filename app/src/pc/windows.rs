//! Windows: before a message gets to the window, this looks at it. Pens say in there how hard they are pressed, and
//! touchpads where the fingers are, see
//! https://learn.microsoft.com/windows-hardware/design/component-guidelines/touchpad-windows-precision-touchpad-collection

use super::{press, report, turn};
use crate::pad::Finger;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HIDP_STATUS_SUCCESS, HIDP_VALUE_CAPS, HidP_GetCaps, HidP_GetUsageValue,
    HidP_GetUsages, HidP_GetValueCaps, HidP_Input, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{HANDLE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::Pointer::{
    GetPointerPenInfo, GetPointerType, POINTER_FLAG_INCONTACT, POINTER_FLAG_INRANGE,
    POINTER_PEN_INFO,
};
use windows::Win32::UI::Input::{
    GetCurrentInputMessageSource, GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList,
    HRAWINPUT, IMDT_TOUCHPAD, IMDT_UNAVAILABLE, INPUT_MESSAGE_SOURCE, RAWINPUTDEVICE,
    RAWINPUTDEVICELIST, RAWINPUTHEADER, RID_DEVICE_INFO, RID_INPUT, RIDEV_REMOVE, RIDI_DEVICEINFO,
    RIDI_PREPARSEDDATA, RIM_TYPEHID, RegisterRawInputDevices,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, MSG, PEN_FLAG_ERASER, PEN_FLAG_INVERTED, PEN_MASK_PRESSURE,
    POINTER_INPUT_TYPE, PT_PEN, SetWindowsHookExW, WH_GETMESSAGE, WM_INPUT, WM_POINTERDOWN,
    WM_POINTERLEAVE, WM_POINTERUP, WM_POINTERUPDATE,
};

/// Usage pages and usages, from the tables of HID.
const DESKTOP: u16 = 0x01;
const DIGITIZER: u16 = 0x0d;
const TOUCHPAD: u16 = 0x05;
const X: u16 = 0x30;
const Y: u16 = 0x31;
const TIP: u16 = 0x42;
const ID: u16 = 0x51;
const COUNT: u16 = 0x54;

static ON: AtomicBool = AtomicBool::new(false);

thread_local! {
    static PADS: RefCell<HashMap<isize, Option<Pad>>> = RefCell::default();
}

/// Called on the thread of the window, which is where its messages are.
pub fn watch() {
    // SAFETY: the function stays where it is, and it is only for this thread, until that ends.
    let set = unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(look), None, GetCurrentThreadId()) };
    if let Err(e) = set {
        eprintln!("pens cannot say how hard they are pressed: {e}");
    }
}

unsafe extern "system" fn look(code: i32, taken: WPARAM, at: LPARAM) -> LRESULT {
    // A message can be looked at first and taken out later. Only then it counts.
    if code == HC_ACTION as i32 && taken.0 == 1 {
        // SAFETY: for this kind of hook that is what it points to.
        let m = unsafe { &*(at.0 as *const MSG) };
        match m.message {
            WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP | WM_POINTERLEAVE => {
                pen((m.wParam.0 & 0xffff) as u32)
            }
            WM_INPUT if ON.load(Ordering::Relaxed) => touches(HRAWINPUT(m.lParam.0 as _)),
            _ => {}
        }
    }
    // SAFETY: with what it was called with.
    unsafe { CallNextHookEx(None, code, taken, at) }
}

fn pen(id: u32) {
    let (mut kind, mut p) = (POINTER_INPUT_TYPE::default(), POINTER_PEN_INFO::default());
    // SAFETY: both are written during the call.
    let is = unsafe {
        GetPointerType(id, &mut kind).is_ok()
            && kind == PT_PEN
            && GetPointerPenInfo(id, &mut p).is_ok()
    };
    if !is {
        // A finger does not say it.
        turn(false);
        return press(None);
    }
    let near = p.pointerInfo.pointerFlags.contains(POINTER_FLAG_INRANGE);
    turn(near && p.penFlags & (PEN_FLAG_INVERTED | PEN_FLAG_ERASER) != 0);
    let down = p.pointerInfo.pointerFlags.contains(POINTER_FLAG_INCONTACT);
    let says = p.penMask & PEN_MASK_PRESSURE != 0;
    press((down && says).then(|| f64::from(p.pressure) / 1024.0));
}

/// A touchpad: how to read what it says, and where a finger can be.
struct Pad {
    about: Vec<u64>,
    /// The part that says how many fingers there are.
    count: u16,
    fingers: Vec<Place>,
    /// Not all fingers fit into one message: how many are still to come, and those that have come.
    missing: u32,
    all: Vec<Finger>,
    shape: [f64; 2],
}

/// The part of a message for one finger.
struct Place {
    part: u16,
    x: [i32; 2],
    y: [i32; 2],
}

impl Pad {
    fn how(&self) -> PHIDP_PREPARSED_DATA {
        PHIDP_PREPARSED_DATA(self.about.as_ptr() as isize)
    }

    fn of(device: HANDLE) -> Option<Self> {
        let mut n = 0;
        // SAFETY: without room it says how much it needs, and then it gets that. 64 bits, because there are pointers in it.
        let about = unsafe {
            GetRawInputDeviceInfoW(Some(device), RIDI_PREPARSEDDATA, None, &mut n);
            let mut about = vec![0u64; (n as usize).div_ceil(8)];
            let done = GetRawInputDeviceInfoW(
                Some(device),
                RIDI_PREPARSEDDATA,
                Some(about.as_mut_ptr().cast()),
                &mut n,
            );
            (n > 0 && done != u32::MAX).then_some(about)?
        };
        let mut pad = Self {
            about,
            count: 0,
            fingers: Vec::new(),
            missing: 0,
            all: Vec::new(),
            shape: [1.6, 1.0],
        };
        let mut caps = HIDP_CAPS::default();
        // SAFETY: what it reads from lives in `pad`, and there is room for as many entries as it says.
        let values = unsafe {
            if HidP_GetCaps(pad.how(), &mut caps) != HIDP_STATUS_SUCCESS {
                return None;
            }
            let mut n = caps.NumberInputValueCaps;
            let mut values = vec![HIDP_VALUE_CAPS::default(); usize::from(n)];
            if HidP_GetValueCaps(HidP_Input, values.as_mut_ptr(), &mut n, pad.how())
                != HIDP_STATUS_SUCCESS
            {
                return None;
            }
            values.truncate(usize::from(n));
            values
        };
        // SAFETY: which of both it is, it says itself.
        let usage = |v: &HIDP_VALUE_CAPS| unsafe {
            if v.IsRange {
                v.Anonymous.Range.UsageMin
            } else {
                v.Anonymous.NotRange.Usage
            }
        };
        for v in &values {
            if (v.UsagePage, usage(v)) == (DIGITIZER, COUNT) {
                pad.count = v.LinkCollection;
            }
            if (v.UsagePage, usage(v)) != (DESKTOP, X) {
                continue;
            }
            let y = values.iter().find(|w| {
                (w.UsagePage, usage(w)) == (DESKTOP, Y) && w.LinkCollection == v.LinkCollection
            })?;
            pad.fingers.push(Place {
                part: v.LinkCollection,
                x: [v.LogicalMin, v.LogicalMax],
                y: [y.LogicalMin, y.LogicalMax],
            });
            let long = |c: &HIDP_VALUE_CAPS| f64::from(c.PhysicalMax) - f64::from(c.PhysicalMin);
            if long(v) > 0.0 && long(y) > 0.0 {
                pad.shape = [long(v), long(y)];
            }
        }
        (!pad.fingers.is_empty()).then_some(pad)
    }

    /// Reads one message. True: all fingers are known.
    fn read(&mut self, report: &mut [u8]) -> bool {
        let how = self.how();
        let value = |part: u16, page: u16, usage: u16| {
            let mut v = 0;
            // SAFETY: `how` belongs to the device that has sent it.
            let done = unsafe {
                HidP_GetUsageValue(HidP_Input, page, Some(part), usage, &mut v, how, report)
            };
            (done == HIDP_STATUS_SUCCESS).then_some(v)
        };
        let count = value(self.count, DIGITIZER, COUNT).unwrap_or(0);
        // Those that follow to complete it say none.
        if count > 0 {
            (self.missing, self.all) = (count, Vec::new());
        }
        let here: Vec<_> = (self.fingers.iter())
            .map(|f| {
                (
                    f,
                    value(f.part, DIGITIZER, ID),
                    value(f.part, DESKTOP, X),
                    value(f.part, DESKTOP, Y),
                )
            })
            .take(self.missing as usize)
            .collect();
        let mut found = Vec::new();
        for (f, id, x, y) in here {
            self.missing -= 1;
            let (mut on, mut n) = ([0u16; 16], 16);
            // SAFETY: there is room for as many as it says.
            let done = unsafe {
                HidP_GetUsages(
                    HidP_Input,
                    DIGITIZER,
                    Some(f.part),
                    on.as_mut_ptr(),
                    &mut n,
                    how,
                    report,
                )
            };
            let down = done == HIDP_STATUS_SUCCESS && on[..(n as usize).min(16)].contains(&TIP);
            if let (true, Some(id), Some(x), Some(y)) = (down, id, x, y) {
                let part = |v: u32, [min, max]: [i32; 2]| {
                    ((f64::from(v) - f64::from(min)) / (f64::from(max) - f64::from(min)).max(1.0))
                        .clamp(0.0, 1.0)
                };
                found.push(Finger {
                    id: id as usize,
                    at: [part(x, f.x), part(y, f.y)],
                });
            }
        }
        self.all.extend(found);
        self.missing == 0
    }
}

fn touches(input: HRAWINPUT) {
    const HEAD: usize = size_of::<RAWINPUTHEADER>();
    let mut n = 0;
    // SAFETY: without room it says how much it needs, and then it gets that.
    let b = unsafe {
        GetRawInputData(input, RID_INPUT, None, &mut n, HEAD as u32);
        let mut b = vec![0u64; (n as usize).div_ceil(8).max(8)];
        let done = GetRawInputData(
            input,
            RID_INPUT,
            Some(b.as_mut_ptr().cast()),
            &mut n,
            HEAD as u32,
        );
        if n == 0 || done == u32::MAX {
            return;
        }
        b
    };
    // SAFETY: it begins with this, and there are more bytes than that.
    let head = unsafe { &*b.as_ptr().cast::<RAWINPUTHEADER>() };
    if head.dwType != RIM_TYPEHID.0 {
        return;
    }
    // SAFETY: they are numbers, and as many bytes as were written.
    let bytes = unsafe {
        std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), (n as usize).min(b.len() * 8))
    };
    let Some((sizes, rest)) = bytes.get(HEAD..).and_then(|r| r.split_first_chunk::<8>()) else {
        return;
    };
    let number =
        |i: usize| u32::from_ne_bytes(sizes[i..][..4].try_into().expect("four bytes")) as usize;
    let (size, count) = (number(0), number(4));
    if size == 0 {
        return;
    }
    PADS.with_borrow_mut(|pads| {
        let pad = pads
            .entry(head.hDevice.0 as isize)
            .or_insert_with(|| Pad::of(head.hDevice));
        let Some(pad) = pad else { return };
        for one in rest.chunks_exact(size).take(count) {
            if pad.read(&mut one.to_vec()) {
                report(std::mem::take(&mut pad.all), pad.shape);
            }
        }
    });
}

/// Whether there is one that says where the fingers are.
fn is_there() -> bool {
    let (mut n, each) = (0, size_of::<RAWINPUTDEVICELIST>() as u32);
    // SAFETY: without room it says how many there are, and then it gets room for them. Each one is asked for what it is, with
    // a struct that says how large it is.
    unsafe {
        GetRawInputDeviceList(None, &mut n, each);
        let mut all = vec![RAWINPUTDEVICELIST::default(); n as usize];
        let found = GetRawInputDeviceList(Some(all.as_mut_ptr()), &mut n, each);
        all.truncate(if found == u32::MAX { 0 } else { found as usize });
        all.iter().filter(|d| d.dwType == RIM_TYPEHID).any(|d| {
            let mut size = size_of::<RID_DEVICE_INFO>() as u32;
            let mut i = RID_DEVICE_INFO {
                cbSize: size,
                ..Default::default()
            };
            let to = Some((&raw mut i).cast());
            let done = GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICEINFO, to, &mut size);
            done != u32::MAX
                && (i.Anonymous.hid.usUsagePage, i.Anonymous.hid.usUsage) == (DIGITIZER, TOUCHPAD)
        })
    }
}

pub fn report_touches(on: bool) -> Result<(), String> {
    if on && !is_there() {
        return Err("There is no touchpad that tells where the fingers are".into());
    }
    let mut all = RAWINPUTDEVICE {
        usUsagePage: DIGITIZER,
        usUsage: TOUCHPAD,
        ..Default::default()
    };
    if !on {
        all.dwFlags = RIDEV_REMOVE;
    }
    // SAFETY: one entry with its size. Without a window it is for the one that has the keyboard.
    let done = unsafe { RegisterRawInputDevices(&[all], size_of::<RAWINPUTDEVICE>() as u32) };
    ON.store(on && done.is_ok(), Ordering::Relaxed);
    done.map_err(|e| format!("The touchpad cannot be read: {e}"))
}

/// Whether the message that is worked on now is from a touchpad.
pub fn is_touchpad() -> Option<bool> {
    let mut s = INPUT_MESSAGE_SOURCE::default();
    // SAFETY: it writes two numbers.
    unsafe { GetCurrentInputMessageSource(&mut s) }.ok()?;
    (s.deviceType != IMDT_UNAVAILABLE).then_some(s.deviceType == IMDT_TOUCHPAD)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without one it says so, and nothing is left behind.
    #[test]
    fn a_touchpad_is_there_or_not() {
        if is_there() {
            assert!(report_touches(true).is_ok() && report_touches(false).is_ok());
        } else {
            assert!(report_touches(true).is_err() && !ON.load(Ordering::Relaxed));
        }
        assert!(Pad::of(HANDLE::default()).is_none());
        touches(HRAWINPUT::default());
    }
}

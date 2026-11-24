//! macOS: built-in panels through DisplayServices, external monitors through
//! DDC/CI over IOAVService (Apple silicon; Intel Macs get software dimming
//! only for external monitors).
//!
//! An external monitor is found as a `DCPAVServiceProxy` registry entry with
//! `Location = External`; the framebuffer entry (`AppleCLCD2` or
//! `IOMobileFramebufferShim`) listed before it describes the monitor, which is
//! how it is paired with a CoreGraphics display.

use std::ffi::c_void;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::Duration;

use super::mccs::{self, VCP_BRIGHTNESS, VCP_CONTRAST, VCP_REPLY_LEN};
use super::{Control, Display, Scan};
use crate::macos::logic::{self, CgDisplay, Framebuffer};
use crate::macos::{self as mac, Cf};

const BACKLIGHT_DEVICE: &str = "DisplayServices";
const REPLY_DELAY: Duration = Duration::from_millis(50);
const WRITE_DELAY: Duration = Duration::from_millis(50);
const RETRIES: usize = 3;

/// An IOAVService (a CoreFoundation object), usable from the worker thread.
struct AvService(Cf);

// SAFETY: IOAVService calls are thread safe; all access goes through SERVICES' mutex.
unsafe impl Send for AvService {}

/// DDC/CI services of the last scan, by display id.
static SERVICES: Mutex<Vec<(u32, AvService)>> = Mutex::new(Vec::new());

impl AvService {
    fn write(&self, message: &[u8]) -> Result<(), String> {
        let write = mac::private().av_write.ok_or("IOAVService is not available")?;
        // The first byte (0x51) is passed as the "data address".
        let mut data = message[1..].to_vec();
        // SAFETY: the buffer is valid for its length.
        let rc = unsafe {
            write(
                self.0.ptr(),
                u32::from(mccs::DDC_CI_ADDR),
                u32::from(mccs::HOST_ADDR_SRC),
                data.as_mut_ptr() as *mut c_void,
                data.len() as u32,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("IOAVServiceWriteI2C failed ({rc:#x})"))
        }
    }

    fn get_vcp(&self, code: u8) -> Result<(u16, u16), String> {
        let read = mac::private().av_read.ok_or("IOAVService is not available")?;
        let mut last = String::from("no attempt");
        for _ in 0..RETRIES {
            if let Err(e) = self.write(&mccs::get_vcp_request(code)) {
                last = e;
                sleep(WRITE_DELAY);
                continue;
            }
            sleep(REPLY_DELAY);
            let mut reply = [0u8; VCP_REPLY_LEN];
            // SAFETY: the buffer is valid for its length.
            let rc = unsafe {
                read(
                    self.0.ptr(),
                    u32::from(mccs::DDC_CI_ADDR),
                    u32::from(mccs::HOST_ADDR_SRC),
                    reply.as_mut_ptr() as *mut c_void,
                    reply.len() as u32,
                )
            };
            if rc != 0 {
                last = format!("IOAVServiceReadI2C failed ({rc:#x})");
            } else {
                match mccs::parse_vcp_reply(&reply, code) {
                    Ok(v) => return Ok(v),
                    Err(e) if e.kind() == std::io::ErrorKind::Unsupported => return Err(e.to_string()),
                    Err(e) => last = e.to_string(),
                }
            }
            sleep(WRITE_DELAY);
        }
        Err(last)
    }

    fn set_vcp(&self, code: u8, value: u16) -> Result<(), String> {
        let result = self.write(&mccs::set_vcp_request(code, value));
        sleep(WRITE_DELAY);
        result
    }
}

fn number(dict: *const c_void, key: &str) -> Option<u32> {
    mac::number_value(mac::dict_get(dict, key)).and_then(|n| u32::try_from(n).ok())
}

/// External AV services with the framebuffer attributes in front of them.
fn av_services() -> Vec<(Framebuffer, AvService)> {
    let Some(create) = mac::private().av_create else { return Vec::new() };
    let mut out = Vec::new();
    let mut framebuffer = Framebuffer::default();
    for entry in mac::io_service_entries() {
        let name = mac::io_name(entry.0);
        if name.starts_with("AppleCLCD2") || name.starts_with("IOMobileFramebufferShim") {
            framebuffer = Framebuffer::default();
            if let Some(attrs) = mac::io_property(entry.0, "DisplayAttributes") {
                let product = mac::dict_get(attrs.ptr(), "ProductAttributes");
                framebuffer = Framebuffer {
                    vendor: mac::string_value(mac::dict_get(product, "ManufacturerID"))
                        .and_then(|m| logic::eisa_vendor(&m)),
                    product: number(product, "ProductID"),
                    serial: number(product, "SerialNumber"),
                    name: mac::string_value(mac::dict_get(product, "ProductName")),
                };
            }
        } else if name.starts_with("DCPAVServiceProxy") {
            let external = mac::io_property(entry.0, "Location")
                .and_then(|l| mac::string_value(l.ptr()))
                .is_some_and(|l| l == "External");
            if !external {
                continue;
            }
            // SAFETY: valid registry entry; returns a +1 object or null.
            if let Some(service) = Cf::new(unsafe { create(std::ptr::null(), entry.0) }) {
                out.push((std::mem::take(&mut framebuffer), AvService(service)));
            }
        }
    }
    out
}

fn cg_display(id: u32) -> CgDisplay {
    // SAFETY: plain queries.
    unsafe {
        CgDisplay {
            id,
            vendor: mac::CGDisplayVendorNumber(id),
            model: mac::CGDisplayModelNumber(id),
            serial: mac::CGDisplaySerialNumber(id),
        }
    }
}

pub fn scan(include_internal: bool) -> Scan {
    let mut scan = Scan::default();
    let ids = mac::online_displays();

    for &id in ids.iter().filter(|&&id| mac::is_builtin(id)) {
        if !include_internal {
            continue;
        }
        let (control, brightness) = match mac::builtin_brightness(id) {
            Some(b) => (Control::Backlight { device: BACKLIGHT_DEVICE.into(), max: 100 }, builtin_percent(b)),
            None => (Control::Software, 100.0),
        };
        scan.displays.push(Display {
            name: "Built-in Display".into(),
            connector: Some(logic::connector(id)),
            internal: true,
            primary: false,
            control,
            brightness,
            contrast: None,
        });
    }

    let externals: Vec<CgDisplay> = ids.iter().filter(|&&id| !mac::is_builtin(id)).map(|&id| cg_display(id)).collect();
    let services = av_services();
    let framebuffers: Vec<Framebuffer> = services.iter().map(|(f, _)| f.clone()).collect();
    let pairs = logic::match_displays(&externals, &framebuffers);
    let mut services: Vec<Option<(Framebuffer, AvService)>> = services.into_iter().map(Some).collect();
    let mut kept = Vec::new();

    for (index, display) in externals.iter().enumerate() {
        let service = pairs.iter().find(|p| p.0 == index).and_then(|p| services[p.1].take());
        let fb_name = service.as_ref().and_then(|(fb, _)| fb.name.clone());
        let name = mac::display_name(display.id).or(fb_name).unwrap_or_else(|| format!("Display {}", display.id));
        let mut entry = Display {
            name,
            connector: Some(logic::connector(display.id)),
            internal: false,
            primary: false,
            control: Control::Software,
            brightness: 100.0,
            contrast: None,
        };
        if let Some((_, av)) = service {
            if let Ok((current, max)) = av.get_vcp(VCP_BRIGHTNESS) {
                let contrast = av.get_vcp(VCP_CONTRAST).ok();
                entry.control = Control::Ddc { bus: display.id, max, contrast_max: contrast.map(|c| c.1) };
                entry.brightness = super::ddc_percent(current, max);
                entry.contrast = contrast.map(|(c, m)| super::ddc_percent(c, m));
                kept.push((display.id, av));
            }
        }
        scan.displays.push(entry);
    }
    if let Ok(mut s) = SERVICES.lock() {
        *s = kept;
    }
    scan
}

fn with_service<T>(id: u32, f: impl FnOnce(&AvService) -> Result<T, String>) -> Result<T, String> {
    let services = SERVICES.lock().map_err(|_| "DDC/CI state poisoned".to_string())?;
    let (_, av) = services.iter().find(|(d, _)| *d == id).ok_or("monitor is no longer connected")?;
    f(av)
}

/// Lowest DisplayServices value used: never fully off, as on the other
/// platforms (see `backlight_min_raw`).
const BUILTIN_MIN: f64 = 0.01;

fn builtin_percent(value: f32) -> f64 {
    ((f64::from(value) - BUILTIN_MIN) / (1.0 - BUILTIN_MIN) * 100.0).clamp(0.0, 100.0)
}

pub fn set_brightness(control: &Control, percent: f64) -> Result<(), String> {
    match control {
        Control::Backlight { .. } => {
            let id = mac::online_displays().into_iter().find(|&id| mac::is_builtin(id)).ok_or("no built-in display")?;
            let value = BUILTIN_MIN + (1.0 - BUILTIN_MIN) * percent.clamp(0.0, 100.0) / 100.0;
            mac::set_builtin_brightness(id, value as f32)
        }
        Control::Ddc { bus, max, .. } => with_service(*bus, |av| av.set_vcp(VCP_BRIGHTNESS, super::ddc_raw(percent, *max))),
        Control::Software => Ok(()),
    }
}

pub fn set_contrast(control: &Control, percent: f64) -> Result<(), String> {
    match control {
        Control::Ddc { bus, contrast_max: Some(max), .. } => {
            with_service(*bus, |av| av.set_vcp(VCP_CONTRAST, super::ddc_raw(percent, *max)))
        }
        _ => Err("contrast is not supported by this display".into()),
    }
}

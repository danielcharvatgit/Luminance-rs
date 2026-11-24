//! Bindings to the macOS frameworks the backends need: CoreFoundation,
//! IOKit and CoreGraphics (public, linked), DisplayServices, CoreDisplay and
//! IOAVService (private, looked up at run time so that a missing symbol only
//! disables that feature).

#![allow(non_upper_case_globals, non_camel_case_types, clippy::upper_case_acronyms)]

pub mod logic;

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::OnceLock;

pub type CFTypeRef = *const c_void;
pub type CFStringRef = CFTypeRef;
pub type CFDictionaryRef = CFTypeRef;
pub type CFIndex = isize;
pub type CGDirectDisplayID = u32;
pub type CGError = i32;
pub type boolean_t = i32;
pub type io_object_t = u32;
pub type kern_return_t = i32;

const kCFStringEncodingUTF8: u32 = 0x0800_0100;
const kCFNumberSInt64Type: CFIndex = 4;
const kIORegistryIterateRecursively: u32 = 1;

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        len: CFIndex,
        encoding: u32,
        external: u8,
    ) -> CFStringRef;
    fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, size: CFIndex, encoding: u32) -> u8;
    fn CFNumberGetValue(n: CFTypeRef, kind: CFIndex, out: *mut c_void) -> u8;
    fn CFBooleanGetValue(b: CFTypeRef) -> u8;
    fn CFDictionaryGetValue(d: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
    fn CFDictionaryGetCount(d: CFDictionaryRef) -> CFIndex;
    fn CFDictionaryGetKeysAndValues(d: CFDictionaryRef, keys: *mut CFTypeRef, values: *mut CFTypeRef);
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> CFTypeRef;
    fn IOServiceGetMatchingService(main_port: u32, matching: CFTypeRef) -> io_object_t;
    fn IORegistryEntryCreateCFProperty(entry: io_object_t, key: CFStringRef, alloc: CFTypeRef, options: u32) -> CFTypeRef;
    fn IORegistryGetRootEntry(main_port: u32) -> io_object_t;
    fn IORegistryEntryCreateIterator(entry: io_object_t, plane: *const c_char, options: u32, it: *mut io_object_t) -> kern_return_t;
    fn IOIteratorNext(it: io_object_t) -> io_object_t;
    fn IORegistryEntryGetName(entry: io_object_t, name: *mut c_char) -> kern_return_t;
    fn IOObjectRelease(obj: io_object_t) -> kern_return_t;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    pub fn CGGetOnlineDisplayList(max: u32, displays: *mut CGDirectDisplayID, count: *mut u32) -> CGError;
    pub fn CGDisplayIsBuiltin(id: CGDirectDisplayID) -> boolean_t;
    pub fn CGDisplayVendorNumber(id: CGDirectDisplayID) -> u32;
    pub fn CGDisplayModelNumber(id: CGDirectDisplayID) -> u32;
    pub fn CGDisplaySerialNumber(id: CGDirectDisplayID) -> u32;
    pub fn CGDisplayMirrorsDisplay(id: CGDirectDisplayID) -> CGDirectDisplayID;
    pub fn CGDisplayGammaTableCapacity(id: CGDirectDisplayID) -> u32;
    pub fn CGGetDisplayTransferByTable(
        id: CGDirectDisplayID,
        capacity: u32,
        red: *mut f32,
        green: *mut f32,
        blue: *mut f32,
        count: *mut u32,
    ) -> CGError;
    pub fn CGSetDisplayTransferByTable(
        id: CGDirectDisplayID,
        size: u32,
        red: *const f32,
        green: *const f32,
        blue: *const f32,
    ) -> CGError;
    pub fn CGDisplayRestoreColorSyncSettings();
}

/// An owned (+1) CoreFoundation object.
pub struct Cf(CFTypeRef);

impl Cf {
    pub fn new(ptr: CFTypeRef) -> Option<Self> {
        (!ptr.is_null()).then_some(Cf(ptr))
    }

    pub fn ptr(&self) -> CFTypeRef {
        self.0
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: we own one reference.
        unsafe { CFRelease(self.0) }
    }
}

pub fn cf_string(s: &str) -> Option<Cf> {
    // SAFETY: bytes/len describe a valid UTF-8 buffer.
    Cf::new(unsafe {
        CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as CFIndex, kCFStringEncodingUTF8, 0)
    })
}

/// Reads a borrowed CFString.
pub fn string_value(v: CFTypeRef) -> Option<String> {
    // SAFETY: type checked before use; the buffer is large enough and NUL terminated.
    unsafe {
        if v.is_null() || CFGetTypeID(v) != CFStringGetTypeID() {
            return None;
        }
        let mut buf = [0 as c_char; 512];
        if CFStringGetCString(v, buf.as_mut_ptr(), buf.len() as CFIndex, kCFStringEncodingUTF8) == 0 {
            return None;
        }
        Some(CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned())
    }
}

/// Reads a borrowed CFNumber.
pub fn number_value(v: CFTypeRef) -> Option<i64> {
    // SAFETY: type checked before use.
    unsafe {
        if v.is_null() || CFGetTypeID(v) != CFNumberGetTypeID() {
            return None;
        }
        let mut out: i64 = 0;
        (CFNumberGetValue(v, kCFNumberSInt64Type, &mut out as *mut i64 as *mut c_void) != 0).then_some(out)
    }
}

/// Reads a borrowed CFBoolean.
pub fn bool_value(v: CFTypeRef) -> Option<bool> {
    // SAFETY: type checked before use.
    unsafe {
        if v.is_null() || CFGetTypeID(v) != CFBooleanGetTypeID() {
            return None;
        }
        Some(CFBooleanGetValue(v) != 0)
    }
}

/// A borrowed value of a borrowed CFDictionary.
pub fn dict_get(dict: CFTypeRef, key: &str) -> CFTypeRef {
    let Some(key) = cf_string(key) else { return std::ptr::null() };
    // SAFETY: type checked before use; the key lives until the call returns.
    unsafe {
        if dict.is_null() || CFGetTypeID(dict) != CFDictionaryGetTypeID() {
            return std::ptr::null();
        }
        CFDictionaryGetValue(dict, key.ptr())
    }
}

/// All values of a borrowed CFDictionary (borrowed as well).
pub fn dict_values(dict: CFTypeRef) -> Vec<(CFTypeRef, CFTypeRef)> {
    // SAFETY: type checked; the buffers have the dictionary's size.
    unsafe {
        if dict.is_null() || CFGetTypeID(dict) != CFDictionaryGetTypeID() {
            return Vec::new();
        }
        let n = CFDictionaryGetCount(dict).max(0) as usize;
        let mut keys = vec![std::ptr::null(); n];
        let mut values = vec![std::ptr::null(); n];
        CFDictionaryGetKeysAndValues(dict, keys.as_mut_ptr(), values.as_mut_ptr());
        keys.into_iter().zip(values).collect()
    }
}

/// An owned IOKit object.
pub struct IoObject(pub io_object_t);

impl Drop for IoObject {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: we own the reference.
            unsafe { IOObjectRelease(self.0) };
        }
    }
}

/// A registry property of an entry (+1).
pub fn io_property(entry: io_object_t, key: &str) -> Option<Cf> {
    let key = cf_string(key)?;
    // SAFETY: valid entry and key.
    Cf::new(unsafe { IORegistryEntryCreateCFProperty(entry, key.ptr(), std::ptr::null(), 0) })
}

pub fn io_name(entry: io_object_t) -> String {
    let mut buf = [0 as c_char; 128];
    // SAFETY: io_name_t is 128 bytes.
    if unsafe { IORegistryEntryGetName(entry, buf.as_mut_ptr()) } != 0 {
        return String::new();
    }
    // SAFETY: NUL terminated by IOKit.
    unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
}

/// Every entry of the IOService plane, depth first (as the registry lists it).
pub fn io_service_entries() -> Vec<IoObject> {
    let mut out = Vec::new();
    // SAFETY: plain IOKit iteration; every returned object is released by IoObject.
    unsafe {
        let root = IoObject(IORegistryGetRootEntry(0));
        let mut it: io_object_t = 0;
        if IORegistryEntryCreateIterator(root.0, c"IOService".as_ptr(), kIORegistryIterateRecursively, &mut it) != 0 {
            return out;
        }
        let it = IoObject(it);
        loop {
            let entry = IOIteratorNext(it.0);
            if entry == 0 {
                break;
            }
            out.push(IoObject(entry));
        }
    }
    out
}

/// `Some(true)` when the laptop lid is closed, `None` without a lid.
pub fn clamshell_closed() -> Option<bool> {
    // SAFETY: IOServiceMatching's dictionary is consumed by IOServiceGetMatchingService.
    let root = IoObject(unsafe { IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr())) });
    if root.0 == 0 {
        return None;
    }
    let value = io_property(root.0, "AppleClamshellState")?;
    bool_value(value.ptr())
}

/// Online displays, mirrored secondaries left out.
pub fn online_displays() -> Vec<CGDirectDisplayID> {
    let mut ids = [0u32; 32];
    let mut count = 0u32;
    // SAFETY: the buffer holds `max` ids.
    if unsafe { CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) } != 0 {
        return Vec::new();
    }
    ids[..count as usize]
        .iter()
        .copied()
        // SAFETY: plain queries on valid ids.
        .filter(|&id| unsafe { CGDisplayMirrorsDisplay(id) } == 0)
        .collect()
}

pub fn is_builtin(id: CGDirectDisplayID) -> bool {
    // SAFETY: plain query.
    unsafe { CGDisplayIsBuiltin(id) != 0 }
}

/// A symbol of a (private) framework, or `None`.
pub fn symbol(framework: &str, name: &str) -> Option<*mut c_void> {
    let path = CString::new(framework).ok()?;
    let name = CString::new(name).ok()?;
    // SAFETY: dlopen/dlsym with valid C strings; the library stays loaded.
    unsafe {
        let lib = libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if lib.is_null() {
            return None;
        }
        let sym = libc::dlsym(lib, name.as_ptr());
        (!sym.is_null()).then_some(sym)
    }
}

const DISPLAY_SERVICES: &str = "/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";
const CORE_DISPLAY: &str = "/System/Library/Frameworks/CoreDisplay.framework/CoreDisplay";
const IOKIT: &str = "/System/Library/Frameworks/IOKit.framework/IOKit";

type GetBrightness = unsafe extern "C" fn(CGDirectDisplayID, *mut f32) -> i32;
type SetBrightness = unsafe extern "C" fn(CGDirectDisplayID, f32) -> i32;
type InfoDictionary = unsafe extern "C" fn(CGDirectDisplayID) -> CFDictionaryRef;
type AvCreate = unsafe extern "C" fn(CFTypeRef, io_object_t) -> CFTypeRef;
type AvI2c = unsafe extern "C" fn(CFTypeRef, u32, u32, *mut c_void, u32) -> kern_return_t;

pub struct Private {
    get_brightness: Option<GetBrightness>,
    set_brightness: Option<SetBrightness>,
    info_dictionary: Option<InfoDictionary>,
    pub av_create: Option<AvCreate>,
    pub av_read: Option<AvI2c>,
    pub av_write: Option<AvI2c>,
}

/// The private functions, looked up once.
pub fn private() -> &'static Private {
    static P: OnceLock<Private> = OnceLock::new();
    P.get_or_init(|| {
        // SAFETY: the symbols have these C signatures (as used by
        // MonitorControl, Lunar and m1ddc); transmute only reinterprets the pointer.
        unsafe {
            Private {
                get_brightness: symbol(DISPLAY_SERVICES, "DisplayServicesGetBrightness")
                    .map(|s| std::mem::transmute::<*mut c_void, GetBrightness>(s)),
                set_brightness: symbol(DISPLAY_SERVICES, "DisplayServicesSetBrightness")
                    .map(|s| std::mem::transmute::<*mut c_void, SetBrightness>(s)),
                info_dictionary: symbol(CORE_DISPLAY, "CoreDisplay_DisplayCreateInfoDictionary")
                    .map(|s| std::mem::transmute::<*mut c_void, InfoDictionary>(s)),
                av_create: symbol(IOKIT, "IOAVServiceCreateWithService")
                    .map(|s| std::mem::transmute::<*mut c_void, AvCreate>(s)),
                av_read: symbol(IOKIT, "IOAVServiceReadI2C").map(|s| std::mem::transmute::<*mut c_void, AvI2c>(s)),
                av_write: symbol(IOKIT, "IOAVServiceWriteI2C").map(|s| std::mem::transmute::<*mut c_void, AvI2c>(s)),
            }
        }
    })
}

/// Built-in panel brightness, 0..1.
pub fn builtin_brightness(id: CGDirectDisplayID) -> Option<f32> {
    let get = private().get_brightness?;
    let mut value = 0f32;
    // SAFETY: valid out pointer.
    (unsafe { get(id, &mut value) } == 0).then_some(value)
}

pub fn set_builtin_brightness(id: CGDirectDisplayID, value: f32) -> Result<(), String> {
    let set = private().set_brightness.ok_or("DisplayServices is not available")?;
    // SAFETY: plain call.
    match unsafe { set(id, value.clamp(0.0, 1.0)) } {
        0 => Ok(()),
        e => Err(format!("DisplayServicesSetBrightness failed ({e})")),
    }
}

/// The display's product name from CoreDisplay, preferring English.
pub fn display_name(id: CGDirectDisplayID) -> Option<String> {
    let info = Cf::new(unsafe { (private().info_dictionary?)(id) })?;
    let names = dict_get(info.ptr(), "DisplayProductName");
    let english = string_value(dict_get(names, "en_US"));
    english.or_else(|| dict_values(names).into_iter().find_map(|(_, v)| string_value(v)))
}

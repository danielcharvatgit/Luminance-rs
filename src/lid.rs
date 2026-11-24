//! Laptop lid state: UPower (system bus) on Linux, the IOKit clamshell state
//! on macOS. Not available on Windows, where the lid option is not offered.

#[cfg(target_os = "linux")]
mod imp {
    use gio::prelude::*;

    pub struct Lid {
        proxy: Option<gio::DBusProxy>,
    }

    impl Lid {
        pub fn new() -> Self {
            let proxy = gio::DBusProxy::for_bus_sync(
                gio::BusType::System,
                gio::DBusProxyFlags::NONE,
                None,
                "org.freedesktop.UPower",
                "/org/freedesktop/UPower",
                "org.freedesktop.UPower",
                gio::Cancellable::NONE,
            )
            .ok();
            Self { proxy }
        }

        fn property(&self, name: &str) -> Option<bool> {
            self.proxy.as_ref()?.cached_property(name)?.get()
        }

        pub fn is_closed(&self) -> bool {
            self.property("LidIsPresent").unwrap_or(false) && self.property("LidIsClosed").unwrap_or(false)
        }

        pub fn connect_changed<F: Fn() + 'static>(&self, f: F) {
            if let Some(proxy) = &self.proxy {
                proxy.connect_local("g-properties-changed", false, move |args| {
                    let changed: Option<glib::Variant> = args.get(1).and_then(|v| v.get().ok());
                    if changed.is_some_and(|c| glib::VariantDict::new(Some(&c)).contains("LidIsClosed")) {
                        f();
                    }
                    None
                });
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    pub struct Lid;

    impl Lid {
        pub fn new() -> Self {
            Lid
        }

        pub fn is_closed(&self) -> bool {
            crate::macos::clamshell_closed().unwrap_or(false)
        }

        /// IOKit has no cheap notification for this from a plain process, so
        /// the state is polled (one registry property read every 2 s).
        pub fn connect_changed<F: Fn() + 'static>(&self, f: F) {
            if crate::macos::clamshell_closed().is_none() {
                return; // No lid (desktop Mac).
            }
            let last = Rc::new(Cell::new(self.is_closed()));
            crate::runtime::timeout_add(Duration::from_secs(2), move || {
                let now = crate::macos::clamshell_closed().unwrap_or(false);
                if now != last.replace(now) {
                    f();
                }
                true
            });
        }
    }
}

#[cfg(windows)]
mod imp {
    pub struct Lid;

    impl Lid {
        pub fn new() -> Self {
            Lid
        }

        pub fn is_closed(&self) -> bool {
            false
        }

        pub fn connect_changed<F: Fn() + 'static>(&self, _f: F) {}
    }
}

pub use imp::Lid;

/// Whether this platform can tell the lid state (the menu offers the option).
pub const SUPPORTED: bool = cfg!(any(target_os = "linux", target_os = "macos"));

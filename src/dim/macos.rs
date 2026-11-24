//! macOS: software dimming through CoreGraphics gamma transfer tables.
//!
//! The table in effect before dimming is kept as the base and scaled. macOS
//! itself (Night Shift, True Tone, a display change) may replace the table,
//! so dimmed displays are re-applied every few seconds. Tables set by a
//! process are reset by macOS when it ends, and on shutdown
//! `CGDisplayRestoreColorSyncSettings` restores the ColorSync profiles.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use crate::macos::logic;
use crate::macos::{self as mac};

const REASSERT: Duration = Duration::from_secs(3);

struct Dimmed {
    base: [Vec<f32>; 3],
    factor: f64,
}

pub struct MacDimmer {
    dimmed: RefCell<HashMap<u32, Dimmed>>,
}

fn read_transfer(id: u32) -> [Vec<f32>; 3] {
    // SAFETY: plain query.
    let capacity = unsafe { mac::CGDisplayGammaTableCapacity(id) }.clamp(2, 4096);
    let mut r = vec![0f32; capacity as usize];
    let mut g = r.clone();
    let mut b = r.clone();
    let mut count = 0u32;
    // SAFETY: the three buffers hold `capacity` samples.
    let rc = unsafe {
        mac::CGGetDisplayTransferByTable(id, capacity, r.as_mut_ptr(), g.as_mut_ptr(), b.as_mut_ptr(), &mut count)
    };
    if rc != 0 || count < 2 {
        let identity = logic::identity_transfer(256);
        return [identity.clone(), identity.clone(), identity];
    }
    let n = count as usize;
    r.truncate(n);
    g.truncate(n);
    b.truncate(n);
    [r, g, b]
}

fn write_transfer(id: u32, base: &[Vec<f32>; 3], factor: f64) {
    let [r, g, b] = base.each_ref().map(|t| logic::scale_transfer(t, factor));
    // SAFETY: the tables have the same length.
    let rc = unsafe { mac::CGSetDisplayTransferByTable(id, r.len() as u32, r.as_ptr(), g.as_ptr(), b.as_ptr()) };
    if rc != 0 {
        eprintln!("luminance: CGSetDisplayTransferByTable({id}) failed ({rc})");
    }
}

/// The CoreGraphics id of a "display-<id>" name.
fn display_id(name: &str) -> Option<u32> {
    name.strip_prefix("display-")?.parse().ok()
}

impl MacDimmer {
    pub fn start() -> Rc<Self> {
        let this = Rc::new(Self { dimmed: RefCell::new(HashMap::new()) });
        let weak: Weak<Self> = Rc::downgrade(&this);
        crate::runtime::timeout_add(REASSERT, move || {
            let Some(this) = weak.upgrade() else { return false };
            this.reassert();
            true
        });
        this
    }

    pub fn outputs(&self) -> Vec<String> {
        mac::online_displays().into_iter().map(logic::connector).collect()
    }

    pub fn set(&self, target: &str, factor: f64) {
        let ids: Vec<u32> = match target {
            "*" => mac::online_displays(),
            name => display_id(name).into_iter().collect(),
        };
        for id in ids {
            self.set_one(id, factor);
        }
    }

    fn set_one(&self, id: u32, factor: f64) {
        let mut dimmed = self.dimmed.borrow_mut();
        if factor >= 0.999 {
            if let Some(d) = dimmed.remove(&id) {
                write_transfer(id, &d.base, 1.0);
            }
            if dimmed.is_empty() {
                // Back to exactly what ColorSync wants (also drops our base).
                // SAFETY: plain call.
                unsafe { mac::CGDisplayRestoreColorSyncSettings() };
            }
            return;
        }
        let entry = dimmed.entry(id).or_insert_with(|| Dimmed { base: read_transfer(id), factor: 1.0 });
        entry.factor = factor;
        write_transfer(id, &entry.base, factor);
    }

    fn reassert(&self) {
        let online = mac::online_displays();
        let mut dimmed = self.dimmed.borrow_mut();
        // Unplugged displays are forgotten; their state ends with them.
        dimmed.retain(|id, _| online.contains(id));
        for (id, d) in dimmed.iter() {
            write_transfer(*id, &d.base, d.factor);
        }
    }

    pub fn shutdown(&self) {
        self.dimmed.borrow_mut().clear();
        // SAFETY: plain call.
        unsafe { mac::CGDisplayRestoreColorSyncSettings() };
    }
}

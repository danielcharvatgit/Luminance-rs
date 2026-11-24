//! Platform-independent parts of the macOS backends, kept apart so that they
//! are unit-tested on every platform.

/// Numeric EDID manufacturer id, as `CGDisplayVendorNumber` returns it, of a
/// three-letter PNP id ("DEL" -> 0x10AC).
pub fn eisa_vendor(code: &str) -> Option<u32> {
    let bytes = code.as_bytes();
    if bytes.len() != 3 || !bytes.iter().all(u8::is_ascii_uppercase) {
        return None;
    }
    Some(bytes.iter().fold(0u32, |acc, b| (acc << 5) | u32::from(b - b'A' + 1)))
}

/// A gamma transfer table scaled by `factor` (0..1, 1 = unchanged).
pub fn scale_transfer(base: &[f32], factor: f64) -> Vec<f32> {
    let f = factor.clamp(0.0, 1.0) as f32;
    base.iter().map(|v| (v * f).clamp(0.0, 1.0)).collect()
}

/// A neutral transfer table of `n` samples (0 to 1), used when the current
/// one cannot be read.
pub fn identity_transfer(n: usize) -> Vec<f32> {
    match n {
        0 => Vec::new(),
        1 => vec![1.0],
        _ => (0..n).map(|i| i as f32 / (n - 1) as f32).collect(),
    }
}

/// What CoreGraphics says about an online display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CgDisplay {
    pub id: u32,
    pub vendor: u32,
    pub model: u32,
    pub serial: u32,
}

/// What the IORegistry says about the framebuffer in front of a DDC/CI
/// capable AV service (Apple silicon).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Framebuffer {
    pub vendor: Option<u32>,
    pub product: Option<u32>,
    pub serial: Option<u32>,
    pub name: Option<String>,
}

/// Pairs external displays with AV services: (display index, service index).
/// A pair needs the same vendor and product (and serial, when both report
/// one); if exactly one display and one service are left over, they are
/// paired as well (single external monitor without usable attributes).
pub fn match_displays(displays: &[CgDisplay], services: &[Framebuffer]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let mut used = vec![false; services.len()];
    for (d, disp) in displays.iter().enumerate() {
        let found = services.iter().enumerate().position(|(s, fb)| {
            !used[s]
                && fb.vendor == Some(disp.vendor)
                && fb.product == Some(disp.model)
                && match fb.serial {
                    Some(serial) if serial != 0 && disp.serial != 0 => serial == disp.serial,
                    _ => true,
                }
        });
        if let Some(s) = found {
            used[s] = true;
            pairs.push((d, s));
        }
    }
    let free_displays: Vec<usize> = (0..displays.len()).filter(|d| !pairs.iter().any(|p| p.0 == *d)).collect();
    let free_services: Vec<usize> = (0..services.len()).filter(|s| !used[*s]).collect();
    if let ([d], [s]) = (free_displays.as_slice(), free_services.as_slice()) {
        pairs.push((*d, *s));
    }
    pairs.sort_unstable();
    pairs
}

/// Connector-like name of a display, used to address it in the dimmer and
/// the command line.
pub fn connector(id: u32) -> String {
    format!("display-{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eisa_ids() {
        assert_eq!(eisa_vendor("DEL"), Some(0x10AC));
        assert_eq!(eisa_vendor("SAM"), Some(0x4C2D));
        assert_eq!(eisa_vendor("APP"), Some(0x0610));
        assert_eq!(eisa_vendor("del"), None);
        assert_eq!(eisa_vendor("DELL"), None);
        assert_eq!(eisa_vendor(""), None);
    }

    #[test]
    fn transfer_tables() {
        assert_eq!(scale_transfer(&[0.0, 0.5, 1.0], 0.5), vec![0.0, 0.25, 0.5]);
        assert_eq!(scale_transfer(&[0.2, 1.0], 1.0), vec![0.2, 1.0]);
        assert_eq!(scale_transfer(&[1.0], 7.0), vec![1.0], "factor clamped");
        assert_eq!(scale_transfer(&[1.0], -1.0), vec![0.0]);
        assert_eq!(identity_transfer(3), vec![0.0, 0.5, 1.0]);
        assert_eq!(identity_transfer(1), vec![1.0]);
        assert!(identity_transfer(0).is_empty());
    }

    fn disp(id: u32, vendor: u32, model: u32, serial: u32) -> CgDisplay {
        CgDisplay { id, vendor, model, serial }
    }

    fn fb(vendor: u32, product: u32, serial: u32) -> Framebuffer {
        Framebuffer { vendor: Some(vendor), product: Some(product), serial: Some(serial), name: None }
    }

    #[test]
    fn matches_by_attributes() {
        // Two identical monitors told apart by serial, listed in the other order.
        let displays = [disp(2, 0x10AC, 0xA0C4, 111), disp(3, 0x10AC, 0xA0C4, 222)];
        let services = [fb(0x10AC, 0xA0C4, 222), fb(0x10AC, 0xA0C4, 111)];
        assert_eq!(match_displays(&displays, &services), vec![(0, 1), (1, 0)]);
        // No serials: first come, first served, each service once.
        let services = [fb(0x10AC, 0xA0C4, 0), fb(0x10AC, 0xA0C4, 0)];
        assert_eq!(match_displays(&displays, &services), vec![(0, 0), (1, 1)]);
    }

    #[test]
    fn single_leftover_pair_and_no_false_matches() {
        let displays = [disp(5, 1, 2, 0)];
        assert_eq!(match_displays(&displays, &[Framebuffer::default()]), vec![(0, 0)]);
        // Two unknowns cannot be told apart: no guess.
        let displays = [disp(5, 1, 2, 0), disp(6, 3, 4, 0)];
        assert!(match_displays(&displays, &[Framebuffer::default(), Framebuffer::default()]).is_empty());
        assert!(match_displays(&displays, &[]).is_empty());
        assert!(match_displays(&[], &[fb(1, 2, 0)]).is_empty());
    }

    #[test]
    fn leftovers_are_paired_after_attribute_matches() {
        // One monitor known by its attributes, one that reports nothing usable.
        let displays = [disp(2, 0x10AC, 0xA0C4, 0), disp(3, 7, 8, 0)];
        let services = [fb(0x10AC, 0xA0C4, 0), Framebuffer::default()];
        assert_eq!(match_displays(&displays, &services), vec![(0, 0), (1, 1)]);
        // Same, listed the other way round.
        let displays = [disp(3, 7, 8, 0), disp(2, 0x10AC, 0xA0C4, 0)];
        assert_eq!(match_displays(&displays, &services), vec![(0, 1), (1, 0)]);
    }

    #[test]
    fn connector_names() {
        assert_eq!(connector(1), "display-1");
    }
}

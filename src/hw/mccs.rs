//! DDC/CI (VESA MCCS) message format, shared by the Linux i2c-dev and the
//! macOS IOAVService transports. Only the two continuous VCP features
//! Luminance needs are used: brightness (0x10) and contrast (0x12).

use std::io;

pub const VCP_BRIGHTNESS: u8 = 0x10;
pub const VCP_CONTRAST: u8 = 0x12;

/// 7-bit I2C address of DDC/CI.
pub const DDC_CI_ADDR: u8 = 0x37;
/// 8-bit write address of the display (0x37 << 1), used as checksum seed.
const DISPLAY_ADDR_W: u8 = 0x6E;
/// Virtual host address used as checksum seed for replies.
const HOST_ADDR_R: u8 = 0x50;
/// Source address byte sent by the host (also the "data address" of the
/// macOS IOAVService I2C calls).
pub const HOST_ADDR_SRC: u8 = 0x51;

/// Length of a "VCP feature reply": src, len, 0x02, result, code, type,
/// max_hi, max_lo, cur_hi, cur_lo, checksum.
pub const VCP_REPLY_LEN: usize = 11;

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

/// A complete host-to-display message: source byte, length, payload, checksum.
pub fn message(payload: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(payload.len() + 3);
    buf.push(HOST_ADDR_SRC);
    buf.push(0x80 | payload.len() as u8);
    buf.extend_from_slice(payload);
    let checksum = buf.iter().fold(DISPLAY_ADDR_W, |acc, b| acc ^ b);
    buf.push(checksum);
    buf
}

/// "Get VCP feature" request.
pub fn get_vcp_request(code: u8) -> Vec<u8> {
    message(&[0x01, code])
}

/// "Set VCP feature" request.
pub fn set_vcp_request(code: u8, value: u16) -> Vec<u8> {
    let [hi, lo] = value.to_be_bytes();
    message(&[0x03, code, hi, lo])
}

/// Parses a "VCP feature reply" into `(current, maximum)`.
pub fn parse_vcp_reply(reply: &[u8; VCP_REPLY_LEN], code: u8) -> io::Result<(u16, u16)> {
    if reply[1] & 0x7F == 0 {
        return Err(invalid("display returned a null message"));
    }
    let checksum = reply[..10].iter().fold(HOST_ADDR_R, |acc, b| acc ^ b);
    if checksum != reply[10] {
        return Err(invalid("bad DDC/CI checksum"));
    }
    if reply[2] != 0x02 || reply[4] != code {
        return Err(invalid("unexpected DDC/CI reply"));
    }
    if reply[3] != 0 {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "VCP feature not supported"));
    }
    let max = u16::from_be_bytes([reply[6], reply[7]]);
    let current = u16::from_be_bytes([reply[8], reply[9]]);
    if max == 0 {
        return Err(invalid("VCP feature reports zero maximum"));
    }
    Ok((current, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reply as a display sends it, with a correct checksum.
    fn reply(code: u8, result: u8, max: u16, cur: u16) -> [u8; VCP_REPLY_LEN] {
        let [mh, ml] = max.to_be_bytes();
        let [ch, cl] = cur.to_be_bytes();
        let mut r = [0x6E, 0x88, 0x02, result, code, 0x00, mh, ml, ch, cl, 0];
        r[10] = r[..10].iter().fold(0x50, |a, b| a ^ b);
        r
    }

    #[test]
    fn requests_match_the_mccs_examples() {
        // Get brightness, as in the DDC/CI standard and ddcutil traces.
        assert_eq!(get_vcp_request(VCP_BRIGHTNESS), vec![0x51, 0x82, 0x01, 0x10, 0xAC]);
        // Set brightness to 50 (0x0032).
        assert_eq!(set_vcp_request(VCP_BRIGHTNESS, 50), vec![0x51, 0x84, 0x03, 0x10, 0x00, 0x32, 0x9A]);
        for msg in [get_vcp_request(VCP_CONTRAST), set_vcp_request(VCP_CONTRAST, 0xABCD)] {
            // Checksum: XOR of 0x6E and every byte before it.
            let last = *msg.last().unwrap();
            assert_eq!(msg[..msg.len() - 1].iter().fold(0x6E, |a, b| a ^ b), last);
            assert_eq!(msg[1] & 0x7F, (msg.len() - 3) as u8, "length byte");
        }
    }

    #[test]
    fn parses_replies() {
        assert_eq!(parse_vcp_reply(&reply(0x10, 0, 100, 42), 0x10).unwrap(), (42, 100));
        assert_eq!(parse_vcp_reply(&reply(0x12, 0, 0x1234, 0x0102), 0x12).unwrap(), (0x0102, 0x1234));
        assert_eq!(parse_vcp_reply(&reply(0x10, 1, 100, 42), 0x10).unwrap_err().kind(), io::ErrorKind::Unsupported);
        assert!(parse_vcp_reply(&reply(0x12, 0, 100, 42), 0x10).is_err(), "other feature");
        assert!(parse_vcp_reply(&reply(0x10, 0, 0, 0), 0x10).is_err(), "zero maximum");
        let mut bad = reply(0x10, 0, 100, 42);
        bad[8] ^= 1;
        assert!(parse_vcp_reply(&bad, 0x10).is_err(), "checksum");
        let mut null = reply(0x10, 0, 100, 42);
        null[1] = 0x80;
        assert!(parse_vcp_reply(&null, 0x10).is_err(), "null message");
    }
}

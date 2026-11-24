//! DDC/CI over Linux i2c-dev (the messages themselves are in [`super::mccs`]).
//!
//! Talking to /dev/i2c-N directly avoids a libddcutil dependency, which keeps
//! the Flatpak small and self contained.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::thread::sleep;
use std::time::Duration;

pub use super::mccs::{VCP_BRIGHTNESS, VCP_CONTRAST};
use super::mccs::{self, VCP_REPLY_LEN};

const I2C_SLAVE: libc::c_ulong = 0x0703;
const DDC_CI_ADDR: libc::c_ulong = mccs::DDC_CI_ADDR as libc::c_ulong;
const EDID_ADDR: libc::c_ulong = 0x50;

const REPLY_DELAY: Duration = Duration::from_millis(40);
const WRITE_DELAY: Duration = Duration::from_millis(50);
const RETRIES: usize = 3;

pub struct Ddc {
    file: File,
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn open_bus(bus: u32, addr: libc::c_ulong) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(format!("/dev/i2c-{bus}"))?;
    // SAFETY: I2C_SLAVE takes the 7-bit address as an integer argument.
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), I2C_SLAVE as _, addr) };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

impl Ddc {
    pub fn open(bus: u32) -> io::Result<Self> {
        Ok(Self { file: open_bus(bus, DDC_CI_ADDR)? })
    }

    fn try_get_vcp(&mut self, code: u8) -> io::Result<(u16, u16)> {
        self.file.write_all(&mccs::get_vcp_request(code))?;
        sleep(REPLY_DELAY);
        let mut reply = [0u8; VCP_REPLY_LEN];
        self.file.read_exact(&mut reply)?;
        mccs::parse_vcp_reply(&reply, code)
    }

    /// Returns `(current, maximum)` of a continuous VCP feature.
    pub fn get_vcp(&mut self, code: u8) -> io::Result<(u16, u16)> {
        let mut last_err = invalid("no attempt");
        for _ in 0..RETRIES {
            match self.try_get_vcp(code) {
                Ok(value) => return Ok(value),
                Err(e) if e.kind() == io::ErrorKind::Unsupported => return Err(e),
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Err(e),
                Err(e) => last_err = e,
            }
            sleep(WRITE_DELAY);
        }
        Err(last_err)
    }

    pub fn set_vcp(&mut self, code: u8, value: u16) -> io::Result<()> {
        let result = self.file.write_all(&mccs::set_vcp_request(code, value));
        sleep(WRITE_DELAY);
        result
    }
}

/// Reads the 128 byte base EDID block of a display over its DDC bus.
pub fn read_edid(bus: u32) -> io::Result<Vec<u8>> {
    let mut file = open_bus(bus, EDID_ADDR)?;
    file.write_all(&[0])?;
    let mut edid = vec![0u8; 128];
    file.read_exact(&mut edid)?;
    if edid[..8] != [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00] {
        return Err(invalid("no EDID header"));
    }
    Ok(edid)
}

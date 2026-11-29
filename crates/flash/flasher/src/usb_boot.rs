//! The boot ROM's USB boot for the next boot only: the firmware's set-reboot-order property (tag `0x0003808b`, value
//! 3 = RPIBOOT), sent through the property mailbox on `/dev/vcio`, as `vcmailbox 0x0003808b 4 4 0x3` sends it. The
//! board's stored boot order is not changed; the boot after this one is the usual one again.
//!
//! The message is one 28-byte buffer: size, request code 0, the tag, the value's size (4), a request code 0, the
//! value and the end tag 0. The firmware answers in place with `0x80000000` in the code word on success. The ioctl is
//! `_IOWR(100, 0, char *)` (the kernel's `IOCTL_MBOX_PROPERTY`).

use std::fs::OpenOptions;
use std::io;
use std::os::fd::AsRawFd;

const TAG_SET_REBOOT_ORDER: u32 = 0x0003_808b;
const REBOOT_ORDER_USB_BOOT: u32 = 0x3;
const RESPONSE_OK: u32 = 0x8000_0000;

nix::ioctl_readwrite_bad!(
    mbox_property,
    nix::request_code_readwrite!(100, 0, std::mem::size_of::<*mut u8>()),
    [u32; 7]
);

/// The message the mailbox takes for `value` under `tag`.
#[must_use]
pub fn message(tag: u32, value: u32) -> [u32; 7] {
    [28, 0, tag, 4, 0, value, 0]
}

/// Whether the firmware's answer says it took the request.
#[must_use]
pub fn accepted(answer: &[u32; 7]) -> bool {
    answer[1] == RESPONSE_OK && answer[2] == TAG_SET_REBOOT_ORDER && answer[4] & RESPONSE_OK != 0
}

/// Arms USB boot for the next boot.
pub fn arm() -> io::Result<()> {
    let vcio = OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/vcio")?;
    let mut buffer = message(TAG_SET_REBOOT_ORDER, REBOOT_ORDER_USB_BOOT);
    // SAFETY: the buffer is the 28-byte property message the ioctl reads and writes in place, and it lives for
    // the whole call.
    unsafe { mbox_property(vcio.as_raw_fd(), &raw mut buffer) }.map_err(io::Error::from)?;
    if accepted(&buffer) {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the firmware did not take the reboot order: {buffer:08x?}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_is_vcmailbox_s() {
        // `vcmailbox 0x0003808b 4 4 0x3` sends these words.
        assert_eq!(message(0x0003_808b, 3), [28, 0, 0x0003_808b, 4, 0, 3, 0]);
        let mut answer = message(0x0003_808b, 3);
        assert!(!accepted(&answer));
        answer[1] = 0x8000_0000;
        answer[4] = 0x8000_0004;
        assert!(accepted(&answer));
    }
}

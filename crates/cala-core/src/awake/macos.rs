use super::KeepAwake;
use core_foundation::{
    base::TCFType,
    string::{CFString, CFStringRef},
};
use std::{
    io,
    os::fd::{AsRawFd, RawFd},
};
use tokio::io::unix::AsyncFd;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(
        kind: CFStringRef,
        level: u32,
        name: CFStringRef,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
    fn IOPSGetTimeRemainingEstimate() -> f64;
    fn notify_register_file_descriptor(
        name: *const libc::c_char,
        fd: *mut i32,
        flags: i32,
        token: *mut i32,
    ) -> u32;
    fn notify_cancel(token: i32) -> u32;
}

pub(super) struct Assertion(u32);

impl Assertion {
    pub(super) fn acquire() -> Option<Self> {
        let kind = CFString::new("PreventUserIdleSystemSleep");
        let name = CFString::new("Cala");
        let mut id = 0;
        // kIOPMAssertionLevelOn. This assertion leaves display sleep and manual sleep alone.
        let result = unsafe {
            IOPMAssertionCreateWithName(
                kind.as_concrete_TypeRef(),
                255,
                name.as_concrete_TypeRef(),
                &mut id,
            )
        };
        if result != 0 {
            eprintln!("Cala could not prevent idle sleep: {result:#x}");
            return None;
        }
        Some(Self(id))
    }
}

impl Drop for Assertion {
    fn drop(&mut self) {
        unsafe {
            IOPMAssertionRelease(self.0);
        }
    }
}

pub(super) fn plugged_in() -> bool {
    // kIOPSTimeRemainingUnlimited also covers desktops without a battery.
    unsafe { IOPSGetTimeRemainingEstimate() == -2.0 }
}

// notify_cancel owns and closes the descriptor, including on runtime shutdown.
struct PowerSource {
    fd: RawFd,
    token: i32,
}

impl AsRawFd for PowerSource {
    fn as_raw_fd(&self) -> RawFd {
        self.fd
    }
}

impl Drop for PowerSource {
    fn drop(&mut self) {
        unsafe {
            notify_cancel(self.token);
        }
    }
}

impl PowerSource {
    fn subscribe() -> io::Result<AsyncFd<Self>> {
        let (mut fd, mut token) = (-1, 0);
        // kIOPSNotifyPowerSource only fires on supply changes, not battery percentage updates.
        let status = unsafe {
            notify_register_file_descriptor(
                c"com.apple.system.powersources.source".as_ptr(),
                &mut fd,
                0,
                &mut token,
            )
        };
        if status != 0 {
            return Err(io::Error::other(format!(
                "notify registration failed: {status}"
            )));
        }
        let source = Self { fd, token };
        if unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) } == -1 {
            return Err(io::Error::last_os_error());
        }
        // The registration owns this fd until PowerSource::drop cancels its token.
        unsafe { AsyncFd::register_with_interest(source, tokio::io::Interest::READABLE) }
            .map_err(Into::into)
    }
}

pub(crate) async fn watch(power: &KeepAwake) -> io::Result<()> {
    let source = PowerSource::subscribe()?;
    loop {
        {
            let mut state = power.0.lock().unwrap();
            state.plugged_in = plugged_in();
            state.update();
        }
        source
            .async_io(tokio::io::Interest::READABLE, |fd| {
                let mut token = [0u8; 4];
                let n =
                    unsafe { libc::read(fd.as_raw_fd(), token.as_mut_ptr().cast(), token.len()) };
                match n {
                    -1 => Err(io::Error::last_os_error()),
                    0 => Err(io::ErrorKind::UnexpectedEof.into()),
                    _ => Ok(()),
                }
            })
            .await?;
    }
}

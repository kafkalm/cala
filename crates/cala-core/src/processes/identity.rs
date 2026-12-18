//! Bind every signal to a process instance. A numeric PID is never a fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Identity {
    pub parent: u32,
    pub born: u64,
    #[cfg(target_os = "macos")]
    token: [u32; 8],
    #[cfg(target_os = "linux")]
    executable: (u64, u64),
}

pub(super) use platform::{inspect, Target};

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use std::{io, mem::size_of};

    // Darwin's TASK_AUDIT_TOKEN includes the PID version. The kernel checks
    // that version again when delivering the signal, even after PID reuse.
    unsafe extern "C" {
        fn task_name_for_pid(task: u32, pid: i32, port: *mut u32) -> i32;
        fn mach_port_deallocate(task: u32, port: u32) -> i32;
        fn proc_signal_with_audittoken(token: *mut [u32; 8], signal: i32) -> i32;
    }

    pub fn inspect(pid: u32) -> Option<Identity> {
        let mut port = 0;
        let mut token = [0; 8];
        let mut count = 8;
        // SAFETY: task_info writes at most eight natural_t words and the
        // returned task-name send right is released on every path.
        unsafe {
            #[allow(deprecated)] // libc recommends a separate Mach crate for this one call.
            let task = libc::mach_task_self();
            if task_name_for_pid(task, pid as i32, &mut port) != 0 {
                return None;
            }
            let result = libc::task_info(port, 15, token.as_mut_ptr().cast(), &mut count);
            mach_port_deallocate(task, port);
            if result != 0 || count != 8 || token[5] != pid {
                return None;
            }
            let mut info: libc::proc_bsdinfo = std::mem::zeroed();
            let size = size_of::<libc::proc_bsdinfo>() as i32;
            if libc::proc_pidinfo(
                pid as i32,
                libc::PROC_PIDTBSDINFO,
                0,
                (&raw mut info).cast(),
                size,
            ) != size
                || info.pbi_uid != libc::geteuid()
                || info.pbi_status == 5
            {
                return None;
            }
            Some(Identity {
                parent: info.pbi_ppid,
                born: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
                token,
            })
        }
    }

    pub struct Target([u32; 8]);
    impl Target {
        pub fn bind(pid: u32, expected: Identity) -> Option<Self> {
            (inspect(pid)? == expected).then_some(Self(expected.token))
        }
        pub fn signal(mut self, force: bool) -> io::Result<()> {
            let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
            // SAFETY: this is the unmodified audit token returned by task_info.
            let error = unsafe { proc_signal_with_audittoken(&mut self.0, sig) };
            match error {
                0 | libc::ESRCH => Ok(()),
                code => Err(io::Error::from_raw_os_error(code)),
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::{
        fs, io,
        os::{
            fd::{AsRawFd, FromRawFd, OwnedFd},
            unix::fs::MetadataExt,
        },
    };

    pub fn inspect(pid: u32) -> Option<Identity> {
        let proc = std::path::PathBuf::from(format!("/proc/{pid}"));
        // SAFETY: geteuid has no arguments or preconditions.
        if fs::metadata(&proc).ok()?.uid() != unsafe { libc::geteuid() } {
            return None;
        }
        let stat = fs::read_to_string(proc.join("stat")).ok()?;
        // comm may contain spaces and closing parentheses. Field 22 is
        // starttime in ticks since boot, independent of wall-clock changes.
        let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
        if fields.next()? == "Z" {
            return None;
        }
        let parent = fields.next()?.parse().ok()?;
        let born = fields.nth(17)?.parse().ok()?;
        let exe = fs::metadata(proc.join("exe")).ok()?;
        Some(Identity {
            parent,
            born,
            executable: (exe.dev(), exe.ino()),
        })
    }

    pub struct Target(OwnedFd);
    impl Target {
        pub fn bind(pid: u32, expected: Identity) -> Option<Self> {
            // SAFETY: the successful syscall returns a new owned descriptor.
            let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
            if fd < 0 {
                return None;
            }
            let handle = Self(unsafe { OwnedFd::from_raw_fd(fd as i32) });
            (inspect(pid)? == expected).then_some(handle)
        }
        pub fn signal(self, force: bool) -> io::Result<()> {
            let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
            // SAFETY: this pidfd remains owned until the syscall returns.
            let sent = unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    self.0.as_raw_fd(),
                    sig,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            };
            if sent == 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::ESRCH) {
                Ok(())
            } else {
                Err(error)
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod platform {
    use super::*;
    pub fn inspect(_: u32) -> Option<Identity> {
        None
    }
    pub struct Target;
    impl Target {
        pub fn bind(_: u32, _: Identity) -> Option<Self> {
            None
        }
        pub fn signal(self, _: bool) -> std::io::Result<()> {
            Err(std::io::ErrorKind::Unsupported.into())
        }
    }
}

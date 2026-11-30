use std::io;
use std::process::{Child, ExitStatus};

pub(super) struct ChildUsage {
    pub(super) status: ExitStatus,
    pub(super) peak_memory_bytes: Option<u64>,
}

pub(super) fn wait(child: &mut Child) -> io::Result<ChildUsage> {
    imp::wait(child)
}

#[cfg(target_os = "linux")]
mod imp {
    use std::io;
    use std::os::raw::{c_int, c_long};
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Child, ExitStatus};

    use super::ChildUsage;

    #[repr(C)]
    struct Timeval {
        seconds: c_long,
        microseconds: c_long,
    }

    #[repr(C)]
    struct Rusage {
        user_time: Timeval,
        system_time: Timeval,
        max_rss: c_long,
        shared_memory: c_long,
        data_memory: c_long,
        stack_memory: c_long,
        minor_faults: c_long,
        major_faults: c_long,
        swaps: c_long,
        block_inputs: c_long,
        block_outputs: c_long,
        messages_sent: c_long,
        messages_received: c_long,
        signals: c_long,
        voluntary_switches: c_long,
        involuntary_switches: c_long,
    }

    unsafe extern "C" {
        fn wait4(pid: c_int, status: *mut c_int, options: c_int, usage: *mut Rusage) -> c_int;
    }

    pub(super) fn wait(child: &mut Child) -> io::Result<ChildUsage> {
        let mut status = 0;
        let mut usage = std::mem::MaybeUninit::<Rusage>::zeroed();
        loop {
            // SAFETY: the child is alive and not reaped, and wait4 writes
            // both the status and the rusage through valid pointers.
            let result = unsafe { wait4(child.id() as c_int, &mut status, 0, usage.as_mut_ptr()) };
            if result >= 0 {
                break;
            }
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::Interrupted {
                return Err(error);
            }
        }

        let usage = unsafe { usage.assume_init() };
        Ok(ChildUsage {
            status: ExitStatus::from_raw(status),
            peak_memory_bytes: rss_bytes(usage.max_rss),
        })
    }

    fn rss_bytes(max_rss: c_long) -> Option<u64> {
        // Linux reports KiB; macOS reports bytes, but this path is Linux only.
        u64::try_from(max_rss)
            .ok()
            .and_then(|kib| kib.checked_mul(1024))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::process::Command;

        #[test]
        fn wait_reports_a_successful_status_and_peak_memory() {
            let mut child = Command::new("true").spawn().expect("spawn");
            let usage = wait(&mut child).expect("wait");

            assert!(usage.status.success());
            assert!(usage.peak_memory_bytes.is_some());
        }

        #[test]
        fn wait_reports_the_exit_code() {
            let mut child = Command::new("sh")
                .args(["-c", "exit 7"])
                .spawn()
                .expect("spawn");
            let usage = wait(&mut child).expect("wait");

            assert_eq!(usage.status.code(), Some(7));
        }

        #[test]
        fn rss_bytes_converts_kibibytes() {
            assert_eq!(rss_bytes(1024), Some(1024 * 1024));
        }

        #[test]
        fn rss_bytes_rejects_negative_values() {
            assert_eq!(rss_bytes(-1), None);
        }

        #[test]
        fn rss_bytes_rejects_overflow() {
            assert_eq!(rss_bytes(c_long::MAX), None);
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use std::io;
    use std::process::Child;

    use super::ChildUsage;

    pub(super) fn wait(child: &mut Child) -> io::Result<ChildUsage> {
        child.wait().map(|status| ChildUsage {
            status,
            peak_memory_bytes: None,
        })
    }
}

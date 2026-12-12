//! The peak memory of this process, read from the operating system without extra dependencies (SPEC-037 D3).

/// The most memory this process has held resident so far, in bytes: the peak working set on Windows, `VmHWM` on Linux.
/// `None` where it cannot be read.
#[must_use]
pub fn peak_bytes() -> Option<u64> {
    imp::peak_bytes()
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    /// `PROCESS_MEMORY_COUNTERS` (`psapi.h`).
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    pub(super) fn peak_bytes() -> Option<u64> {
        let mut counters = ProcessMemoryCounters::default();
        let size = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        counters.cb = size;
        // SAFETY: `GetCurrentProcess` returns a pseudo handle that needs no closing; the counters are a live, writable
        // `PROCESS_MEMORY_COUNTERS` whose size is passed alongside.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &raw mut counters, size) };
        (ok != 0).then_some(counters.peak_working_set_size as u64)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub(super) fn peak_bytes() -> Option<u64> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        super::vm_hwm_bytes(&status)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub(super) fn peak_bytes() -> Option<u64> {
        None
    }
}

/// `VmHWM` of a `/proc/<pid>/status` text, in bytes.
#[cfg_attr(not(any(test, target_os = "linux")), allow(dead_code))]
fn vm_hwm_bytes(status: &str) -> Option<u64> {
    let line = status.lines().find(|line| line.starts_with("VmHWM:"))?;
    let kilobytes: u64 = line
        .trim_start_matches("VmHWM:")
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    kilobytes.checked_mul(1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vm_hwm() {
        let status = "Name:\trustibites\nVmPeak:\t  999 kB\nVmHWM:\t   2048 kB\nVmRSS:\t 1024 kB\n";
        assert_eq!(vm_hwm_bytes(status), Some(2048 * 1024));
        assert_eq!(vm_hwm_bytes("VmRSS: 1 kB\n"), None);
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn peak_grows_with_what_the_process_holds() {
        let before = peak_bytes().expect("the peak is readable here");
        assert!(before > 0);
        // Touch 64 MB so it is resident, not only reserved.
        let block = vec![1_u8; 64 << 20];
        let after = peak_bytes().expect("the peak is readable here");
        assert!(block.iter().step_by(4096).all(|&byte| byte == 1));
        assert!(after >= before + (32 << 20), "{before} -> {after}");
    }
}

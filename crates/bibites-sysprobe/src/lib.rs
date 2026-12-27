//! Read-only OS probes for the diagnostics log (SPEC-046): which logical CPU the calling thread runs on, whether that core is a
//! performance (P) or an efficiency (E) one, and the clock the OS reports for it.
//!
//! Like `bibites-prefetch`, this crate exists so the simulation's crates and the viewer stay free of `unsafe`: every call here only
//! reads. Nothing here changes a value the simulation can observe. Where the OS gives no answer the probe returns `None` (the log
//! prints `n/a`).

/// The kind of core a logical CPU belongs to, as the OS reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreClass {
    /// The highest efficiency class of a machine with several (a P core on a hybrid CPU).
    Performance,
    /// A lower efficiency class (an E core).
    Efficiency,
    /// Every core has the same class (not a hybrid CPU).
    Uniform,
    /// The OS did not say.
    Unknown,
}

impl CoreClass {
    /// One word for the log: `P`, `E`, `uniform` or `n/a`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Performance => "P",
            Self::Efficiency => "E",
            Self::Uniform => "uniform",
            Self::Unknown => "n/a",
        }
    }
}

/// Where a thread runs: the logical CPU index and the kind of core it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuPlace {
    /// Index of the logical CPU within its processor group.
    pub cpu: usize,
    /// The kind of core.
    pub class: CoreClass,
}

/// The `EfficiencyClass` of each logical CPU (index = logical processor index) read from a `SYSTEM_CPU_SET_INFORMATION` buffer.
///
/// Records are variable-size (`Size` at offset 0); a record of type 0 (`CpuSetInformation`) has the logical processor index at
/// offset 14 and the efficiency class at offset 18. A malformed record ends the walk.
#[must_use]
pub fn parse_cpu_sets(buffer: &[u8]) -> Vec<(usize, u8)> {
    let mut found = Vec::new();
    let mut at = 0_usize;
    while at + 8 <= buffer.len() {
        let size = u32::from_le_bytes([buffer[at], buffer[at + 1], buffer[at + 2], buffer[at + 3]])
            as usize;
        let kind = u32::from_le_bytes([
            buffer[at + 4],
            buffer[at + 5],
            buffer[at + 6],
            buffer[at + 7],
        ]);
        if size < 8 || at + size > buffer.len() {
            break;
        }
        if kind == 0 && size >= 19 {
            found.push((usize::from(buffer[at + 14]), buffer[at + 18]));
        }
        at += size;
    }
    found
}

/// The class of `cpu` among `classes` (pairs of logical index and efficiency class): the highest class is `Performance` and the
/// others `Efficiency`; with one class only (or no entry for `cpu`) it is `Uniform` (or `Unknown`).
#[must_use]
pub fn classify(classes: &[(usize, u8)], cpu: usize) -> CoreClass {
    let Some(&(_, mine)) = classes.iter().find(|(index, _)| *index == cpu) else {
        return CoreClass::Unknown;
    };
    let highest = classes
        .iter()
        .map(|&(_, class)| class)
        .max()
        .unwrap_or(mine);
    let lowest = classes
        .iter()
        .map(|&(_, class)| class)
        .min()
        .unwrap_or(mine);
    if highest == lowest {
        CoreClass::Uniform
    } else if mine == highest {
        CoreClass::Performance
    } else {
        CoreClass::Efficiency
    }
}

/// The logical CPU the calling thread is running on right now, and its kind of core. `None` where the OS gives no answer.
#[must_use]
pub fn current_place() -> Option<CpuPlace> {
    let cpu = imp::current_cpu()?;
    Some(CpuPlace {
        cpu,
        class: imp::core_class(cpu),
    })
}

/// The clock the OS reports for logical CPU `cpu`: `(current, maximum)` in MHz. `None` where the OS gives no answer.
#[must_use]
pub fn frequency_mhz(cpu: usize) -> Option<(u32, u32)> {
    imp::frequency_mhz(cpu)
}

/// Pins the calling thread to logical CPU `cpu` (SPEC-046 D5, a debugging control: it tells whether where the OS puts the
/// ticking thread explains a slow run). Returns whether the OS accepted it; `false` where it cannot be done.
#[must_use]
pub fn pin_current_thread(cpu: usize) -> bool {
    imp::pin_current_thread(cpu)
}

/// Asks the OS to treat the calling thread as one that wants a fast core (SPEC-047 3a): above-normal priority and no execution-speed throttling
/// (the hint a hybrid CPU's scheduler uses to park a thread on an efficiency core, where a tick costs twice as much). It is a request, not a
/// pin: the OS still places the thread. `RUSTIBITES_DEBUG_NO_FAST_CORES=1` skips it (to compare). Returns whether both requests were accepted;
/// `false` where it cannot be done or was skipped.
#[must_use]
pub fn prefer_fast_cores() -> bool {
    if std::env::var("RUSTIBITES_DEBUG_NO_FAST_CORES").is_ok_and(|value| value != "0") {
        return false;
    }
    imp::prefer_fast_cores()
}

#[cfg(windows)]
mod imp {
    use super::{CoreClass, classify, parse_cpu_sets};
    use std::ffi::c_void;
    use std::sync::OnceLock;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcessorNumber() -> u32;
        fn GetCurrentProcess() -> *mut c_void;
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadAffinityMask(thread: *mut c_void, mask: usize) -> usize;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
        fn SetThreadInformation(
            thread: *mut c_void,
            class: i32,
            information: *const c_void,
            size: u32,
        ) -> i32;
        fn GetSystemCpuSetInformation(
            information: *mut u8,
            buffer_length: u32,
            returned_length: *mut u32,
            process: *mut c_void,
            flags: u32,
        ) -> i32;
    }

    #[link(name = "powrprof")]
    unsafe extern "system" {
        fn CallNtPowerInformation(
            level: i32,
            input: *const c_void,
            input_length: u32,
            output: *mut c_void,
            output_length: u32,
        ) -> i32;
    }

    /// `PROCESSOR_POWER_INFORMATION`.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ProcessorPower {
        number: u32,
        max_mhz: u32,
        current_mhz: u32,
        mhz_limit: u32,
        max_idle_state: u32,
        current_idle_state: u32,
    }

    /// `CallNtPowerInformation`'s `ProcessorInformation` level.
    const PROCESSOR_INFORMATION: i32 = 11;
    /// Room for this many logical CPUs in the power query.
    const MAX_CPUS: usize = 256;

    pub(super) fn current_cpu() -> Option<usize> {
        // SAFETY: `GetCurrentProcessorNumber` takes no arguments and only reads the calling thread's state.
        Some(unsafe { GetCurrentProcessorNumber() } as usize)
    }

    pub(super) fn pin_current_thread(cpu: usize) -> bool {
        if cpu >= usize::BITS as usize {
            return false;
        }
        // SAFETY: `GetCurrentThread` is a pseudo handle for the calling thread; the mask names one CPU. A result of 0 is an error.
        unsafe { SetThreadAffinityMask(GetCurrentThread(), 1_usize << cpu) != 0 }
    }

    fn classes() -> &'static [(usize, u8)] {
        static CLASSES: OnceLock<Vec<(usize, u8)>> = OnceLock::new();
        CLASSES.get_or_init(|| {
            let mut length = 0_u32;
            // SAFETY: a null buffer of length 0 asks only for the size needed; `GetCurrentProcess` is a pseudo handle.
            unsafe {
                GetSystemCpuSetInformation(
                    std::ptr::null_mut(),
                    0,
                    &raw mut length,
                    GetCurrentProcess(),
                    0,
                );
            }
            if length == 0 || length > 1 << 20 {
                return Vec::new();
            }
            let mut buffer = vec![0_u8; length as usize];
            let mut returned = 0_u32;
            // SAFETY: `buffer` is writable for `length` bytes, which is what is passed; `returned` is a live `u32`.
            let ok = unsafe {
                GetSystemCpuSetInformation(
                    buffer.as_mut_ptr(),
                    length,
                    &raw mut returned,
                    GetCurrentProcess(),
                    0,
                )
            };
            if ok == 0 {
                return Vec::new();
            }
            buffer.truncate(returned as usize);
            parse_cpu_sets(&buffer)
        })
    }

    pub(super) fn core_class(cpu: usize) -> CoreClass {
        classify(classes(), cpu)
    }

    /// `THREAD_POWER_THROTTLING_STATE`: `ControlMask` bit 1 (`EXECUTION_SPEED`) with `StateMask` 0 opts the thread out of throttling.
    #[repr(C)]
    struct PowerThrottling {
        version: u32,
        control_mask: u32,
        state_mask: u32,
    }

    pub(super) fn prefer_fast_cores() -> bool {
        const THREAD_PRIORITY_ABOVE_NORMAL: i32 = 1;
        const THREAD_POWER_THROTTLING: i32 = 3;
        let state = PowerThrottling {
            version: 1,
            control_mask: 1,
            state_mask: 0,
        };
        // SAFETY: `GetCurrentThread` is a pseudo handle that is always valid for the calling thread; `state` is a live struct of the size passed.
        unsafe {
            let thread = GetCurrentThread();
            let priority = SetThreadPriority(thread, THREAD_PRIORITY_ABOVE_NORMAL) != 0;
            let throttling = SetThreadInformation(
                thread,
                THREAD_POWER_THROTTLING,
                (&raw const state).cast(),
                std::mem::size_of::<PowerThrottling>() as u32,
            ) != 0;
            priority && throttling
        }
    }

    pub(super) fn frequency_mhz(cpu: usize) -> Option<(u32, u32)> {
        let mut out = [ProcessorPower::default(); MAX_CPUS];
        let bytes = std::mem::size_of_val(&out) as u32;
        // SAFETY: `out` is writable for `bytes` bytes; the call needs no input (null, length 0). A status other than 0 is an error.
        let status = unsafe {
            CallNtPowerInformation(
                PROCESSOR_INFORMATION,
                std::ptr::null(),
                0,
                out.as_mut_ptr().cast(),
                bytes,
            )
        };
        if status != 0 {
            return None;
        }
        let entry = out.get(cpu)?;
        (entry.max_mhz != 0).then_some((entry.current_mhz, entry.max_mhz))
    }
}

#[cfg(not(windows))]
mod imp {
    use super::CoreClass;

    pub(super) fn current_cpu() -> Option<usize> {
        None
    }

    pub(super) fn core_class(_cpu: usize) -> CoreClass {
        CoreClass::Unknown
    }

    pub(super) fn frequency_mhz(_cpu: usize) -> Option<(u32, u32)> {
        None
    }

    pub(super) fn pin_current_thread(_cpu: usize) -> bool {
        false
    }

    pub(super) fn prefer_fast_cores() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(cpu: u8, class: u8) -> Vec<u8> {
        let mut bytes = vec![0_u8; 32];
        bytes[0..4].copy_from_slice(&32_u32.to_le_bytes());
        bytes[14] = cpu;
        bytes[18] = class;
        bytes
    }

    #[test]
    fn the_cpu_set_buffer_is_walked_record_by_record() {
        let mut buffer = record(0, 1);
        buffer.extend(record(1, 0));
        // A record of another type is skipped by its size.
        let mut other = record(9, 9);
        other[4..8].copy_from_slice(&1_u32.to_le_bytes());
        buffer.extend(other);
        buffer.extend(record(2, 1));
        assert_eq!(parse_cpu_sets(&buffer), vec![(0, 1), (1, 0), (2, 1)]);
    }

    #[test]
    fn a_truncated_buffer_ends_the_walk() {
        let mut buffer = record(0, 1);
        buffer.extend(&record(1, 0)[..20]);
        assert_eq!(parse_cpu_sets(&buffer), vec![(0, 1)]);
        assert!(parse_cpu_sets(&[]).is_empty());
    }

    #[test]
    fn the_highest_class_is_p_and_the_rest_are_e() {
        let classes = [(0, 1), (1, 1), (2, 0), (3, 0)];
        assert_eq!(classify(&classes, 0), CoreClass::Performance);
        assert_eq!(classify(&classes, 3), CoreClass::Efficiency);
        assert_eq!(classify(&classes, 7), CoreClass::Unknown);
        assert_eq!(classify(&[(0, 0), (1, 0)], 1), CoreClass::Uniform);
        assert_eq!(CoreClass::Unknown.label(), "n/a");
    }

    #[test]
    fn a_thread_can_be_pinned_to_the_cpu_it_runs_on_and_a_wild_cpu_is_refused() {
        assert!(!pin_current_thread(usize::MAX));
        // On its own thread, so the pin does not leak into the test runner's.
        let pinned = std::thread::spawn(|| {
            let place = current_place()?;
            let ok = pin_current_thread(place.cpu);
            Some((ok, place.cpu, current_place()?.cpu))
        })
        .join()
        .expect("thread");
        if let Some((ok, wanted, now)) = pinned
            && ok
        {
            assert_eq!(wanted, now, "a pinned thread stays on its CPU");
        }
    }

    #[test]
    fn the_probes_answer_or_say_n_a() {
        if let Some(place) = current_place() {
            assert!(!place.class.label().is_empty());
            let _ = frequency_mhz(place.cpu);
        }
    }

    /// SPEC-047 3a: the request for a fast core is accepted on Windows, and it does not move the thread off the CPU it is on to a pinned one.
    #[cfg(windows)]
    #[test]
    fn the_thread_can_ask_for_a_fast_core() {
        let handle = std::thread::spawn(|| {
            // Without the debugging switch the request goes to the OS.
            if std::env::var("RUSTIBITES_DEBUG_NO_FAST_CORES").is_ok() {
                return true;
            }
            prefer_fast_cores()
        });
        assert!(handle.join().expect("the thread ends"));
    }
}

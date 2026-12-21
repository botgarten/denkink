//! macOS process and machine queries.

use std::{mem, process::Command};

pub fn cmd(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub struct Memory {
    /// Current physical footprint. On Apple Silicon it includes GPU allocations.
    pub footprint: u64,
    pub footprint_peak: u64,
    pub rss_peak: u64,
}

pub fn memory() -> Memory {
    // SAFETY: both calls only fill the zeroed structs passed to them.
    unsafe {
        let mut info: libc::rusage_info_v4 = mem::zeroed();
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V4,
            (&raw mut info).cast::<libc::rusage_info_t>(),
        );
        let mut ru: libc::rusage = mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut ru);
        Memory {
            footprint: info.ri_phys_footprint,
            footprint_peak: info.ri_lifetime_max_phys_footprint,
            rss_peak: ru.ru_maxrss as u64,
        }
    }
}

/// Milliseconds since the kernel started this process.
pub fn ms_since_process_start() -> f64 {
    // SAFETY: the buffer has exactly the size that is passed along.
    let start = unsafe {
        let mut info: libc::proc_bsdinfo = mem::zeroed();
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size_of::<libc::proc_bsdinfo>() as i32,
        );
        info.pbi_start_tvsec as f64 * 1e3 + info.pbi_start_tvusec as f64 / 1e3
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock before 1970")
        .as_secs_f64()
        * 1e3;
    now - start
}

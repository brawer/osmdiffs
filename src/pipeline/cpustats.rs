//! CPU time, CPU steal and page faults over a pipeline step, to tell a
//! step that does more work from one that ran on a slower or busier
//! machine.
//!
//! Wall time alone can't tell those apart. Production runs on shared
//! vCPUs, and in the v0.9.10 run steps whose code hadn't changed took
//! 1.3–1.5 times as long as a week before, on the same inputs. With
//! the CPU time a step used, and the share of the host's CPU time that
//! the hypervisor gave to other guests (steal), the next such slowdown
//! can be put on the code or on the machine.
//!
//! [`Sample::now`] is taken at the start of each step and
//! [`Sample::usage_since`] at its end, and `log_snapshot` in
//! `pipeline/mod.rs` logs the difference with the step's end record.
//! The numbers are for the whole process, not just the step: a step
//! that runs while another one does (the concurrent input fetches, or
//! a sub-step inside its parent) shares them. Like `memstats`, this
//! never fails: an unavailable value is `None`.

/// Counters read at one moment. Only differences between two samples
/// mean anything.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sample {
    /// `getrusage(RUSAGE_SELF)`: this process, all its threads.
    own: Option<Rusage>,

    /// `getrusage(RUSAGE_CHILDREN)`: child processes that have exited
    /// and been waited for, such as `tippecanoe` in the tile steps.
    children: Option<Rusage>,

    /// The `cpu` line of `/proc/stat`, summed over all CPUs of the
    /// host (or VM). Linux only.
    host: Option<HostTimes>,

    /// `cpu.stat` of the cgroup v2 this process belongs to. Linux only.
    cgroup: Option<CgroupCpu>,
}

/// What a step used between two [`Sample`]s. Every field is `None`
/// when its source isn't available on this platform.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    /// CPU time this process spent in user mode, in seconds, over all
    /// threads. Above the wall time when several threads were busy.
    pub cpu_user_seconds: Option<f64>,

    /// CPU time this process spent in the kernel, in seconds.
    pub cpu_system_seconds: Option<f64>,

    /// User and kernel CPU time of child processes that exited during
    /// the step, in seconds.
    pub children_cpu_seconds: Option<f64>,

    /// Page faults that had to read from disk, of this process and its
    /// exited children. Many of them mean the mmap'd tables didn't fit
    /// into the page cache.
    pub major_page_faults: Option<u64>,

    /// CPU time of every process in the cgroup (the container), in
    /// seconds, children included while they still run. Linux, cgroup
    /// v2 only.
    pub cgroup_cpu_seconds: Option<f64>,

    /// Time the cgroup's processes were held back by its CPU quota
    /// (`--cpus`), in seconds. Linux, cgroup v2 only, and only with a
    /// quota.
    pub cgroup_throttled_seconds: Option<f64>,

    /// Share of the host's CPU time, over all its CPUs, that the
    /// hypervisor gave to other guests while this one wanted to run.
    /// 0.0 on dedicated hardware. On shared vCPUs, a high value means
    /// the step was slow because of its neighbours. Linux only.
    pub host_steal_fraction: Option<f64>,

    /// Share of the host's CPU time spent idle while waiting for disk
    /// or network I/O. Linux only.
    pub host_iowait_fraction: Option<f64>,

    /// Share of the host's CPU time that was busy (neither idle nor
    /// waiting for I/O nor stolen), by any process on the host. Linux
    /// only.
    pub host_busy_fraction: Option<f64>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Rusage {
    user_seconds: f64,
    system_seconds: f64,
    major_faults: u64,
}

/// Times from the `cpu` line of `/proc/stat`, in clock ticks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct HostTimes {
    busy: u64,
    idle: u64,
    iowait: u64,
    steal: u64,
}

impl HostTimes {
    fn total(&self) -> u64 {
        self.busy + self.idle + self.iowait + self.steal
    }
}

/// From cgroup v2 `cpu.stat`, in microseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct CgroupCpu {
    usage_usec: u64,
    throttled_usec: Option<u64>,
}

impl Sample {
    /// Reads the counters. Never fails.
    pub fn now() -> Self {
        Sample {
            own: rusage(RusageWho::Own),
            children: rusage(RusageWho::Children),
            host: host_times(),
            cgroup: cgroup_cpu(),
        }
    }

    /// What was used between `start` and `self`, taken later.
    pub fn usage_since(&self, start: &Sample) -> Usage {
        let mut usage = Usage::default();
        if let (Some(end), Some(start)) = (self.own, start.own) {
            usage.cpu_user_seconds = Some((end.user_seconds - start.user_seconds).max(0.0));
            usage.cpu_system_seconds = Some((end.system_seconds - start.system_seconds).max(0.0));
            usage.major_page_faults = Some(end.major_faults.saturating_sub(start.major_faults));
        }
        if let (Some(end), Some(start)) = (self.children, start.children) {
            let seconds =
                end.user_seconds + end.system_seconds - start.user_seconds - start.system_seconds;
            usage.children_cpu_seconds = Some(seconds.max(0.0));
            let faults = end.major_faults.saturating_sub(start.major_faults);
            usage.major_page_faults = Some(usage.major_page_faults.unwrap_or(0) + faults);
        }
        if let (Some(end), Some(start)) = (self.cgroup, start.cgroup) {
            usage.cgroup_cpu_seconds =
                Some(end.usage_usec.saturating_sub(start.usage_usec) as f64 / 1e6);
            if let (Some(end), Some(start)) = (end.throttled_usec, start.throttled_usec) {
                usage.cgroup_throttled_seconds = Some(end.saturating_sub(start) as f64 / 1e6);
            }
        }
        if let (Some(end), Some(start)) = (self.host, start.host) {
            let delta = HostTimes {
                busy: end.busy.saturating_sub(start.busy),
                idle: end.idle.saturating_sub(start.idle),
                iowait: end.iowait.saturating_sub(start.iowait),
                steal: end.steal.saturating_sub(start.steal),
            };
            let total = delta.total();
            if total > 0 {
                let total = total as f64;
                usage.host_steal_fraction = Some(delta.steal as f64 / total);
                usage.host_iowait_fraction = Some(delta.iowait as f64 / total);
                usage.host_busy_fraction = Some(delta.busy as f64 / total);
            }
        }
        usage
    }
}

#[derive(Clone, Copy)]
enum RusageWho {
    Own,
    Children,
}

#[cfg(unix)]
fn rusage(who: RusageWho) -> Option<Rusage> {
    let who = match who {
        RusageWho::Own => libc::RUSAGE_SELF,
        RusageWho::Children => libc::RUSAGE_CHILDREN,
    };
    // SAFETY: `usage` is a plain-old-data struct that `getrusage` fully
    // overwrites on success (return value 0); we only read it then.
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(who, &mut usage) != 0 {
            return None;
        }
        let seconds = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
        Some(Rusage {
            user_seconds: seconds(usage.ru_utime),
            system_seconds: seconds(usage.ru_stime),
            major_faults: u64::try_from(usage.ru_majflt).unwrap_or(0),
        })
    }
}

#[cfg(not(unix))]
fn rusage(_who: RusageWho) -> Option<Rusage> {
    None
}

#[cfg(target_os = "linux")]
fn host_times() -> Option<HostTimes> {
    parse_proc_stat(&std::fs::read_to_string("/proc/stat").ok()?)
}

#[cfg(not(target_os = "linux"))]
fn host_times() -> Option<HostTimes> {
    None
}

#[cfg(target_os = "linux")]
fn cgroup_cpu() -> Option<CgroupCpu> {
    parse_cgroup_cpu_stat(&std::fs::read_to_string("/sys/fs/cgroup/cpu.stat").ok()?)
}

#[cfg(not(target_os = "linux"))]
fn cgroup_cpu() -> Option<CgroupCpu> {
    None
}

/// Parses the first line of `/proc/stat`, which looks like
/// `cpu  user nice system idle iowait irq softirq steal guest guest_nice`
/// in clock ticks summed over all CPUs. Guest time is already counted
/// in user and nice, so it's left out. Kernels before 2.6.11 have no
/// steal field; it then reads as 0.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_proc_stat(content: &str) -> Option<HostTimes> {
    let line = content.lines().find(|line| line.starts_with("cpu "))?;
    let values: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .map(|v| v.parse().ok())
        .collect::<Option<_>>()?;
    let field = |i: usize| values.get(i).copied().unwrap_or(0);
    if values.len() < 5 {
        return None;
    }
    Some(HostTimes {
        busy: field(0) + field(1) + field(2) + field(5) + field(6),
        idle: field(3),
        iowait: field(4),
        steal: field(7),
    })
}

/// Parses cgroup v2 `cpu.stat`, whose lines look like
/// `usage_usec 123456`. `throttled_usec` is only there when the cpu
/// controller is enabled for the cgroup.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_cgroup_cpu_stat(content: &str) -> Option<CgroupCpu> {
    let value = |key: &str| {
        content.lines().find_map(|line| {
            let (k, v) = line.split_once(' ')?;
            if k == key {
                v.trim().parse().ok()
            } else {
                None
            }
        })
    };
    Some(CgroupCpu {
        usage_usec: value("usage_usec")?,
        throttled_usec: value("throttled_usec"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_proc_stat() {
        let content = "cpu  100 5 50 1000 20 3 2 40 7 0\n\
                       cpu0 50 2 25 500 10 1 1 20 3 0\n\
                       intr 12345\n";
        assert_eq!(
            parse_proc_stat(content),
            Some(HostTimes {
                busy: 100 + 5 + 50 + 3 + 2,
                idle: 1000,
                iowait: 20,
                steal: 40,
            })
        );
    }

    #[test]
    fn test_parse_proc_stat_without_steal() {
        let content = "cpu  100 5 50 1000 20\n";
        let times = parse_proc_stat(content).unwrap();
        assert_eq!(times.steal, 0);
        assert_eq!(times.busy, 155);
    }

    #[test]
    fn test_parse_proc_stat_malformed() {
        assert_eq!(parse_proc_stat(""), None);
        assert_eq!(parse_proc_stat("cpu0 1 2 3 4 5\n"), None);
        assert_eq!(parse_proc_stat("cpu  1 2 x 4 5\n"), None);
        assert_eq!(parse_proc_stat("cpu  1 2 3\n"), None);
    }

    #[test]
    fn test_parse_cgroup_cpu_stat() {
        let content = "usage_usec 5000000\nuser_usec 4000000\nsystem_usec 1000000\n\
                       nr_periods 10\nnr_throttled 2\nthrottled_usec 250000\n";
        assert_eq!(
            parse_cgroup_cpu_stat(content),
            Some(CgroupCpu {
                usage_usec: 5_000_000,
                throttled_usec: Some(250_000),
            })
        );
        assert_eq!(
            parse_cgroup_cpu_stat("usage_usec 7\n"),
            Some(CgroupCpu {
                usage_usec: 7,
                throttled_usec: None,
            })
        );
        assert_eq!(parse_cgroup_cpu_stat("user_usec 7\n"), None);
    }

    #[test]
    fn test_usage_since() {
        let start = Sample {
            own: Some(Rusage {
                user_seconds: 10.0,
                system_seconds: 1.0,
                major_faults: 100,
            }),
            children: Some(Rusage {
                user_seconds: 0.0,
                system_seconds: 0.0,
                major_faults: 0,
            }),
            host: Some(HostTimes {
                busy: 1000,
                idle: 1000,
                iowait: 100,
                steal: 0,
            }),
            cgroup: Some(CgroupCpu {
                usage_usec: 1_000_000,
                throttled_usec: Some(0),
            }),
        };
        let end = Sample {
            own: Some(Rusage {
                user_seconds: 70.0,
                system_seconds: 6.0,
                major_faults: 350,
            }),
            children: Some(Rusage {
                user_seconds: 20.0,
                system_seconds: 4.0,
                major_faults: 50,
            }),
            host: Some(HostTimes {
                busy: 1600,
                idle: 1200,
                iowait: 100,
                steal: 200,
            }),
            cgroup: Some(CgroupCpu {
                usage_usec: 91_000_000,
                throttled_usec: Some(3_500_000),
            }),
        };
        let usage = end.usage_since(&start);
        assert_eq!(usage.cpu_user_seconds, Some(60.0));
        assert_eq!(usage.cpu_system_seconds, Some(5.0));
        assert_eq!(usage.children_cpu_seconds, Some(24.0));
        assert_eq!(usage.major_page_faults, Some(300));
        assert_eq!(usage.cgroup_cpu_seconds, Some(90.0));
        assert_eq!(usage.cgroup_throttled_seconds, Some(3.5));
        // 600 busy, 200 idle, 0 iowait, 200 steal ticks.
        assert_eq!(usage.host_steal_fraction, Some(0.2));
        assert_eq!(usage.host_iowait_fraction, Some(0.0));
        assert_eq!(usage.host_busy_fraction, Some(0.6));
    }

    #[test]
    fn test_usage_since_without_sources() {
        assert_eq!(
            Sample::default().usage_since(&Sample::default()),
            Usage::default()
        );
    }

    #[test]
    fn test_usage_since_no_host_ticks() {
        let sample = Sample {
            host: Some(HostTimes::default()),
            ..Sample::default()
        };
        let usage = sample.usage_since(&sample);
        assert_eq!(usage.host_steal_fraction, None);
    }

    #[test]
    fn test_now_measures_own_cpu_time() {
        let start = Sample::now();
        let mut x: u64 = 0;
        let begin = std::time::Instant::now();
        while begin.elapsed() < std::time::Duration::from_millis(50) {
            x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(7));
        }
        let usage = Sample::now().usage_since(&start);
        #[cfg(unix)]
        assert!(usage.cpu_user_seconds.unwrap() + usage.cpu_system_seconds.unwrap() > 0.0);
        #[cfg(not(unix))]
        assert_eq!(usage.cpu_user_seconds, None);
    }
}

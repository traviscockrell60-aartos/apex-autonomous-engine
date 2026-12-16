use std::mem;
use std::os::raw::{c_int, c_long};

#[repr(C)]
pub struct CpuSet {
    bits: [u64; 16],
}
impl CpuSet {
    pub fn new() -> Self {
        Self { bits: [0; 16] }
    }
    pub fn set(&mut self, cpu: usize) {
        if cpu / 64 < 16 {
            self.bits[cpu / 64] |= 1u64 << (cpu % 64);
        }
    }
}

#[repr(C)]
pub struct SchedParam {
    pub sched_priority: c_int,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Timespec {
    pub tv_sec: c_long,
    pub tv_nsec: c_long,
}

extern "C" {
    fn sched_setaffinity(pid: c_int, size: usize, mask: *const CpuSet) -> c_int;
    fn sched_setscheduler(pid: c_int, policy: c_int, param: *const SchedParam) -> c_int;
    fn sched_getcpu() -> c_int;
    fn clock_gettime(clk_id: c_int, tp: *mut Timespec) -> c_int;
}

pub fn pin_current_thread_to_core(core_id: usize) -> usize {
    let avail = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let target = core_id % avail;
    let mut mask = CpuSet::new();
    mask.set(target);
    unsafe {
        sched_setaffinity(0, mem::size_of::<CpuSet>(), &mask);
    }
    target
}

pub fn set_posix_fifo_priority(prio: i32) -> bool {
    let p = SchedParam {
        sched_priority: prio.clamp(1, 99),
    };
    unsafe { sched_setscheduler(0, 1, &p) == 0 }
}

pub fn current_cpu_id() -> i32 {
    unsafe { sched_getcpu() }
}

#[inline]
pub fn thread_cpu_time_ns() -> u64 {
    let mut ts = Timespec::default();
    if unsafe { clock_gettime(3, &mut ts) } == 0 && ts.tv_sec >= 0 && ts.tv_nsec >= 0 {
        (ts.tv_sec as u64)
            .saturating_mul(1_000_000_000)
            .saturating_add(ts.tv_nsec as u64)
    } else {
        0
    }
}

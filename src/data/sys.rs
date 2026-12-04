//! Whole-machine CPU and memory, sampled natively, with a short history.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;

use super::model::Sys;

const HISTORY: usize = 60;

#[derive(Default)]
pub struct Sampler {
    last: Option<(u64, u64)>,
    sys: Sys,
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

/// Busy share of the time between two (idle, total) readings, in percent.
pub fn busy(prev: (u64, u64), now: (u64, u64)) -> f32 {
    let idle = now.0.saturating_sub(prev.0) as f64;
    let total = now.1.saturating_sub(prev.1) as f64;
    if total <= 0.0 { 0.0 } else { ((1.0 - idle / total) * 100.0).clamp(0.0, 100.0) as f32 }
}

impl Sampler {
    pub fn current(&self) -> &Sys {
        &self.sys
    }

    pub fn sample(&mut self) -> &Sys {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_ok() {
            // Kernel time includes idle time.
            let now = (ticks(idle), ticks(kernel) + ticks(user));
            if let Some(prev) = self.last {
                let cpu = busy(prev, now);
                self.sys.cpu = cpu;
                self.sys.cpu_hist.push(cpu);
            }
            self.last = Some(now);
        }
        let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut mem) }.is_ok() {
            self.sys.total = mem.ullTotalPhys as f64;
            self.sys.used = (mem.ullTotalPhys - mem.ullAvailPhys) as f64;
            self.sys.mem_hist.push(mem.dwMemoryLoad as f32);
        }
        for hist in [&mut self.sys.cpu_hist, &mut self.sys.mem_hist] {
            if hist.len() > HISTORY {
                hist.drain(..hist.len() - HISTORY);
            }
        }
        self.sys.is_live = true;
        &self.sys
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn busy_share() {
        assert_eq!(super::busy((100, 1000), (150, 1100)), 50.0);
        assert_eq!(super::busy((0, 0), (0, 0)), 0.0);
    }
}

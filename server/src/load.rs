//! How busy a computer is: the server itself, and each worker machine, which says it every few seconds. Kept in memory
//! only, as it is of no use later.
use crate::db::now;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::Duration;
use utoipa::ToSchema;

/// How often it is measured, and over how many of those the processor and graphics card are averaged: a minute, as one
/// moment says little.
const EVERY: Duration = Duration::from_secs(5);
const OVER: usize = 12;
/// How many measurements go by between two times it is said.
pub const SAID: usize = 2;
/// One this old no longer says how busy a machine is.
pub const OLD: i64 = 45;

#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, Default, PartialEq)]
pub struct MachineLoad {
    /// The part of all its processors in use, from 0 to 1, over the last minute
    pub cpu: f32,
    /// Memory in use that can't be given to another program at once
    pub memory_used: u64,
    pub memory_total: u64,
    /// The graphics card, if there is one that says how busy it is
    #[serde(default)] pub gpu: Option<CardLoad>,
    /// When it was said, by the server's clock
    #[serde(default)] pub at: i64,
}
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, Default, PartialEq)]
pub struct CardLoad { /** From 0 to 1, over the last minute */ pub busy: f32, pub memory_used: u64, pub memory_total: u64 }
impl MachineLoad {
    /// As a machine said it, kept within what can be.
    pub fn sane(mut self) -> MachineLoad {
        let part = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        self.cpu = part(self.cpu);
        self.memory_used = self.memory_used.min(self.memory_total);
        if let Some(g) = &mut self.gpu { g.busy = part(g.busy); g.memory_used = g.memory_used.min(g.memory_total); }
        self.at = now();
        self
    }
    pub fn fresh(&self) -> bool { now() - self.at <= OLD }
}

fn mean(of: &VecDeque<f32>) -> f32 { if of.is_empty() { 0.0 } else { of.iter().sum::<f32>() / of.len() as f32 } }
fn add(to: &mut VecDeque<f32>, x: f32) { if to.len() == OVER { to.pop_front(); } to.push_back(x); }

/// What `nvidia-smi` said: how busy in percent, and the memory in MiB. Of several cards, the busiest.
fn card(said: &str) -> Option<CardLoad> {
    said.lines().filter_map(|l| {
        let n: Vec<f64> = l.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
        let [busy, used, total] = n[..] else { return None };
        Some(CardLoad { busy: (busy / 100.0) as f32, memory_used: (used * 1048576.0) as u64, memory_total: (total * 1048576.0) as u64 })
    }).max_by(|a, b| a.busy.total_cmp(&b.busy).then(a.memory_used.cmp(&b.memory_used)))
}
fn ask_card() -> Option<CardLoad> {
    let o = std::process::Command::new("nvidia-smi").args(["--query-gpu=utilization.gpu,memory.used,memory.total", "--format=csv,noheader,nounits"]).output().ok()?;
    if o.status.success() { card(&String::from_utf8_lossy(&o.stdout)) } else { None }
}

pub struct Meter { system: sysinfo::System, cpu: VecDeque<f32>, gpu: VecDeque<f32>, has_card: bool }
impl Meter {
    /// Fails on a system that doesn't tell.
    pub fn new() -> anyhow::Result<Meter> {
        let mut system = sysinfo::System::new()?;
        // How busy it is, is the difference between two looks: this is the first.
        system.refresh_cpu_usage();
        Ok(Meter { system, cpu: VecDeque::new(), gpu: VecDeque::new(), has_card: true })
    }
    /// Measures once more, and says how it is over the last minute.
    pub fn read(&mut self) -> MachineLoad {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        add(&mut self.cpu, self.system.global_cpu_usage() / 100.0);
        let mut gpu = if self.has_card { ask_card() } else { None };
        // A computer without one isn't asked again.
        self.has_card = gpu.is_some();
        if let Some(g) = &mut gpu { add(&mut self.gpu, g.busy); g.busy = mean(&self.gpu); }
        MachineLoad { cpu: mean(&self.cpu), memory_used: self.system.used_memory(), memory_total: self.system.total_memory(), gpu, at: 0 }.sane()
    }
}

/// Measures until `say` returns false, in a thread of its own.
pub fn watch(mut say: impl FnMut(MachineLoad) -> bool + Send + 'static) {
    std::thread::spawn(move || {
        let mut m = match Meter::new() { Ok(m) => m, Err(e) => return tracing::warn!("can't tell how busy this computer is: {e:#}") };
        for n in 0usize.. {
            std::thread::sleep(if n == 0 { Duration::from_secs(1) } else { EVERY });
            let l = m.read();
            if n % SAID == 0 && !say(l) { return }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn this_computer_says_how_busy_it_is() {
        let mut m = Meter::new().unwrap();
        std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let l = m.read();
        assert!((0.0..=1.0).contains(&l.cpu) && l.memory_used > 0 && l.memory_used < l.memory_total && l.fresh(), "{l:?}");
    }
    #[test]
    fn a_minute_is_averaged_and_what_a_card_says_is_read() {
        let mut v = VecDeque::new();
        for x in [9.0; 3].into_iter().chain([0.5; OVER - 1]).chain([1.0]) { add(&mut v, x); }
        assert!((mean(&v) - (0.5 * (OVER - 1) as f32 + 1.0) / OVER as f32).abs() < 1e-6 && mean(&VecDeque::new()) == 0.0);
        assert_eq!(card("3, 100, 8192\n50, 2048, 8192\n"), Some(CardLoad { busy: 0.5, memory_used: 2 << 30, memory_total: 8 << 30 }));
        assert_eq!((card("[N/A], 1, 2\n"), card("")), (None, None));
        let l = MachineLoad { cpu: f32::NAN, memory_used: 9, memory_total: 4, gpu: Some(CardLoad { busy: 7.0, memory_used: 9, memory_total: 4 }), at: 0 }.sane();
        assert_eq!((l.cpu, l.memory_used, l.gpu.as_ref().unwrap().busy, l.gpu.as_ref().unwrap().memory_used), (0.0, 4, 1.0, 4));
        assert!(!MachineLoad { at: now() - OLD - 1, ..l }.fresh());
    }
}

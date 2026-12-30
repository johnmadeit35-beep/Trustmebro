//! What the program itself uses: processor, memory, disk.
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use sysinfo::{Disks, Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct Usage {
    /// Percent of the whole processor, not of one core.
    pub cpu: f32,
    pub ram: u64,
    pub ram_total: u64,
    /// Bytes used by the data folder.
    pub disk: u64,
    pub disk_free: u64,
}

pub struct Meter {
    sys: Mutex<System>,
    data: PathBuf,
    last: Mutex<Usage>,
}

pub fn folder_size(p: &Path) -> u64 {
    let Ok(dir) = std::fs::read_dir(p) else { return 0 };
    dir.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => folder_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Free and total bytes of the disk that holds this folder.
pub fn disk(p: &Path) -> (u64, u64) {
    let p = std::path::absolute(p).unwrap_or_else(|_| p.into());
    Disks::new_with_refreshed_list()
        .iter()
        .filter(|d| p.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map_or((u64::MAX, u64::MAX), |d| (d.available_space(), d.total_space()))
}

/// What always stays free: 500 MB, or a tenth of a small disk like those of hosting services.
pub fn reserve(total: u64) -> u64 {
    (500 << 20).min(total / 10)
}

impl Meter {
    pub fn new(data: &Path) -> Meter {
        Meter { sys: Mutex::new(System::new()), data: data.into(), last: Mutex::default() }
    }
    pub fn last(&self) -> Usage {
        *self.last.lock().expect("lock")
    }
    /// Blocking. `with_disk` also walks the data folder.
    pub fn read(&self, with_disk: bool) -> Usage {
        let mut s = self.sys.lock().expect("lock");
        let me = Pid::from_u32(std::process::id());
        s.refresh_processes_specifics(ProcessesToUpdate::Some(&[me]), true, ProcessRefreshKind::nothing().with_cpu().with_memory());
        s.refresh_memory();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        let mut u = self.last();
        if let Some(p) = s.process(me) {
            (u.cpu, u.ram) = ((p.cpu_usage() / cores * 10.0).round() / 10.0, p.memory());
        }
        u.ram_total = s.total_memory();
        if with_disk || u.disk_free == 0 {
            (u.disk, u.disk_free) = (folder_size(&self.data), disk(&self.data).0);
        }
        *self.last.lock().expect("lock") = u;
        u
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_disk_can_still_be_used() {
        assert_eq!(reserve(500 << 20), 50 << 20);
        assert_eq!(reserve(1 << 40), 500 << 20);
        let (free, total) = disk(&std::env::temp_dir());
        assert!(0 < free && free <= total);
    }
}

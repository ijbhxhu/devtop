use crate::model::{DiskIoRate, DiskMount};
use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::fs;
use std::mem::MaybeUninit;
use std::time::Instant;

#[derive(Clone, Copy)]
struct DiskStatSample {
    read_sectors: u64,
    write_sectors: u64,
}

pub struct DiskCollector {
    prev_stats: HashMap<String, DiskStatSample>,
    prev_time: Instant,
}

impl DiskCollector {
    pub fn new() -> Self {
        let mut s = Self {
            prev_stats: HashMap::new(),
            prev_time: Instant::now(),
        };
        let _ = s.collect_io();
        s
    }

    pub fn collect_mounts(&self) -> Vec<DiskMount> {
        let content = fs::read_to_string("/proc/mounts").unwrap_or_default();
        let mut seen_devices = HashSet::new();
        let mut mounts = Vec::new();

        for line in content.lines() {
            let mut parts = line.split_whitespace();
            let Some(device) = parts.next() else {
                continue;
            };
            let Some(raw_mount) = parts.next() else {
                continue;
            };
            let Some(fs_type) = parts.next() else {
                continue;
            };
            if !device.starts_with("/dev/") {
                continue;
            }
            if matches!(
                fs_type,
                "squashfs" | "tmpfs" | "devtmpfs" | "overlay" | "proc" | "sysfs" | "cgroup2"
            ) {
                continue;
            }
            let mount_point = if raw_mount.contains("\\040") {
                raw_mount.replace("\\040", " ")
            } else {
                raw_mount.to_string()
            };
            if mount_point.starts_with("/snap/") || mount_point.starts_with("/var/lib/docker/") {
                continue;
            }
            if !seen_devices.insert(device.to_string()) {
                continue;
            }

            if let Some(m) = statvfs_mount(device, &mount_point, fs_type) {
                if m.total_bytes > 0 {
                    mounts.push(m);
                }
            }
        }

        mounts.sort_by_key(|a| a.mount_point.clone());
        mounts
    }

    pub fn collect_io(&mut self) -> Vec<DiskIoRate> {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_time).as_secs_f64().max(0.05);
        self.prev_time = now;

        let content = fs::read_to_string("/proc/diskstats").unwrap_or_default();
        let mut rates = Vec::new();
        let mut curr_map = HashMap::new();

        for line in content.lines() {
            let mut parts = line.split_whitespace();
            let Some(dev) = parts.nth(2) else {
                continue;
            };
            if !is_primary_block_device(dev) {
                continue;
            }
            let Some(read_sectors) = parts.nth(2).and_then(|s| s.parse::<u64>().ok()) else {
                continue;
            };
            let Some(write_sectors) = parts.nth(3).and_then(|s| s.parse::<u64>().ok()) else {
                continue;
            };
            if parts.nth(3).is_none() {
                continue;
            }
            let sample = DiskStatSample {
                read_sectors,
                write_sectors,
            };
            if let Some(prev) = self.prev_stats.get(dev) {
                let dr = read_sectors.saturating_sub(prev.read_sectors);
                let dw = write_sectors.saturating_sub(prev.write_sectors);
                let read_mb_s = (dr as f64) * 512.0 / (1024.0 * 1024.0) / dt;
                let write_mb_s = (dw as f64) * 512.0 / (1024.0 * 1024.0) / dt;
                rates.push(DiskIoRate {
                    device: dev.to_string(),
                    read_mb_s,
                    write_mb_s,
                });
            }
            curr_map.insert(dev.to_string(), sample);
        }

        self.prev_stats = curr_map;
        rates.sort_by_key(|a| a.device.clone());
        rates
    }
}

fn is_primary_block_device(dev: &str) -> bool {
    if dev.starts_with("loop")
        || dev.starts_with("ram")
        || dev.starts_with("zram")
        || dev.starts_with("dm-")
    {
        return false;
    }
    if dev.starts_with("nvme") {
        // Keep nvme0n1, skip partitions like nvme0n1p1
        return !dev.contains('p');
    }
    if dev.starts_with("mmcblk") {
        // Keep mmcblk0, skip mmcblk0p1 / mmcblk0boot0
        return !dev.contains('p') && !dev.contains("boot");
    }
    if dev.starts_with("sd") || dev.starts_with("vd") {
        // Keep sda, skip sda1
        return !dev
            .chars()
            .last()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);
    }
    false
}

fn statvfs_mount(device: &str, mount_point: &str, fs_type: &str) -> Option<DiskMount> {
    let c_path = CString::new(mount_point).ok()?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return None;
    }
    let st = unsafe { stat.assume_init() };
    let frsize = if st.f_frsize > 0 {
        st.f_frsize
    } else {
        st.f_bsize
    };
    let total_bytes = st.f_blocks.saturating_mul(frsize);
    let free_bytes = st.f_bfree.saturating_mul(frsize);
    let available_bytes = st.f_bavail.saturating_mul(frsize);
    let used_bytes = total_bytes.saturating_sub(free_bytes);
    let used_pct = if total_bytes > 0 {
        (used_bytes as f64) / (total_bytes as f64) * 100.0
    } else {
        0.0
    };
    let inode_used_pct = if st.f_files > 0 {
        let used_inodes = st.f_files.saturating_sub(st.f_ffree);
        (used_inodes as f64) / (st.f_files as f64) * 100.0
    } else {
        0.0
    };

    Some(DiskMount {
        device: device.to_string(),
        mount_point: mount_point.to_string(),
        fs_type: fs_type.to_string(),
        total_bytes,
        used_bytes,
        available_bytes,
        used_pct,
        inode_used_pct,
    })
}

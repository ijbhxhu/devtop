use crate::model::NetIoRate;
use std::collections::HashMap;
use std::fs;
use std::time::Instant;

#[derive(Clone, Copy)]
struct NetSample {
    rx_bytes: u64,
    tx_bytes: u64,
}

pub struct NetCollector {
    prev: HashMap<String, NetSample>,
    prev_time: Instant,
}

impl NetCollector {
    pub fn new() -> Self {
        let mut s = Self {
            prev: HashMap::new(),
            prev_time: Instant::now(),
        };
        let _ = s.collect();
        s
    }

    pub fn collect(&mut self) -> Vec<NetIoRate> {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_time).as_secs_f64().max(0.05);
        self.prev_time = now;

        let content = fs::read_to_string("/proc/net/dev").unwrap_or_default();
        let mut curr_map = HashMap::new();
        let mut rates = Vec::new();

        for line in content.lines().skip(2) {
            let Some((iface_raw, rest)) = line.split_once(':') else {
                continue;
            };
            let iface = iface_raw.trim();
            if !is_primary_net_iface(iface) {
                continue;
            }
            let cols: Vec<&str> = rest.split_whitespace().collect();
            if cols.len() < 10 {
                continue;
            }
            let Ok(rx_bytes) = cols[0].parse::<u64>() else {
                continue;
            };
            let Ok(tx_bytes) = cols[8].parse::<u64>() else {
                continue;
            };

            let sample = NetSample { rx_bytes, tx_bytes };
            if let Some(prev) = self.prev.get(iface) {
                let d_rx = rx_bytes.saturating_sub(prev.rx_bytes);
                let d_tx = tx_bytes.saturating_sub(prev.tx_bytes);
                rates.push(NetIoRate {
                    interface: iface.to_string(),
                    rx_mb_s: (d_rx as f64) / (1024.0 * 1024.0) / dt,
                    tx_mb_s: (d_tx as f64) / (1024.0 * 1024.0) / dt,
                });
            }
            curr_map.insert(iface.to_string(), sample);
        }

        self.prev = curr_map;
        rates.sort_by(|a, b| {
            (b.rx_mb_s + b.tx_mb_s)
                .partial_cmp(&(a.rx_mb_s + a.tx_mb_s))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.interface.cmp(&b.interface))
        });
        rates
    }
}

fn is_primary_net_iface(iface: &str) -> bool {
    if iface == "lo"
        || iface.starts_with("veth")
        || iface.starts_with("br-")
        || iface.starts_with("docker")
    {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_virtual_network_interfaces() {
        assert!(!is_primary_net_iface("lo"));
        assert!(!is_primary_net_iface("veth123abc"));
        assert!(!is_primary_net_iface("docker0"));
        assert!(!is_primary_net_iface("br-abc"));
        assert!(is_primary_net_iface("eth0"));
        assert!(is_primary_net_iface("enP8p1s0"));
        assert!(is_primary_net_iface("wlan0"));
    }
}

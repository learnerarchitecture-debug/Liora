//! # liora-radar
//!
//! LAN Radar (doc 09 §3): lists reachable hosts on the selected local subnet,
//! including devices that do not run Liora, without reading any of their data.
//!
//! Test-build implementation: for each host in the selected physical LAN
//! interface's IPv4 subnet, performs the allowed bounded TCP liveness probes
//! (ports 80, 443, 445, 631; 250 ms each, no application bytes sent). A host
//! is reachable when any probe connects or is actively refused (a TCP RST
//! proves the host answered). ICMP/ARP/OUI enrichment are layered later; the
//! scope guard and "look, don't touch" semantics are enforced here.

use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use liora_discovery::{NetInterface, lan_interfaces};

/// Allowed liveness probe ports (doc 09 §3.4).
pub const PROBE_PORTS: [u16; 4] = [80, 443, 445, 631];
/// Per-connect timeout (doc 09 §3.4).
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(250);
/// Maximum candidate IPv4 hosts per scan (doc 09 §3.3).
pub const MAX_HOSTS: usize = 1024;
/// Concurrent host workers (doc 09 §3.3).
pub const WORKERS: usize = 32;

/// One reachable host discovered by a Radar scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RadarHost {
    /// Host address inside the selected subnet.
    pub ip: Ipv4Addr,
    /// Open TCP probe ports (liveness hints only).
    pub open_ports: Vec<u16>,
    /// Fixed-vocabulary hints derived from open ports.
    pub hints: Vec<String>,
}

impl RadarHost {
    /// Allowed hint vocabulary for a port.
    pub fn hint_for_port(port: u16) -> Option<&'static str> {
        match port {
            80 | 443 => Some("Web interface"),
            445 => Some("File sharing hints"),
            631 => Some("Printer hints"),
            _ => None,
        }
    }
}

/// Radar scan progress/completion summary.
#[derive(Clone, Debug, Default)]
pub struct ScanSummary {
    /// Number of candidate host addresses.
    pub total: usize,
    /// Number of hosts probed.
    pub probed: usize,
    /// Reachable hosts (streamed to the callback and returned here).
    pub hosts: Vec<RadarHost>,
    /// True when the scan was cancelled.
    pub cancelled: bool,
}

/// Pure scope guard for an IPv4 target address (doc 09 §3.3).
pub fn is_allowed_target(iface: &NetInterface, ip: Ipv4Addr) -> bool {
    if ip.is_loopback()
        || ip.is_multicast()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip == iface.ip
        || ip == iface.broadcast
    {
        return false;
    }
    let private = ip.is_private() || ip.octets()[0] == 169 && ip.octets()[1] == 254;
    private && iface.contains_host(ip)
}

/// Build the bounded candidate host list for an interface (one pass, no
/// retries). Subnets wider than /22 are restricted to the /22 block containing
/// the local address, matching the 1,024-host cap.
pub fn candidate_hosts(iface: &NetInterface) -> Vec<Ipv4Addr> {
    let ip = u32::from(iface.ip);
    let mask = u32::from(iface.netmask);
    let prefix = mask.leading_ones();
    // Restrict to at most /22 around this device.
    let scan_mask: u32 = if prefix < 22 {
        u32::MAX << (32 - 22)
    } else {
        mask
    };
    let block_base = ip & scan_mask;
    let block_bcast = block_base | !scan_mask;
    let mut out = Vec::new();
    if block_bcast <= block_base {
        return out;
    }
    let start = block_base + 1;
    let end = block_bcast;
    for raw in start..end {
        let candidate = Ipv4Addr::from(raw);
        if out.len() >= MAX_HOSTS {
            break;
        }
        if is_allowed_target(iface, candidate) {
            out.push(candidate);
        }
    }
    out
}

/// Select the default LAN interface for Radar: first physical private IPv4
/// interface with a usable subnet.
pub fn default_interface() -> Option<NetInterface> {
    lan_interfaces().into_iter().find(|i| {
        let prefix = u32::from(i.netmask).leading_ones();
        prefix >= 22 && prefix <= 30
    })
}

fn probe_host(ip: Ipv4Addr, cancel: &AtomicBool) -> Option<RadarHost> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let reachable = Arc::new(AtomicBool::new(false));
    let open: Arc<Mutex<Vec<u16>>> = Arc::new(Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for port in PROBE_PORTS {
            let reachable = reachable.clone();
            let open = open.clone();
            scope.spawn(move || {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let addr = SocketAddr::from((ip, port));
                match TcpStream::connect_timeout(&addr, PROBE_TIMEOUT) {
                    Ok(stream) => {
                        // Close immediately: no application bytes are ever sent.
                        drop(stream);
                        reachable.store(true, Ordering::Relaxed);
                        open.lock().expect("open ports mutex").push(port);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                        // An active RST proves the host answered.
                        reachable.store(true, Ordering::Relaxed);
                    }
                    Err(_) => {}
                }
            });
        }
    });
    if !reachable.load(Ordering::Relaxed) {
        return None;
    }
    let mut open_ports = open.lock().expect("open ports mutex").clone();
    open_ports.sort_unstable();
    let hints: Vec<String> = open_ports
        .iter()
        .filter_map(|p| RadarHost::hint_for_port(*p))
        .map(|s| s.to_string())
        .collect();
    Some(RadarHost {
        ip,
        open_ports,
        hints,
    })
}

/// Run one bounded Radar scan on `iface`.
///
/// Callbacks may be invoked from worker threads. Cancellation is checked
/// before every probe; pending connects use the fixed 250 ms timeout.
pub fn scan(
    iface: &NetInterface,
    cancel: Arc<AtomicBool>,
    progress: &(dyn Fn(usize, usize) + Sync),
    found: &(dyn Fn(RadarHost) + Sync),
) -> ScanSummary {
    let candidates = candidate_hosts(iface);
    let total = candidates.len();
    let queue: Arc<Mutex<VecDeque<Ipv4Addr>>> =
        Arc::new(Mutex::new(candidates.into_iter().collect()));
    let probed = Arc::new(AtomicUsize::new(0));
    let hosts: Arc<Mutex<Vec<RadarHost>>> = Arc::new(Mutex::new(Vec::new()));
    let workers = WORKERS.min(total.max(1));

    std::thread::scope(|scope| {
        for _ in 0..workers {
            let queue = queue.clone();
            let probed = probed.clone();
            let hosts = hosts.clone();
            let cancel = cancel.clone();
            scope.spawn(move || {
                loop {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    let next = queue.lock().expect("queue mutex").pop_front();
                    let Some(ip) = next else {
                        break;
                    };
                    let result = probe_host(ip, &cancel);
                    let done = probed.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Some(host) = result {
                        if cancel.load(Ordering::Relaxed) {
                            break;
                        }
                        hosts.lock().expect("hosts mutex").push(host.clone());
                        found(host);
                    }
                    progress(done, total);
                }
            });
        }
    });

    let cancelled = cancel.load(Ordering::Relaxed);
    let mut hosts = hosts.lock().expect("hosts mutex").clone();
    hosts.sort_by_key(|h| u32::from(h.ip));
    ScanSummary {
        total,
        probed: probed.load(Ordering::Relaxed),
        hosts,
        cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(ip: [u8; 4], mask: [u8; 4]) -> NetInterface {
        let ip = Ipv4Addr::from(ip);
        let netmask = Ipv4Addr::from(mask);
        let broadcast = Ipv4Addr::from(u32::from(ip) | !u32::from(netmask));
        NetInterface {
            name: "test0".into(),
            ip,
            netmask,
            broadcast,
        }
    }

    #[test]
    fn scope_guard_covers_edges() {
        let i = iface([192, 168, 1, 20], [255, 255, 255, 0]);
        assert!(is_allowed_target(&i, Ipv4Addr::new(192, 168, 1, 1)));
        assert!(is_allowed_target(&i, Ipv4Addr::new(192, 168, 1, 254)));
        assert!(!is_allowed_target(&i, Ipv4Addr::new(192, 168, 1, 20))); // self
        assert!(!is_allowed_target(&i, Ipv4Addr::new(192, 168, 1, 0)));
        assert!(!is_allowed_target(&i, Ipv4Addr::new(192, 168, 1, 255)));
        assert!(!is_allowed_target(&i, Ipv4Addr::new(192, 168, 2, 1)));
        assert!(!is_allowed_target(&i, Ipv4Addr::new(127, 0, 0, 1)));
        assert!(!is_allowed_target(&i, Ipv4Addr::new(224, 0, 0, 1)));
        assert!(!is_allowed_target(&i, Ipv4Addr::new(8, 8, 8, 8)));
    }

    #[test]
    fn candidates_skip_self_and_broadcast() {
        let i = iface([192, 168, 1, 20], [255, 255, 255, 0]);
        let c = candidate_hosts(&i);
        assert_eq!(c.len(), 253);
        assert!(!c.contains(&Ipv4Addr::new(192, 168, 1, 20)));
        assert!(!c.contains(&Ipv4Addr::new(192, 168, 1, 255)));
        assert!(!c.contains(&Ipv4Addr::new(192, 168, 1, 0)));
        assert!(c.contains(&Ipv4Addr::new(192, 168, 1, 1)));
    }

    #[test]
    fn wide_subnet_is_capped_to_slash22_block() {
        let i = iface([10, 0, 4, 20], [255, 252, 0, 0]); // /14
        let c = candidate_hosts(&i);
        assert!(c.len() <= MAX_HOSTS);
        assert!(c.iter().all(|ip| {
            let o = ip.octets();
            o[0] == 10 && o[1] == 0 && (o[2] & 0xFC) == 4
        }));
        assert!(!c.contains(&Ipv4Addr::new(10, 0, 4, 20)));
    }

    #[test]
    fn probe_hints() {
        assert_eq!(RadarHost::hint_for_port(443), Some("Web interface"));
        assert_eq!(RadarHost::hint_for_port(445), Some("File sharing hints"));
        assert_eq!(RadarHost::hint_for_port(631), Some("Printer hints"));
        assert_eq!(RadarHost::hint_for_port(22), None);
    }
}

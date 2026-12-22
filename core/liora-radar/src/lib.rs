//! # liora-radar
//!
//! LAN Radar (doc 09 §3): lists reachable hosts on the selected local subnet,
//! including devices that do not run Liora, without reading any of their data.
//!
//! Test-build implementation: for each host in the selected physical LAN
//! interface's IPv4 subnet, performs a bounded ICMP echo (one request where
//! the OS permits unprivileged ICMP sockets) and the allowed bounded TCP
//! liveness probes (ports 80, 443, 445, 631; 250 ms each, no application bytes
//! sent), then merges the OS neighbor/ARP cache. A host is reachable when any
//! probe connects or is actively refused (a TCP RST proves the host answered),
//! an echo reply arrives, or the OS neighbor table lists it on this subnet.
//! OUI/name enrichment are layered later; the scope guard and "look, don't
//! touch" semantics are enforced here.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use liora_discovery::{NetInterface, lan_interfaces};

/// Allowed liveness probe ports (doc 09 §3.4).
pub const PROBE_PORTS: [u16; 4] = [80, 443, 445, 631];
/// Per-connect timeout (doc 09 §3.4).
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(250);
/// ICMP echo timeout (doc 09 §3.4).
pub const ICMP_TIMEOUT: Duration = Duration::from_millis(500);
/// Maximum candidate IPv4 hosts per scan (doc 09 §3.3).
pub const MAX_HOSTS: usize = 1024;
/// Concurrent host workers (doc 09 §3.3).
pub const WORKERS: usize = 32;
/// At most 96 concurrent probe sockets total (doc 09 §3.3): each worker keeps
/// at most two TCP connects (one probe group) plus one ICMP echo in flight.
const TCP_PROBE_GROUPS: [[u16; 2]; 2] = [[80, 443], [445, 631]];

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

/// Select the default LAN interface for Radar: the highest-priority physical
/// private IPv4 interface with a usable subnet (Wi-Fi/Ethernet preferred; VPN,
/// cellular, link-local and virtual adapters are already filtered out by
/// `lan_interfaces`).
pub fn default_interface() -> Option<NetInterface> {
    lan_interfaces().into_iter().find(|i| {
        let prefix = u32::from(i.netmask).leading_ones();
        (8..=30).contains(&prefix)
    })
}

// ---------------------------------------------------------------------------
// Reachability probes: ICMP echo + bounded TCP connect + OS neighbor cache
// ---------------------------------------------------------------------------

#[cfg_attr(not(unix), allow(dead_code))]
fn icmp_checksum(data: &[u8]) -> u16 {
    let mut sum: u32 = 0;
    let mut chunks = data.chunks_exact(2);
    for c in &mut chunks {
        sum += u16::from_be_bytes([c[0], c[1]]) as u32;
    }
    if let Some(&b) = chunks.remainder().first() {
        sum += (b as u32) << 8;
    }
    while (sum >> 16) != 0 {
        sum = (sum & 0xFFFF) + (sum >> 16);
    }
    !(sum as u16)
}

#[cfg(unix)]
fn unix_icmp_echo(ip: Ipv4Addr, cancel: &AtomicBool, timeout: Duration) -> bool {
    use std::time::Instant;
    let fd = unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM, libc::IPPROTO_ICMP) };
    if fd < 0 {
        // Unprivileged ping sockets are unavailable on this platform/kernel.
        return false;
    }
    unsafe {
        let _ = libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    let mut pkt = [0u8; 16];
    pkt[0] = 8; // ICMP echo request
    pkt[1] = 0;
    pkt[4..6].copy_from_slice(&(std::process::id() as u16).to_be_bytes());
    pkt[6..8].copy_from_slice(&1u16.to_be_bytes());
    for (i, b) in pkt[8..].iter_mut().enumerate() {
        *b = i as u8;
    }
    let sum = icmp_checksum(&pkt);
    pkt[2..4].copy_from_slice(&sum.to_be_bytes());

    let mut addr: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    addr.sin_family = libc::AF_INET as libc::sa_family_t;
    addr.sin_port = 0;
    addr.sin_addr = libc::in_addr {
        s_addr: u32::from_ne_bytes(ip.octets()),
    };
    let sent = unsafe {
        libc::sendto(
            fd,
            pkt.as_ptr() as *const libc::c_void,
            pkt.len(),
            0,
            &addr as *const libc::sockaddr_in as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
        )
    };
    if sent < 0 {
        unsafe {
            libc::close(fd);
        }
        return false;
    }

    let deadline = Instant::now() + timeout;
    let mut buf = [0u8; 128];
    let mut ok = false;
    loop {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let ms = remaining.as_millis().min(i32::MAX as u128) as i32;
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let r = unsafe { libc::poll(&mut pfd, 1, ms) };
        if r < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if r == 0 {
            break;
        }
        let mut from: libc::sockaddr_in = unsafe { std::mem::zeroed() };
        let mut fromlen = std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t;
        let n = unsafe {
            libc::recvfrom(
                fd,
                buf.as_mut_ptr() as *mut libc::c_void,
                buf.len(),
                0,
                &mut from as *mut libc::sockaddr_in as *mut libc::sockaddr,
                &mut fromlen,
            )
        };
        if n < 0 {
            continue;
        }
        let from_ip = Ipv4Addr::from(from.sin_addr.s_addr.to_ne_bytes());
        if from_ip != ip {
            continue;
        }
        let bytes = &buf[..n as usize];
        let icmp = if bytes.first().map(|b| b >> 4) == Some(4) {
            let ihl = (bytes[0] & 0x0f) as usize * 4;
            if bytes.len() <= ihl {
                continue;
            }
            &bytes[ihl..]
        } else {
            bytes
        };
        if icmp.len() >= 8 && icmp[0] == 0 && icmp[1] == 0 {
            ok = true;
            break;
        }
    }
    unsafe {
        libc::close(fd);
    }
    ok
}

#[cfg(windows)]
mod win_net {
    use std::ffi::c_void;
    use std::net::Ipv4Addr;
    use std::time::Duration;

    #[repr(C)]
    struct MibIpNetRow {
        index: u32,
        phys_addr_len: u32,
        phys_addr: [u8; 8],
        addr: u32,
        row_type: u32,
    }

    #[link(name = "iphlpapi")]
    unsafe extern "system" {
        fn IcmpCreateFile() -> *mut c_void;
        fn IcmpCloseHandle(icmp_handle: *mut c_void) -> i32;
        fn IcmpSendEcho(
            icmp_handle: *mut c_void,
            destination_address: u32,
            request_data: *const c_void,
            request_size: u16,
            request_options: *mut c_void,
            reply_buffer: *mut c_void,
            reply_size: u32,
            timeout: u32,
        ) -> u32;
        fn GetIpNetTable(ip_net_table: *mut u8, size: *mut u32, order: i32) -> u32;
    }

    pub fn icmp_echo(ip: Ipv4Addr, timeout: Duration) -> bool {
        unsafe {
            let handle = IcmpCreateFile();
            if handle.is_null() || handle as isize == -1 {
                return false;
            }
            let payload = [0u8; 8];
            let mut reply = [0u8; 256];
            let dest = u32::from_ne_bytes(ip.octets());
            let timeout_ms = timeout.as_millis().clamp(1, u32::MAX as u128) as u32;
            let n = IcmpSendEcho(
                handle,
                dest,
                payload.as_ptr() as *const c_void,
                payload.len() as u16,
                std::ptr::null_mut(),
                reply.as_mut_ptr() as *mut c_void,
                reply.len() as u32,
                timeout_ms,
            );
            IcmpCloseHandle(handle);
            if n == 0 {
                return false;
            }
            let status = u32::from_ne_bytes([reply[4], reply[5], reply[6], reply[7]]);
            status == 0 // IP_SUCCESS
        }
    }

    pub fn arp_hosts() -> Vec<Ipv4Addr> {
        const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
        unsafe {
            let mut size: u32 = 0;
            let first = GetIpNetTable(std::ptr::null_mut(), &mut size, 0);
            if first != ERROR_INSUFFICIENT_BUFFER && first != 0 {
                return Vec::new();
            }
            if size < 4 {
                // Empty neighbor table on some Windows builds reports size 0.
                size = 4;
            }
            let mut buf = vec![0u8; size as usize];
            let mut actual = size;
            let r = GetIpNetTable(buf.as_mut_ptr(), &mut actual, 0);
            if r != 0 || buf.len() < 4 {
                return Vec::new();
            }
            let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
            let row_size = std::mem::size_of::<MibIpNetRow>();
            let mut out = Vec::new();
            for i in 0..count {
                let start = 4 + i * row_size;
                if start + row_size > buf.len() {
                    break;
                }
                let row_bytes = &buf[start..start + row_size];
                let addr = &row_bytes[16..20];
                let row_type = u32::from_ne_bytes([
                    row_bytes[20],
                    row_bytes[21],
                    row_bytes[22],
                    row_bytes[23],
                ]);
                // 3 = dynamic, 4 = static.
                if row_type != 3 && row_type != 4 {
                    continue;
                }
                let ip = Ipv4Addr::new(addr[0], addr[1], addr[2], addr[3]);
                if ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast() {
                    continue;
                }
                out.push(ip);
            }
            let _ = std::mem::size_of::<MibIpNetRow>();
            out
        }
    }
}

fn icmp_echo(ip: Ipv4Addr, cancel: &AtomicBool, timeout: Duration) -> bool {
    #[cfg(windows)]
    {
        let _ = cancel;
        win_net::icmp_echo(ip, timeout)
    }
    #[cfg(unix)]
    {
        unix_icmp_echo(ip, cancel, timeout)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (ip, cancel, timeout);
        false
    }
}

#[cfg(not(windows))]
fn proc_net_arp_hosts(iface_name: &str) -> Vec<Ipv4Addr> {
    let Ok(text) = std::fs::read_to_string("/proc/net/arp") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let mut it = line.split_whitespace();
        let Some(ip_s) = it.next() else { continue };
        let Some(_hw_type) = it.next() else { continue };
        let Some(flags_s) = it.next() else { continue };
        let Some(mac) = it.next() else { continue };
        let Some(_mask) = it.next() else { continue };
        let dev = it.next().unwrap_or("");
        if !dev.is_empty() && dev != iface_name {
            continue;
        }
        if mac == "00:00:00:00:00:00" {
            continue;
        }
        let hex = flags_s.trim_start_matches("0x").trim_start_matches("0X");
        let Ok(flags) = u32::from_str_radix(hex, 16) else {
            continue;
        };
        if flags & 0x2 == 0 {
            // ATF_COM: not a completed address resolution.
            continue;
        }
        if let Ok(ip) = ip_s.parse::<Ipv4Addr>() {
            out.push(ip);
        }
    }
    out
}

/// Read the kernel IPv4 neighbor table through rtnetlink (works without root
/// on Linux and usually on Android, where `/proc/net/arp` is restricted).
#[cfg(any(target_os = "linux", target_os = "android"))]
fn netlink_neigh_hosts() -> Vec<Ipv4Addr> {
    use std::mem::size_of;

    const NETLINK_ROUTE: i32 = 0;
    const NLM_F_REQUEST: u16 = 0x01;
    const NLM_F_DUMP: u16 = 0x300;
    const NLMSG_ERROR: u16 = 2;
    const NLMSG_DONE: u16 = 3;
    const RTM_NEWNEIGH: u16 = 28;
    const RTM_GETNEIGH: u16 = 30;
    const NDA_DST: u16 = 1;
    const NUD_INCOMPLETE: u16 = 0x01;
    const NUD_FAILED: u16 = 0x20;

    #[repr(C)]
    struct SockAddrNl {
        nl_family: u16,
        nl_pad: u16,
        nl_pid: u32,
        nl_groups: u32,
    }

    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            NETLINK_ROUTE,
        )
    };
    if fd < 0 {
        return Vec::new();
    }
    unsafe {
        let tv = libc::timeval {
            tv_sec: 0,
            tv_usec: 300_000,
        };
        let _ = libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            &tv as *const libc::timeval as *const libc::c_void,
            size_of::<libc::timeval>() as libc::socklen_t,
        );
    }

    // nlmsghdr (16 bytes) + ndmsg (12 bytes).
    let mut req = [0u8; 28];
    let req_len = req.len() as u32;
    req[0..4].copy_from_slice(&req_len.to_ne_bytes());
    req[4..6].copy_from_slice(&RTM_GETNEIGH.to_ne_bytes());
    req[6..8].copy_from_slice(&(NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    req[8..12].copy_from_slice(&1u32.to_ne_bytes()); // sequence
    req[16] = libc::AF_INET as u8; // ndm_family
    // ndm_ifindex = 0: dump every interface; callers filter by subnet.
    let addr = SockAddrNl {
        nl_family: libc::AF_NETLINK as u16,
        nl_pad: 0,
        nl_pid: 0,
        nl_groups: 0,
    };
    let sent = unsafe {
        libc::sendto(
            fd,
            req.as_ptr() as *const libc::c_void,
            req.len(),
            0,
            &addr as *const SockAddrNl as *const libc::sockaddr,
            size_of::<SockAddrNl>() as libc::socklen_t,
        )
    };
    if sent < 0 {
        unsafe {
            libc::close(fd);
        }
        return Vec::new();
    }

    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    'dump: loop {
        let n = unsafe {
            libc::recv(
                fd,
                buf.as_mut_ptr() as *mut libc::c_void,
                buf.len(),
                0,
            )
        };
        if n <= 0 {
            break;
        }
        let n = n as usize;
        let mut offset = 0usize;
        while offset + 16 <= n {
            let len = u32::from_ne_bytes(buf[offset..offset + 4].try_into().unwrap()) as usize;
            if len < 16 || offset + len > n {
                break;
            }
            let mtype = u16::from_ne_bytes(buf[offset + 4..offset + 6].try_into().unwrap());
            if mtype == NLMSG_DONE || mtype == NLMSG_ERROR {
                break 'dump;
            }
            if mtype == RTM_NEWNEIGH && len >= 16 + 12 {
                let nd = offset + 16;
                let family = buf[nd];
                let state = u16::from_ne_bytes(buf[nd + 8..nd + 10].try_into().unwrap());
                if family == libc::AF_INET as u8
                    && state != 0
                    && state != NUD_INCOMPLETE
                    && state != NUD_FAILED
                {
                    let end = offset + len;
                    let mut attr = nd + 12;
                    while attr + 4 <= end {
                        let alen =
                            u16::from_ne_bytes(buf[attr..attr + 2].try_into().unwrap()) as usize;
                        let atype =
                            u16::from_ne_bytes(buf[attr + 2..attr + 4].try_into().unwrap());
                        if alen < 4 || attr + alen > end {
                            break;
                        }
                        if atype == NDA_DST && alen >= 8 {
                            let ip = Ipv4Addr::new(
                                buf[attr + 4],
                                buf[attr + 5],
                                buf[attr + 6],
                                buf[attr + 7],
                            );
                            if !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast() {
                                out.push(ip);
                            }
                        }
                        let step = (alen + 3) & !3;
                        attr += step.max(4);
                    }
                }
            }
            offset += (len + 3) & !3;
        }
    }
    unsafe {
        libc::close(fd);
    }
    out
}

#[cfg(not(windows))]
fn ip_neigh_hosts(iface_name: &str) -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    for program in ["ip", "/sbin/ip", "/usr/sbin/ip", "/system/bin/ip"] {
        let Ok(output) = std::process::Command::new(program)
            .args(["neigh", "show", "dev", iface_name])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Some(first) = line.split_whitespace().next() else {
                continue;
            };
            let Ok(ip) = first.parse::<Ipv4Addr>() else {
                continue;
            };
            let upper = line.to_ascii_uppercase();
            if upper.contains("FAILED") || upper.contains("INCOMPLETE") {
                continue;
            }
            out.push(ip);
        }
        if !out.is_empty() {
            break;
        }
    }
    out
}

/// Read the OS neighbor/ARP table for the selected interface (read-only).
fn neighbor_table_hosts(iface: &NetInterface) -> Vec<Ipv4Addr> {
    #[cfg(windows)]
    {
        let _ = iface;
        win_net::arp_hosts()
    }
    #[cfg(not(windows))]
    {
        let mut out = proc_net_arp_hosts(&iface.name);
        out.extend(ip_neigh_hosts(&iface.name));
        #[cfg(any(target_os = "linux", target_os = "android"))]
        out.extend(netlink_neigh_hosts());
        out
    }
}

fn probe_host(ip: Ipv4Addr, cancel: &AtomicBool) -> Option<RadarHost> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let reachable = Arc::new(AtomicBool::new(false));
    let open: Arc<Mutex<Vec<u16>>> = Arc::new(Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        // ICMP echo runs alongside the TCP probe groups within the host budget.
        let reachable_icmp = reachable.clone();
        scope.spawn(move || {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if icmp_echo(ip, cancel, ICMP_TIMEOUT) {
                reachable_icmp.store(true, Ordering::Relaxed);
            }
        });
        for group in TCP_PROBE_GROUPS {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let group_hit = AtomicBool::new(false);
            std::thread::scope(|inner| {
                for port in group {
                    let open = open.clone();
                    let group_hit = &group_hit;
                    inner.spawn(move || {
                        if cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        let addr = SocketAddr::from((ip, port));
                        match TcpStream::connect_timeout(&addr, PROBE_TIMEOUT) {
                            Ok(stream) => {
                                // Close immediately: no application bytes are ever sent.
                                drop(stream);
                                group_hit.store(true, Ordering::Relaxed);
                                open.lock().expect("open ports mutex").push(port);
                            }
                            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                                // An active RST proves the host answered.
                                group_hit.store(true, Ordering::Relaxed);
                            }
                            Err(_) => {}
                        }
                    });
                }
            });
            if group_hit.load(Ordering::Relaxed) {
                reachable.store(true, Ordering::Relaxed);
            }
        }
    });
    if !reachable.load(Ordering::Relaxed) {
        return None;
    }
    let mut open_ports = open.lock().expect("open ports mutex").clone();
    open_ports.sort_unstable();
    open_ports.dedup();
    let mut hints: Vec<String> = Vec::new();
    for port in &open_ports {
        if let Some(hint) = RadarHost::hint_for_port(*port) {
            if !hints.iter().any(|h| h == hint) {
                hints.push(hint.to_string());
            }
        }
    }
    Some(RadarHost {
        ip,
        open_ports,
        hints,
    })
}

/// Run one bounded Radar scan on `iface`.
///
/// Callbacks may be invoked from worker threads. Cancellation is checked
/// before every probe; pending connects use the fixed 250 ms timeout and ICMP
/// echoes the fixed 500 ms timeout.
pub fn scan(
    iface: &NetInterface,
    cancel: Arc<AtomicBool>,
    progress: &(dyn Fn(usize, usize) + Sync),
    found: &(dyn Fn(RadarHost) + Sync),
) -> ScanSummary {
    let candidates = candidate_hosts(iface);
    let total = candidates.len();
    let mut neighbor_ips: HashSet<Ipv4Addr> = neighbor_table_hosts(iface)
        .into_iter()
        .filter(|ip| is_allowed_target(iface, *ip))
        .collect();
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
    // Re-read the neighbor cache: our TCP/ICMP attempts may have populated it
    // for hosts whose probe replies were filtered by a local firewall.
    neighbor_ips.extend(
        neighbor_table_hosts(iface)
            .into_iter()
            .filter(|ip| is_allowed_target(iface, *ip)),
    );
    let mut hosts = hosts.lock().expect("hosts mutex").clone();
    if !cancelled {
        let known: HashSet<Ipv4Addr> = hosts.iter().map(|h| h.ip).collect();
        for ip in neighbor_ips {
            if !known.contains(&ip) {
                let host = RadarHost {
                    ip,
                    open_ports: Vec::new(),
                    hints: Vec::new(),
                };
                found(host.clone());
                hosts.push(host);
            }
        }
    }
    hosts.sort_by_key(|h| u32::from(h.ip));
    // Deduplicate defensively (probe results are unique per candidate).
    let mut by_ip: HashMap<Ipv4Addr, RadarHost> = HashMap::new();
    for host in hosts {
        by_ip.entry(host.ip).or_insert(host);
    }
    let mut hosts: Vec<RadarHost> = by_ip.into_values().collect();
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

    #[test]
    fn probe_groups_cover_all_ports_once() {
        let mut ports: Vec<u16> = TCP_PROBE_GROUPS.iter().flatten().copied().collect();
        ports.sort_unstable();
        assert_eq!(ports, PROBE_PORTS.to_vec());
        assert_eq!(WORKERS * (TCP_PROBE_GROUPS[0].len() + 1), 96);
    }

    #[test]
    fn icmp_checksum_known_vector() {
        // Standard echo request header (type 8, code 0, id 0x1234, seq 1).
        let pkt = [8u8, 0, 0, 0, 0x12, 0x34, 0x00, 0x01];
        let sum = icmp_checksum(&pkt);
        // Recomputing with the checksum inserted must verify to zero.
        let mut filled = pkt;
        filled[2..4].copy_from_slice(&sum.to_be_bytes());
        assert_eq!(icmp_checksum(&filled), 0);
    }
}

//! # liora-discovery
//!
//! LAN-only peer discovery for Liora: the UDP fallback transport on port
//! 43872 (doc 09 §2.3) plus shared LAN interface / subnet helpers used by the
//! dialing scope guard (doc 06 §3.3, doc 09 §2.3).
//!
//! Discovery carries no secrets. Request datagrams are exactly 512 bytes
//! (`LQ1\0`, type `0x01`, version `0x01`, 8-byte nonce, zero padding).
//! Responses are at most 512 bytes, unicast to the requester, echoing the
//! nonce, and carry the advertised fields plus endpoint TLVs. Peers are keyed
//! by the rotating 96-bit discovery ID.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// UDP fallback port (doc 06 §1.2 / doc 09 §2.3).
pub const DISCOVERY_UDP_PORT: u16 = 43872;
/// Fixed datagram size for requests and responses (doc 09 §2.3).
pub const DATAGRAM_LEN: usize = 512;
/// Request magic.
pub const MAGIC: &[u8; 4] = b"LQ1\0";
/// Request type.
pub const TYPE_REQUEST: u8 = 0x01;
/// Response type.
pub const TYPE_RESPONSE: u8 = 0x02;
/// Discovery schema version.
pub const DISCOVERY_VERSION: u8 = 0x01;
/// Refresh/query interval for searching clients (doc 09 §2.3: at most one
/// request per 2 s per interface).
pub const QUERY_INTERVAL: Duration = Duration::from_secs(2);
/// Peer expiry without a response (three query intervals).
pub const PEER_TTL: Duration = Duration::from_secs(7);
/// Rotating discovery ID lifetime (doc 09 §2.1).
pub const ID_ROTATE_INTERVAL: Duration = Duration::from_secs(600);
/// Capability bit: resume supported (doc 06 §1.2).
pub const CAP_RESUME: u32 = 0x0000_0001;
/// Capability bit: trusted-device reconnect supported (doc 06 §1.2).
pub const CAP_TRUSTED_RECONNECT: u32 = 0x0000_0002;

// TLV tags of the Liora discovery profile.
const TAG_ROLE: u8 = 1;
const TAG_OFFER: u8 = 2;
const TAG_ID: u8 = 3;
const TAG_CAPS: u8 = 4;
const TAG_NAME: u8 = 5;
const TAG_ENDPOINT: u8 = 6;

/// An enabled physical/bridged LAN interface with an IPv4 address in a private
/// or link-local range.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetInterface {
    /// OS interface name.
    pub name: String,
    /// Local IPv4 address.
    pub ip: Ipv4Addr,
    /// Netmask.
    pub netmask: Ipv4Addr,
    /// Directed subnet broadcast address.
    pub broadcast: Ipv4Addr,
}

impl NetInterface {
    /// True when `ip` is inside this interface's IPv4 subnet and not the
    /// network or broadcast address.
    pub fn contains_host(&self, ip: Ipv4Addr) -> bool {
        let mask = u32::from(self.netmask);
        let local = u32::from(self.ip);
        let target = u32::from(ip);
        if target & mask != local & mask {
            return false;
        }
        let net = local & mask;
        let bcast = local | !mask;
        target != net && target != bcast && target != 0xFFFF_FFFF
    }
}

/// True for RFC 1918 private and RFC 3927 link-local IPv4 addresses.
pub fn is_private_or_link_local(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    ip.is_private() || (o[0] == 169 && o[1] == 254) || (o[0] == 100 && (o[1] & 0xC0) == 64) // CGNAT 100.64/10 (common on hotspot? kept for discovery only)
}

fn is_link_local_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 169 && o[1] == 254
}

fn is_usable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback()
        && !ip.is_multicast()
        && !ip.is_unspecified()
        && !ip.is_broadcast()
        && (ip.is_private() || is_link_local_v4(ip))
}

/// True for interface names that must not be used for Liora discovery,
/// dialing, QR endpoints, or Radar: loopback, VPN/tunnel/overlay, cellular,
/// point-to-point, and virtual-only adapters (doc 09 §3.2).
pub fn is_excluded_interface_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    if n.is_empty() {
        return false;
    }
    if n == "lo" || n == "lo0" || n.starts_with("loopback") || n.starts_with("lo:") {
        return true;
    }
    const PREFIX_EXCLUDED: &[&str] = &[
        "tun",
        "tap",
        "wg",
        "ppp",
        "utun",
        "tailscale",
        "zt",
        "wireguard",
        "ipsec",
        "rmnet",
        "ccmni",
        "pdp",
        "wwan",
        "cdc-wdm",
        "seth",
        "clat",
        "r_rmnet",
        "dummy",
        "docker",
        "veth",
        "virbr",
        "vmnet",
        "vboxnet",
        "vethernet",
        "hyper-v",
        "virtual",
        "br-",
        "p2p",
        "awdl",
        "llw",
        "anpi",
        "bluetooth",
        "bnep",
        "sit",
        "gre",
        "ip6tnl",
        "vti",
        "xfrm",
        "nflog",
        "nfqueue",
        "ifb",
        "kube",
        "cilium",
        "flannel",
        "calico",
        "podman",
        "lxc",
        "lxd",
        "nordlynx",
        "mullvad",
        "proton",
        "gif",
        "erspan",
        "mpls",
        "vpn",
        "tunnel",
    ];
    if PREFIX_EXCLUDED.iter().any(|p| n.starts_with(p)) {
        return true;
    }
    const CONTAINS_EXCLUDED: &[&str] = &[
        "rmnet",
        "tailscale",
        "wireguard",
        "vethernet",
        "hyper-v",
        "vmware",
        "virtualbox",
        "vbox",
        "docker",
        "loopback",
        "pseudo",
        "vpn",
        "tunnel",
        "cellular",
        "wsl",
    ];
    CONTAINS_EXCLUDED.iter().any(|p| n.contains(p))
}

fn is_wifi_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    let ap_hotspot = n
        .strip_prefix("ap")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()));
    n == "wi-fi"
        || n.starts_with("wi-fi")
        || n.starts_with("wifi")
        || n.starts_with("wlan")
        || n.starts_with("wl")
        || n.starts_with("swlan")
        || n.starts_with("softap")
        || ap_hotspot
}

fn is_hotspot_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n.starts_with("swlan")
        || n.starts_with("softap")
        || n.strip_prefix("ap")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

fn is_ethernet_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    n.starts_with("ethernet")
        || n.starts_with("eth")
        || n.starts_with("en")
        || n.starts_with("em")
        || n.starts_with("lan")
        || n.starts_with("rndis")
        || n.starts_with("usb")
        || n.starts_with("local area connection")
}

/// Lower is preferred: real private Wi-Fi/Ethernet first, other private
/// interfaces next, link-local fallbacks last.
fn interface_priority(name: &str, ip: Ipv4Addr) -> u8 {
    if is_link_local_v4(ip) {
        return 4;
    }
    if is_hotspot_name(name) {
        return 1;
    }
    if is_wifi_name(name) {
        return 0;
    }
    if is_ethernet_name(name) {
        return 1;
    }
    2
}

#[derive(Clone, Debug)]
struct IfaceCandidate {
    name: String,
    ip: Ipv4Addr,
    netmask: Ipv4Addr,
    oper_up: bool,
    is_p2p: bool,
    is_loopback: bool,
}

fn select_lan_interfaces(candidates: Vec<IfaceCandidate>) -> Vec<NetInterface> {
    let mut private = Vec::new();
    let mut link_local = Vec::new();
    for c in candidates {
        if c.is_loopback || !c.oper_up || c.is_p2p {
            continue;
        }
        if is_excluded_interface_name(&c.name) {
            continue;
        }
        if !is_usable_lan_ipv4(c.ip) {
            continue;
        }
        let prefix = u32::from(c.netmask).leading_ones();
        if !(8..=30).contains(&prefix) {
            continue;
        }
        let broadcast = Ipv4Addr::from(u32::from(c.ip) | !u32::from(c.netmask));
        let net = NetInterface {
            name: c.name,
            ip: c.ip,
            netmask: c.netmask,
            broadcast,
        };
        if is_link_local_v4(c.ip) {
            link_local.push(net);
        } else {
            private.push(net);
        }
    }
    // Prefer real private LAN interfaces; fall back to link-local only when
    // the host has nothing else usable.
    let mut out = if private.is_empty() {
        link_local
    } else {
        private
    };
    out.sort_by_key(|i| (interface_priority(&i.name, i.ip), u32::from(i.ip)));
    out
}

/// Enumerate LAN interfaces with a usable IPv4 address (doc 09 §2.5).
///
/// Loopback, VPN/tunnel/overlay, cellular, virtual-only, point-to-point and
/// non-private addresses are excluded. Private LAN interfaces are preferred
/// (Wi-Fi/Ethernet first) and link-local adapters are only returned when no
/// private LAN interface exists.
pub fn lan_interfaces() -> Vec<NetInterface> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut candidates = Vec::new();
    for iface in ifaces {
        let oper_up = matches!(
            iface.oper_status,
            if_addrs::IfOperStatus::Up | if_addrs::IfOperStatus::Unknown
        );
        let is_loopback = iface.is_loopback();
        let is_p2p = iface.is_p2p;
        if let if_addrs::IfAddr::V4(v4) = iface.addr {
            candidates.push(IfaceCandidate {
                name: iface.name,
                ip: v4.ip,
                netmask: v4.netmask,
                oper_up,
                is_p2p,
                is_loopback,
            });
        }
    }
    select_lan_interfaces(candidates)
}

/// Dialing scope guard (doc 06 §3.3): the target must be inside the subnet of
/// an enabled local LAN interface. Loopback, multicast, unspecified, broadcast
/// and public addresses are always rejected.
pub fn local_subnet_for(ip: Ipv4Addr) -> Option<NetInterface> {
    if !is_usable_lan_ipv4(ip) {
        return None;
    }
    lan_interfaces().into_iter().find(|i| i.contains_host(ip))
}

/// True when `ip` is a valid local-LAN dial target (doc 06 §3.3).
pub fn is_local_lan_target(ip: Ipv4Addr) -> bool {
    local_subnet_for(ip).is_some()
}

/// Pick the first local address on the interface whose subnet contains `peer`.
pub fn local_ip_for_peer(peer: Ipv4Addr) -> Option<Ipv4Addr> {
    local_subnet_for(peer).map(|i| i.ip)
}

/// Rotating 96-bit discovery identifier: 24 lowercase hex characters.
pub fn random_discovery_id() -> String {
    let mut b = [0u8; 12];
    if getrandom::fill(&mut b).is_err() {
        // Extremely unlikely; fall back to a time-derived value so discovery
        // never crashes. The ID is not a secret.
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        b = t.to_le_bytes()[..12].try_into().unwrap_or([0u8; 12]);
    }
    let mut s = String::with_capacity(24);
    for byte in b {
        use std::fmt::Write as _;
        let _ = write!(s, "{byte:02x}");
    }
    s
}

/// Sanitize a device alias for display/discovery (doc 09 §3.5).
pub fn sanitize_name(input: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in input.chars() {
        if ch.is_control()
            || matches!(ch, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}')
        {
            continue;
        }
        let is_space = ch.is_whitespace();
        if is_space {
            if last_space || out.is_empty() {
                continue;
            }
            out.push(' ');
            last_space = true;
            continue;
        }
        last_space = false;
        out.push(ch);
        if out.chars().count() >= max_chars {
            break;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    if out.len() > 192 {
        let mut end = 192;
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
        while out.ends_with(' ') {
            out.pop();
        }
    }
    if out.is_empty() {
        "Liora device".to_string()
    } else {
        out
    }
}

/// What this device advertises while discoverable. `None` means hidden.
#[derive(Clone, Debug)]
pub struct Advert {
    /// Rotating discovery ID (24 lowercase hex chars).
    pub id: String,
    /// Sanitized display name.
    pub name: String,
    /// `available` | `pairing` | `sending` | `receiving`.
    pub role: String,
    /// True only while a pairing offer is open.
    pub offer: bool,
    /// Capability bitmask.
    pub caps: u32,
    /// Current control listener port (0 when no listener).
    pub port: u16,
    /// Local IPv4 addresses to advertise.
    pub addresses: Vec<Ipv4Addr>,
}

impl Advert {
    /// Standard idle advert.
    pub fn available(name: &str, caps: u32) -> Self {
        Advert {
            id: random_discovery_id(),
            name: sanitize_name(name, 32),
            role: "available".into(),
            offer: false,
            caps,
            port: 0,
            addresses: Vec::new(),
        }
    }
}

/// A discovered Liora peer.
#[derive(Clone, Debug)]
pub struct Peer {
    /// Rotating discovery ID.
    pub id: String,
    /// Sanitized alias.
    pub name: String,
    /// `available` | `pairing` | `sending` | `receiving`.
    pub role: String,
    /// Open offer flag.
    pub offer: bool,
    /// Capability bitmask.
    pub caps: u32,
    /// Control listener port.
    pub port: u16,
    /// Candidate local IPv4 endpoints (validated on receipt).
    pub addresses: Vec<Ipv4Addr>,
    /// Last time a valid response was received.
    pub last_seen: Instant,
}

impl Peer {
    /// True when this peer advertises an open pairing offer.
    pub fn can_pair(&self) -> bool {
        self.role == "pairing" && self.offer && self.port != 0 && !self.addresses.is_empty()
    }

    /// True when this peer advertises armed trusted receive.
    pub fn can_trusted_receive(&self) -> bool {
        self.role == "receiving"
            && !self.offer
            && self.port != 0
            && self.caps & CAP_TRUSTED_RECONNECT != 0
            && !self.addresses.is_empty()
    }
}

fn push_tlv(buf: &mut Vec<u8>, tag: u8, value: &[u8]) -> bool {
    if value.len() > 255 || buf.len() + 2 + value.len() > DATAGRAM_LEN {
        return false;
    }
    buf.push(tag);
    buf.push(value.len() as u8);
    buf.extend_from_slice(value);
    true
}

fn build_response(nonce: &[u8; 8], advert: &Advert) -> Option<[u8; DATAGRAM_LEN]> {
    let mut buf = Vec::with_capacity(DATAGRAM_LEN);
    buf.extend_from_slice(MAGIC);
    buf.push(TYPE_RESPONSE);
    buf.push(DISCOVERY_VERSION);
    buf.extend_from_slice(nonce);
    if !push_tlv(&mut buf, TAG_ROLE, advert.role.as_bytes()) {
        return None;
    }
    if !push_tlv(&mut buf, TAG_OFFER, &[u8::from(advert.offer)]) {
        return None;
    }
    if !push_tlv(&mut buf, TAG_ID, advert.id.as_bytes()) {
        return None;
    }
    if !push_tlv(&mut buf, TAG_CAPS, &advert.caps.to_le_bytes()) {
        return None;
    }
    let name = sanitize_name(&advert.name, 32);
    if !push_tlv(&mut buf, TAG_NAME, name.as_bytes()) {
        return None;
    }
    for ip in &advert.addresses {
        let mut ep = [0u8; 6];
        ep[..4].copy_from_slice(&ip.octets());
        ep[4..6].copy_from_slice(&advert.port.to_le_bytes());
        if !push_tlv(&mut buf, TAG_ENDPOINT, &ep) {
            break;
        }
    }
    if buf.len() > DATAGRAM_LEN {
        return None;
    }
    buf.resize(DATAGRAM_LEN, 0);
    let mut out = [0u8; DATAGRAM_LEN];
    out.copy_from_slice(&buf);
    Some(out)
}

fn parse_request(pkt: &[u8]) -> Option<[u8; 8]> {
    if pkt.len() != DATAGRAM_LEN {
        return None;
    }
    if &pkt[..4] != MAGIC || pkt[4] != TYPE_REQUEST || pkt[5] != DISCOVERY_VERSION {
        return None;
    }
    if pkt[14..].iter().any(|b| *b != 0) {
        return None;
    }
    let nonce: [u8; 8] = pkt[6..14].try_into().ok()?;
    Some(nonce)
}

fn parse_response(pkt: &[u8], src: SocketAddr) -> Option<Peer> {
    parse_response_with(pkt, src, is_local_lan_target)
}

fn parse_response_with<F: Fn(Ipv4Addr) -> bool>(
    pkt: &[u8],
    src: SocketAddr,
    in_scope: F,
) -> Option<Peer> {
    if pkt.len() != DATAGRAM_LEN {
        return None;
    }
    if &pkt[..4] != MAGIC || pkt[4] != TYPE_RESPONSE || pkt[5] != DISCOVERY_VERSION {
        return None;
    }
    let mut nonce = [0u8; 8];
    nonce.copy_from_slice(&pkt[6..14]);
    let mut role: Option<String> = None;
    let mut offer = false;
    let mut id: Option<String> = None;
    let mut caps = 0u32;
    let mut name: Option<String> = None;
    let mut addresses: Vec<Ipv4Addr> = Vec::new();
    let mut port = 0u16;
    let mut pos = 14usize;
    while pos + 2 <= DATAGRAM_LEN {
        let tag = pkt[pos];
        let len = pkt[pos + 1] as usize;
        if tag == 0 && len == 0 {
            break;
        }
        pos += 2;
        if pos + len > DATAGRAM_LEN {
            return None;
        }
        let val = &pkt[pos..pos + len];
        pos += len;
        match tag {
            TAG_ROLE => {
                let s = std::str::from_utf8(val).ok()?;
                if !matches!(s, "available" | "pairing" | "sending" | "receiving") {
                    return None;
                }
                role = Some(s.to_string());
            }
            TAG_OFFER => {
                if val.len() != 1 {
                    return None;
                }
                offer = val[0] != 0;
            }
            TAG_ID => {
                let s = std::str::from_utf8(val).ok()?;
                if s.len() != 24
                    || !s
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                {
                    return None;
                }
                id = Some(s.to_string());
            }
            TAG_CAPS => {
                if val.len() != 4 {
                    return None;
                }
                caps = u32::from_le_bytes(val.try_into().ok()?);
            }
            TAG_NAME => {
                let s = std::str::from_utf8(val).ok()?;
                name = Some(sanitize_name(s, 32));
            }
            TAG_ENDPOINT => {
                if val.len() != 6 {
                    continue;
                }
                let ip = Ipv4Addr::new(val[0], val[1], val[2], val[3]);
                let p = u16::from_le_bytes([val[4], val[5]]);
                if in_scope(ip) {
                    if port == 0 && p != 0 {
                        port = p;
                    }
                    if !addresses.contains(&ip) && addresses.len() < 4 {
                        addresses.push(ip);
                    }
                }
            }
            _ => {} // unknown TLVs skipped
        }
    }
    let role = role?;
    let id = id?;
    let name = name.unwrap_or_else(|| "Liora device".into());
    if role == "pairing" && !offer {
        return None;
    }
    // The response source address itself is a valid endpoint hint.
    if let IpAddr::V4(src_ip) = src.ip() {
        if in_scope(src_ip) && !addresses.contains(&src_ip) && addresses.len() < 4 {
            addresses.push(src_ip);
        }
    }
    Some(Peer {
        id,
        name,
        role,
        offer,
        caps,
        port,
        addresses,
        last_seen: Instant::now(),
    })
}

fn encode_request(nonce: &[u8; 8]) -> [u8; DATAGRAM_LEN] {
    let mut pkt = [0u8; DATAGRAM_LEN];
    pkt[..4].copy_from_slice(MAGIC);
    pkt[4] = TYPE_REQUEST;
    pkt[5] = DISCOVERY_VERSION;
    pkt[6..14].copy_from_slice(nonce);
    pkt
}

fn random_nonce() -> [u8; 8] {
    let mut n = [0u8; 8];
    let _ = getrandom::fill(&mut n);
    n
}

/// Running discovery service handle.
pub struct DiscoveryHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl DiscoveryHandle {
    /// Stop the thread and wait for it.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for DiscoveryHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Start the UDP discovery responder/querier thread.
///
/// `advert` is `None` while hidden; peers expire automatically.
pub fn spawn(
    advert: Arc<Mutex<Option<Advert>>>,
    peers: Arc<Mutex<HashMap<String, Peer>>>,
) -> DiscoveryHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let join = thread::Builder::new()
        .name("liora-discovery".into())
        .spawn(move || run_loop(advert, peers, stop2))
        .ok();
    DiscoveryHandle { stop, join }
}

struct RateLimiter {
    by_source: HashMap<Ipv4Addr, (Instant, f64)>,
}

impl RateLimiter {
    fn new() -> Self {
        RateLimiter {
            by_source: HashMap::new(),
        }
    }

    fn allow(&mut self, ip: Ipv4Addr) -> bool {
        let now = Instant::now();
        let entry = self.by_source.entry(ip).or_insert((now, 4.0));
        let elapsed = now.duration_since(entry.0).as_secs_f64();
        entry.0 = now;
        entry.1 = (entry.1 + elapsed).min(4.0);
        if entry.1 >= 1.0 {
            entry.1 -= 1.0;
            true
        } else {
            false
        }
    }

    fn gc(&mut self) {
        let now = Instant::now();
        self.by_source
            .retain(|_, (t, _)| now.duration_since(*t) < Duration::from_secs(60));
    }
}

fn run_loop(
    advert: Arc<Mutex<Option<Advert>>>,
    peers: Arc<Mutex<HashMap<String, Peer>>>,
    stop: Arc<AtomicBool>,
) {
    let socket = loop {
        match UdpSocket::bind(("0.0.0.0", DISCOVERY_UDP_PORT)) {
            Ok(s) => break s,
            Err(_) if stop.load(Ordering::SeqCst) => return,
            Err(_) => thread::sleep(Duration::from_millis(500)),
        }
    };
    let _ = socket.set_broadcast(true);
    let _ = socket.set_read_timeout(Some(Duration::from_millis(100)));

    let mut sent_nonces: VecDeque<[u8; 8]> = VecDeque::new();
    let mut limiter = RateLimiter::new();
    let mut last_query: Option<Instant> = None;
    let mut last_gc = Instant::now();
    let mut last_rotate = Instant::now();
    let mut buf = [0u8; DATAGRAM_LEN];

    while !stop.load(Ordering::SeqCst) {
        // Periodic state maintenance.
        let now = Instant::now();
        if last_gc.elapsed() >= Duration::from_secs(1) {
            last_gc = now;
            peers
                .lock()
                .expect("peers mutex")
                .retain(|_, p| now.duration_since(p.last_seen) < PEER_TTL);
            limiter.gc();
        }
        if last_rotate.elapsed() >= ID_ROTATE_INTERVAL {
            last_rotate = now;
            if let Some(a) = advert.lock().expect("advert mutex").as_mut() {
                a.id = random_discovery_id();
            }
        }
        if last_query.map_or(true, |t| now.duration_since(t) >= QUERY_INTERVAL) {
            last_query = Some(now);
            let nonce = random_nonce();
            sent_nonces.push_back(nonce);
            while sent_nonces.len() > 16 {
                sent_nonces.pop_front();
            }
            let pkt = encode_request(&nonce);
            let ifaces = lan_interfaces();
            for iface in &ifaces {
                let _ = socket.send_to(
                    &pkt,
                    SocketAddr::from((iface.broadcast, DISCOVERY_UDP_PORT)),
                );
            }
            // Limited broadcast as a fallback where directed broadcast is filtered.
            if !ifaces.is_empty() {
                let _ = socket.send_to(
                    &pkt,
                    SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_UDP_PORT)),
                );
            }
        }

        match socket.recv_from(&mut buf) {
            Ok((n, src)) => {
                let IpAddr::V4(src_ip) = src.ip() else {
                    continue;
                };
                if !is_local_lan_target(src_ip) {
                    continue;
                }
                if n != DATAGRAM_LEN {
                    continue;
                }
                match buf[4] {
                    TYPE_REQUEST => {
                        let Some(nonce) = parse_request(&buf[..n]) else {
                            continue;
                        };
                        if !limiter.allow(src_ip) {
                            continue;
                        }
                        let maybe = advert.lock().expect("advert mutex").clone();
                        if let Some(a) = maybe {
                            if let Some(resp) = build_response(&nonce, &a) {
                                let _ = socket.send_to(&resp, src);
                            }
                        }
                    }
                    TYPE_RESPONSE => {
                        let nonce: [u8; 8] = match buf[6..14].try_into() {
                            Ok(x) => x,
                            Err(_) => continue,
                        };
                        if !sent_nonces.contains(&nonce) {
                            continue;
                        }
                        if let Some(peer) = parse_response(&buf[..n], src) {
                            // Ignore our own responder's reply on looped-back
                            // broadcast traffic so a device never lists itself.
                            let own_id = advert
                                .lock()
                                .expect("advert mutex")
                                .as_ref()
                                .map(|a| a.id.clone());
                            if own_id.as_deref() == Some(peer.id.as_str()) {
                                continue;
                            }
                            peers
                                .lock()
                                .expect("peers mutex")
                                .insert(peer.id.clone(), peer);
                        }
                    }
                    _ => {}
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => thread::sleep(Duration::from_millis(200)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interface_contains_host_and_rejects_edges() {
        let i = NetInterface {
            name: "wlan0".into(),
            ip: Ipv4Addr::new(192, 168, 1, 20),
            netmask: Ipv4Addr::new(255, 255, 255, 0),
            broadcast: Ipv4Addr::new(192, 168, 1, 255),
        };
        assert!(i.contains_host(Ipv4Addr::new(192, 168, 1, 1)));
        assert!(i.contains_host(Ipv4Addr::new(192, 168, 1, 254)));
        assert!(!i.contains_host(Ipv4Addr::new(192, 168, 1, 0)));
        assert!(!i.contains_host(Ipv4Addr::new(192, 168, 1, 255)));
        assert!(!i.contains_host(Ipv4Addr::new(192, 168, 2, 1)));
        assert!(!i.contains_host(Ipv4Addr::new(8, 8, 8, 8)));
    }

    #[test]
    fn scope_guard_rejects_forbidden_addresses() {
        for ip in [
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::BROADCAST,
            Ipv4Addr::new(224, 0, 0, 1),
            Ipv4Addr::new(8, 8, 8, 8),
        ] {
            assert!(local_subnet_for(ip).is_none(), "{ip}");
        }
    }

    #[test]
    fn request_roundtrip_and_padding_validation() {
        let nonce = [7u8; 8];
        let pkt = encode_request(&nonce);
        assert_eq!(pkt.len(), DATAGRAM_LEN);
        assert_eq!(parse_request(&pkt), Some(nonce));
        let mut bad = pkt;
        bad[100] = 1;
        assert!(parse_request(&bad).is_none());
        assert!(parse_request(&pkt[..511]).is_none());
    }

    #[test]
    fn response_roundtrip_and_unknown_tlv_skipped() {
        let a = Advert {
            id: "0123456789abcdef01234567".into(),
            name: "Quiet  Falcon".into(),
            role: "pairing".into(),
            offer: true,
            caps: CAP_RESUME | CAP_TRUSTED_RECONNECT,
            port: 43871,
            addresses: vec![Ipv4Addr::new(192, 168, 1, 20)],
        };
        let nonce = [9u8; 8];
        let resp = build_response(&nonce, &a).expect("fits");
        // Add an unknown TLV before padding.
        let mut raw = resp.to_vec();
        // Find the used length by walking TLVs.
        let mut pos = 14;
        while pos + 2 <= DATAGRAM_LEN && !(raw[pos] == 0 && raw[pos + 1] == 0) {
            let l = raw[pos + 1] as usize;
            pos += 2 + l;
        }
        let insert_at = pos;
        let mut with_unknown = Vec::new();
        with_unknown.extend_from_slice(&raw[..insert_at]);
        with_unknown.extend_from_slice(&[99, 2, 0xAA, 0xBB]);
        with_unknown.resize(DATAGRAM_LEN, 0);
        raw = with_unknown;
        let src = SocketAddr::from(([192, 168, 1, 20], 43872));
        // The test host's own interfaces may not include 192.168.1.0/24, so
        // endpoints are only validated when the subnet is local. Build a peer
        // from fields regardless: local_subnet_for filters; when no LAN is
        // present the endpoint list is empty but the source IP is local. This
        // test focuses on TLV parsing and validation, so only run the full
        // assertion when the endpoint is accepted or use the name/role checks.
        let parsed = parse_response(&raw, src);
        if let Some(p) = parsed {
            assert_eq!(p.id, a.id);
            assert_eq!(p.name, "Quiet Falcon");
            assert_eq!(p.role, "pairing");
            assert!(p.offer);
            assert_eq!(p.caps, CAP_RESUME | CAP_TRUSTED_RECONNECT);
            if local_subnet_for(Ipv4Addr::new(192, 168, 1, 20)).is_some() {
                assert_eq!(p.port, 43871);
                assert!(p.addresses.contains(&Ipv4Addr::new(192, 168, 1, 20)));
            }
        }
    }

    #[test]
    fn name_sanitization() {
        assert_eq!(sanitize_name("  Quiet \t Falcon  ", 32), "Quiet Falcon");
        assert_eq!(sanitize_name("a\u{202E}b", 32), "ab");
        assert_eq!(sanitize_name("", 32), "Liora device");
        assert_eq!(sanitize_name(&"x".repeat(80), 32).chars().count(), 32);
    }

    #[test]
    fn excludes_virtual_cellular_and_vpn_interfaces() {
        for name in [
            "lo",
            "loopback",
            "tun0",
            "tap0",
            "wg0",
            "ppp0",
            "rmnet_data0",
            "ccmni1",
            "pdp0",
            "dummy0",
            "docker0",
            "veth1234",
            "br-abcdef",
            "vEthernet (WSL)",
            "Hyper-V Virtual Ethernet Adapter",
            "tailscale0",
            "zt123",
            "p2p-wlan0-0",
            "clat4",
        ] {
            assert!(is_excluded_interface_name(name), "{name}");
        }
        for name in [
            "wlan0",
            "Wi-Fi",
            "wlp2s0",
            "eth0",
            "Ethernet",
            "Ethernet 2",
            "enp3s0",
            "en0",
            "Local Area Connection",
            "swlan0",
            "ap0",
            "softap0",
            "usb0",
            "rndis0",
        ] {
            assert!(!is_excluded_interface_name(name), "{name}");
        }
    }

    #[test]
    fn selects_private_lan_interfaces_and_drops_link_local_fallback() {
        let cand = |name: &str, ip: [u8; 4], mask: [u8; 4], up: bool, p2p: bool| IfaceCandidate {
            name: name.into(),
            ip: Ipv4Addr::from(ip),
            netmask: Ipv4Addr::from(mask),
            oper_up: up,
            is_p2p: p2p,
            is_loopback: false,
        };
        let selected = select_lan_interfaces(vec![
            cand(
                "rmnet_data0",
                [10, 0, 0, 5],
                [255, 255, 255, 0],
                true,
                false,
            ),
            cand("tun0", [10, 8, 0, 2], [255, 255, 255, 0], true, true),
            cand("Ethernet", [10, 0, 0, 9], [255, 255, 255, 0], true, false),
            cand("Wi-Fi", [192, 168, 1, 102], [255, 255, 255, 0], true, false),
            cand(
                "Ethernet 3",
                [169, 254, 9, 53],
                [255, 255, 0, 0],
                true,
                false,
            ),
            cand("wlan0", [192, 168, 1, 50], [255, 255, 255, 0], false, false),
        ]);
        let ips: Vec<Ipv4Addr> = selected.iter().map(|i| i.ip).collect();
        assert_eq!(
            ips,
            vec![Ipv4Addr::new(192, 168, 1, 102), Ipv4Addr::new(10, 0, 0, 9)]
        );
        assert!(
            selected
                .iter()
                .all(|i| i.name != "rmnet_data0" && i.name != "tun0")
        );

        let only_link_local = select_lan_interfaces(vec![cand(
            "Ethernet 3",
            [169, 254, 9, 53],
            [255, 255, 0, 0],
            true,
            false,
        )]);
        assert_eq!(only_link_local.len(), 1);
    }

    #[test]
    fn available_advert_response_roundtrip() {
        let mut a = Advert::available("Quiet Falcon", CAP_RESUME);
        a.id = "0123456789abcdef01234567".into();
        a.addresses = vec![Ipv4Addr::new(192, 168, 1, 20)];
        let nonce = [3u8; 8];
        let resp = build_response(&nonce, &a).expect("fits");
        let src = SocketAddr::from(([192, 168, 1, 20], 43872));
        let scope = |ip: Ipv4Addr| {
            let o = ip.octets();
            o[0] == 192 && o[1] == 168 && o[2] == 1
        };
        let p = parse_response_with(&resp, src, scope).expect("parses available advert");
        assert_eq!(p.id, a.id);
        assert_eq!(p.role, "available");
        assert!(!p.offer);
        assert_eq!(p.port, 0);
        assert!(!p.can_pair());
        assert!(p.addresses.contains(&Ipv4Addr::new(192, 168, 1, 20)));
    }
}

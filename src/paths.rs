use std::env;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use std::path::{Path, PathBuf};

/// Transmitter keeps its small settings file in one hidden folder in the home
/// directory, matching the other small GNOME tools in this family.
pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn data_dir() -> PathBuf {
    home_dir().join(".transmitter")
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.toml")
}

pub fn ensure_data_dir() -> io::Result<()> {
    let dir = data_dir();
    fs::create_dir_all(&dir)?;
    restrict_directory(&dir)?;
    Ok(())
}

/// Writes a file with owner-only permissions. Used for settings.
pub fn write_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "transmitter".to_string());
    let temporary = path.with_file_name(format!(".{file_name}.tmp"));
    fs::write(&temporary, contents)?;
    restrict_file(&temporary)?;
    fs::rename(&temporary, path)?;
    Ok(())
}

/// A friendly path for the interface, with the home folder shortened to `~`.
pub fn display_path(path: &Path) -> String {
    let home = home_dir();
    match path.strip_prefix(&home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Resolves the XDG Downloads folder. Reads `user-dirs.dirs` when available
/// and falls back to `~/Downloads`.
pub fn downloads_dir() -> PathBuf {
    let config_home = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".config"));
    let user_dirs = config_home.join("user-dirs.dirs");

    if let Ok(text) = fs::read_to_string(&user_dirs) {
        for line in text.lines() {
            let line = line.trim();
            if let Some(value) = line.strip_prefix("XDG_DOWNLOAD_DIR=") {
                let value = value.trim().trim_matches('"');
                if value.is_empty() {
                    continue;
                }
                let expanded = value.replace("$HOME", &home_dir().to_string_lossy());
                if !expanded.is_empty() {
                    return PathBuf::from(expanded);
                }
            }
        }
    }

    home_dir().join("Downloads")
}

pub fn ensure_downloads_dir() -> io::Result<PathBuf> {
    let dir = downloads_dir();
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Keeps only a safe file name from a client-provided path. Directory
/// separators and control characters are removed, and a usable fallback is
/// returned for empty or dot-only names.
pub fn sanitize_filename(name: &str) -> String {
    let normalized = name.replace('\\', "/");
    let last = normalized.rsplit('/').next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        return "file".to_string();
    }
    let mut result: String = cleaned.chars().take(180).collect();
    if result.is_empty() {
        result = "file".to_string();
    }
    result
}

/// Returns a path that does not exist yet, adding ` (1)`, ` (2)`, … before the
/// extension when needed.
pub fn unique_path(dir: &Path, filename: &str) -> PathBuf {
    let filename = sanitize_filename(filename);
    let candidate = dir.join(&filename);
    if !candidate.exists() {
        return candidate;
    }

    let path = Path::new(&filename);
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let extension = path
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();

    for number in 1..10_000u32 {
        let candidate = dir.join(format!("{stem} ({number}){extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}-{}{extension}", std::process::id()))
}

/// One IPv4 address that could be used for the QR link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanCandidate {
    pub name: String,
    pub ip: Ipv4Addr,
    pub wireless: bool,
    physical: bool,
}

impl LanCandidate {
    /// A label for the settings window: `wlp2s0 — 192.168.1.42`.
    pub fn label(&self) -> String {
        format!("{} — {}", self.name, self.ip)
    }
}

/// IPv4 addresses that are not suitable for the phone link.
fn is_unusable_ip(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_unspecified() || ip.is_link_local()
}

/// Interfaces created by containers, virtual machines and VPN software. They
/// often have a default route or a private address, but a phone on the same
/// Wi-Fi cannot reach them.
fn is_virtual_interface(name: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "lo",
        "docker",
        "veth",
        "virbr",
        "vbox",
        "vmnet",
        "vnet",
        "br-",
        "cni",
        "flannel",
        "cali",
        "podman",
        "lxc",
        "lxd",
        "kube",
        "ovs",
        "tun",
        "tap",
        "wg",
        "zt",
        "tailscale",
        "nordlynx",
        "proton",
        "mullvad",
        "warp",
        "cloudflare",
        "tinc",
        "openvpn",
        "ppp",
        "ipsec",
        "ip6",
        "vti",
        "xfrm",
        "sit",
        "ifb",
        "dummy",
        "gre",
        "erspan",
        "nlmon",
        "vxlan",
        "geneve",
    ];
    let name = name.to_ascii_lowercase();
    PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

fn is_wireless_name(name: &str) -> bool {
    name.starts_with("wl") || name.starts_with("ath")
}

fn is_ethernet_name(name: &str) -> bool {
    name.starts_with("en")
        || name.starts_with("eth")
        || name.starts_with("em")
        || (name.starts_with('p') && name.as_bytes().get(1).is_some_and(u8::is_ascii_digit))
}

/// On Linux, a real NIC has a `device` symlink in sysfs. Bridges, tunnels and
/// other software interfaces do not, which helps separate a Wi-Fi or Ethernet
/// adapter from a VirtualBox/NAT or container bridge.
fn has_device(name: &str) -> bool {
    if !cfg!(target_os = "linux") {
        return true;
    }
    Path::new("/sys/class/net")
        .join(name)
        .join("device")
        .exists()
}

fn is_wireless(name: &str) -> bool {
    if cfg!(target_os = "linux") {
        Path::new("/sys/class/net")
            .join(name)
            .join("wireless")
            .exists()
            || is_wireless_name(&name.to_ascii_lowercase())
    } else {
        is_wireless_name(&name.to_ascii_lowercase())
    }
}

fn candidate_score(candidate: &LanCandidate, default_route: Option<Ipv4Addr>) -> i32 {
    let name = candidate.name.to_ascii_lowercase();
    let mut score = 0;

    if candidate.physical {
        score += 40;
    }
    if candidate.wireless {
        score += 30;
    }

    if is_wireless_name(&name) {
        score += 35;
    } else if is_ethernet_name(&name) {
        score += 35;
    } else if name.starts_with("usb") || name.starts_with("wwan") {
        score += 10;
    } else if name.starts_with("br") {
        score += 5;
    }

    if candidate.ip.is_private() {
        score += 25;
    } else {
        score -= 40;
    }

    let octets = candidate.ip.octets();
    if octets[0] == 192 && octets[1] == 168 {
        // Home routers overwhelmingly use 192.168/16. This also makes a
        // bridged VirtualBox adapter win over the 10.0.2.0/24 NAT network.
        score += 50;
    } else if octets[0] == 10 {
        score += 10;
    } else if octets[0] == 172 && (16..=31).contains(&octets[1]) {
        score += 15;
    }

    if default_route == Some(candidate.ip) {
        score += 30;
    }

    score
}

/// Sorts candidates by how likely they are to be reachable from a phone.
fn rank_candidates(
    candidates: Vec<LanCandidate>,
    default_route: Option<Ipv4Addr>,
) -> Vec<LanCandidate> {
    let mut candidates: Vec<LanCandidate> = candidates
        .into_iter()
        .filter(|candidate| !is_virtual_interface(&candidate.name) && !is_unusable_ip(candidate.ip))
        .collect();
    candidates.sort_by(|left, right| {
        candidate_score(right, default_route)
            .cmp(&candidate_score(left, default_route))
            .then_with(|| left.name.cmp(&right.name))
    });
    candidates
}

fn default_route_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    // UDP connect does not send any packets; it only asks the kernel which
    // local address it would use for an outside route.
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !is_unusable_ip(ip) => Some(ip),
        _ => None,
    }
}

/// All usable local IPv4 addresses, best candidate first. The settings window
/// uses this list for the manual interface choice.
pub fn lan_candidates() -> Vec<LanCandidate> {
    let mut candidates = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if interface.is_loopback()
                || interface.is_link_local()
                || interface.is_p2p()
                || matches!(
                    interface.oper_status,
                    if_addrs::IfOperStatus::Down
                        | if_addrs::IfOperStatus::NotPresent
                        | if_addrs::IfOperStatus::LowerLayerDown
                )
            {
                continue;
            }
            let IpAddr::V4(ip) = interface.ip() else {
                continue;
            };
            if is_unusable_ip(ip) {
                continue;
            }
            let name = interface.name;
            let wireless = is_wireless(&name);
            let physical = has_device(&name);
            candidates.push(LanCandidate {
                name,
                ip,
                wireless,
                physical,
            });
        }
    }
    rank_candidates(candidates, default_route_ipv4())
}

/// Returns the best LAN address, or the address of `interface` when it is
/// still present. An unknown interface falls back to automatic selection.
pub fn lan_ipv4_for(interface: &str) -> Ipv4Addr {
    let candidates = lan_candidates();
    if interface != "auto" {
        if let Some(candidate) = candidates
            .iter()
            .find(|candidate| candidate.name == interface)
        {
            return candidate.ip;
        }
    }
    candidates
        .first()
        .map(|candidate| candidate.ip)
        .or_else(default_route_ipv4)
        .unwrap_or(Ipv4Addr::LOCALHOST)
}

#[cfg(unix)]
fn restrict_directory(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn restrict_directory(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(unix)]
fn restrict_file(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
}

#[cfg(not(unix))]
fn restrict_file(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_folder_is_hidden_in_home() {
        assert_eq!(data_dir(), home_dir().join(".transmitter"));
        assert!(settings_path().starts_with(data_dir()));
    }

    #[test]
    fn display_path_shortens_home() {
        let home = home_dir();
        assert_eq!(display_path(&home), "~");
        assert_eq!(display_path(&home.join(".transmitter")), "~/.transmitter");
        assert_eq!(display_path(Path::new("/tmp")), "/tmp");
    }

    #[test]
    fn downloads_dir_is_absolute() {
        assert!(downloads_dir().is_absolute());
    }

    #[test]
    fn private_write_replaces_file() {
        let dir = std::env::temp_dir().join(format!("transmitter-test-{}", std::process::id()));
        let path = dir.join("settings.toml");
        write_private(&path, b"first").unwrap();
        write_private(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsafe_file_names_are_sanitized() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("..\\..\\secret.txt"), "secret.txt");
        assert_eq!(sanitize_filename("   "), "file");
        assert_eq!(sanitize_filename(".."), "file");
        assert_eq!(sanitize_filename("normal name.pdf"), "normal name.pdf");
    }

    fn candidate(name: &str, ip: &str, wireless: bool) -> LanCandidate {
        LanCandidate {
            name: name.to_string(),
            ip: ip.parse().unwrap(),
            wireless,
            physical: true,
        }
    }

    #[test]
    fn wifi_wins_over_virtualbox_nat_even_with_the_default_route() {
        let ranked = rank_candidates(
            vec![
                candidate("enp0s3", "10.0.2.15", false),
                candidate("wlp3s0", "192.168.1.42", true),
            ],
            Some("10.0.2.15".parse().unwrap()),
        );
        assert_eq!(ranked[0].name, "wlp3s0");
        assert_eq!(ranked[0].ip, Ipv4Addr::new(192, 168, 1, 42));
    }

    #[test]
    fn virtual_interfaces_are_ignored() {
        let ranked = rank_candidates(
            vec![
                candidate("vboxnet0", "192.168.56.1", false),
                candidate("docker0", "172.17.0.1", false),
                candidate("tun0", "10.8.0.2", false),
                candidate("virbr0", "192.168.122.1", false),
                candidate("enp0s8", "192.168.1.10", false),
            ],
            Some("10.8.0.2".parse().unwrap()),
        );
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].name, "enp0s8");
    }

    #[test]
    fn ethernet_on_a_private_network_is_a_valid_fallback() {
        let ranked = rank_candidates(
            vec![
                candidate("wlp2s0", "10.20.30.40", true),
                candidate("enp0s31f6", "192.168.0.10", false),
            ],
            None,
        );
        assert_eq!(ranked[0].name, "enp0s31f6");
    }

    #[test]
    fn duplicate_names_get_a_number() {
        let dir = std::env::temp_dir().join(format!("transmitter-unique-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let first = unique_path(&dir, "photo.jpg");
        assert_eq!(first, dir.join("photo.jpg"));
        fs::write(&first, b"x").unwrap();
        let second = unique_path(&dir, "photo.jpg");
        assert_eq!(second, dir.join("photo (1).jpg"));
        let _ = fs::remove_dir_all(&dir);
    }
}

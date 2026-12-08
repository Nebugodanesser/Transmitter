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

/// Finds a sensible LAN IPv4 address for the QR link. The UDP trick asks the
/// kernel which local address it would use for an outside route, without
/// sending any packets. Interface enumeration is used as a fallback and to
/// avoid virtual bridges when possible.
pub fn lan_ipv4() -> Ipv4Addr {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(address) = socket.local_addr() {
                if let IpAddr::V4(ip) = address.ip() {
                    if !ip.is_loopback() && !ip.is_unspecified() {
                        return ip;
                    }
                }
            }
        }
    }

    let mut best: Option<(i32, Ipv4Addr)> = None;
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if interface.is_loopback() {
                continue;
            }
            let IpAddr::V4(ip) = interface.ip() else {
                continue;
            };
            if ip.is_loopback() || ip.is_unspecified() || ip.is_link_local() {
                continue;
            }
            let name = interface.name.to_ascii_lowercase();
            if name.starts_with("docker")
                || name.starts_with("veth")
                || name.starts_with("virbr")
                || name.starts_with("br-")
                || name.starts_with("tun")
                || name.starts_with("tap")
                || name.starts_with("zt")
            {
                continue;
            }
            let mut score = 0;
            if ip.is_private() {
                score += 20;
            }
            if name.starts_with("wl")
                || name.starts_with("wlan")
                || name.starts_with("en")
                || name.starts_with("eth")
            {
                score += 10;
            }
            if best.is_none_or(|(best_score, _)| score > best_score) {
                best = Some((score, ip));
            }
        }
    }

    best.map(|(_, ip)| ip)
        .unwrap_or(Ipv4Addr::new(127, 0, 0, 1))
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

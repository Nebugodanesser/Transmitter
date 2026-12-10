<div align="center">

<img src="assets/icons/scalable/apps/io.github.nebugodanesser.Transmitter.svg" width="112" alt="Transmitter icon">

# Transmitter

**Share files and text with your phone over the local network.**

Start Transmitter on your computer, scan the QR code with your phone camera, and
open a small web page. Download files, copy shared text, upload photos, and send
text straight to the computer clipboard — no app is needed on the phone.

[![Rust](https://img.shields.io/badge/Rust-1.85%2B-b7410e?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![GTK](https://img.shields.io/badge/GTK-4.6%2B-4a86cf?logo=gtk&logoColor=white)](https://gtk.org)
[![libadwaita](https://img.shields.io/badge/libadwaita-1.1%2B-9141ac)](https://gnome.pages.gitlab.gnome.org/libadwaita/)
[![License](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

</div>

<p align="center">
  <img src="screenshots/main-light.png" width="49%" alt="Transmitter in the light theme">
  <img src="screenshots/main-dark.png" width="49%" alt="Transmitter in the dark theme">
</p>

## Features

- **No phone app** — the phone only needs a browser. Scan the QR code and the page opens.
- **Both directions** — download shared files, copy shared text, upload files, and send text back.
- **Text to the desktop clipboard** — text sent from the phone is placed on the computer clipboard immediately.
- **Files to Downloads** — uploaded files are saved to the XDG **Downloads** folder with safe, numbered names.
- **2 GiB per upload** — large photos, videos, and archives are accepted, with a clear error above the limit.
- **Live updates** — the phone page refreshes the share list automatically while it is open.
- **Big QR code** — click the code to enlarge it to fullscreen for cameras that need more distance.
- **Drag and drop** — drop files onto the window, use the file chooser, or pass paths on the command line.
- **Nautilus integration** — right-click selected files and choose **Send via QR...** / **Отправить по QR...** depending on the system language (with a fallback script).
- **Private by design** — a random token in the URL, an ephemeral port, and transfers that never leave your network.
- **Light and dark themes** — follow the system or force either theme.
- **Six languages** — English, Russian, Simplified Chinese, Spanish, French, and German, with English as the fallback.

## Requirements

Transmitter is supported on Debian 12, Debian 13, Ubuntu 22.04, Ubuntu 24.04,
Ubuntu 26.04, and Fedora 45.

### Runtime

| Dependency | Why it is needed |
| --- | --- |
| **GTK 4.6+** | The user interface. |
| **libadwaita 1.1+** | GNOME widgets, header bars, preferences, and color schemes. |
| **wl-clipboard** (Wayland) | Required on Wayland: GNOME ignores clipboard writes from unfocused windows, so the app uses `wl-copy` to put text from the phone on the clipboard. |
| **python3-nautilus** (optional) | The Nautilus context-menu extension. |
| **Python 3** (optional) | Only for the Nautilus extension. |

The phone needs a modern browser and must be on the same local network as the
computer. No other software is required on the phone.

### Build

- Rust **1.85** or newer (the project uses the 2024 edition)
- Cargo
- `pkg-config` and a C compiler
- GTK 4 development headers
- libadwaita development headers

### Debian / Ubuntu

```bash
sudo apt update
sudo apt install -y \
  build-essential pkg-config \
  libgtk-4-dev libadwaita-1-dev wl-clipboard
```

To use the Nautilus context-menu item, also install the Python extension:

```bash
sudo apt install -y python3-nautilus
```

> Ubuntu 22.04 ships GTK 4.6 and libadwaita 1.1, which is the minimum supported
> by this project. The same instructions apply to Debian 12/13 and Ubuntu
> 22.04/24.04/26.04.

### Fedora 45

```bash
sudo dnf install gcc pkg-config gtk4-devel libadwaita-devel wl-clipboard
# optional Nautilus integration
sudo dnf install nautilus-python
```

A ready-to-install RPM is attached to the latest GitHub release:

```bash
sudo dnf install ./transmitter-1.0.1-1.fc45.x86_64.rpm
```

### Arch Linux

```bash
sudo pacman -S base-devel pkgconf gtk4 libadwaita wl-clipboard
# optional Nautilus integration
sudo pacman -S python-nautilus
```

## Build and run

```bash
git clone git@github.com:Nebugodanesser/Transmitter.git
cd Transmitter
cargo build --release
./target/release/transmitter
```

Or use the Makefile:

```bash
make          # release build
make run      # build and launch
make test     # run unit tests
```

## Install

```bash
make
sudo make install
```

This installs:

- `transmitter` into `/usr/local/bin`
- the desktop entry into `/usr/local/share/applications`
- AppStream metadata into `/usr/local/share/metainfo`
- the scalable icon into `/usr/local/share/icons/hicolor/scalable/apps`
- the Nautilus Python extension into `/usr/local/share/nautilus-python/extensions`
- the fallback Nautilus script into `/usr/local/share/nautilus/scripts`
- the bundled translations into `/usr/local/share/transmitter/locales`

Use `PREFIX=/usr` to install into `/usr`, or `DESTDIR=...` for staging:

```bash
sudo make install PREFIX=/usr
make install DESTDIR="$PWD/pkgroot" PREFIX=/usr
```

Uninstall with:

```bash
sudo make uninstall
```

### Fedora 45 RPM

On Fedora 45 the package attached to the latest release can be installed
directly:

```bash
sudo dnf install ./transmitter-1.0.1-1.fc45.x86_64.rpm
```

The RPM installs the same files under `/usr` and pulls in GTK 4, libadwaita,
and `wl-clipboard`. The Nautilus extension is included; install
`nautilus-python` to enable its context-menu item.

After installing or removing the Nautilus extension, restart Files once with
`nautilus -q` (or log out and back in).

## Usage

1. Add files with **Add files…**, drop them onto the window, or run
   `transmitter photo.jpg report.pdf`. Use **Add text…** to share a snippet.
2. Scan the QR code with your phone camera and open the page.
3. On the phone, press **Download** next to a file or **Copy text** next to a
   text item.
4. To send something back, choose files under **Upload files** or type text
   under **Send text**. Uploads appear in the desktop **Received** list and are
   saved to Downloads; text is placed on the computer clipboard.
5. Click the QR code to open it fullscreen. Press <kbd>Esc</kbd> or click
   anywhere to close it.
6. Remove an item from the phone page with the trash button next to it.

The local server runs only while the Transmitter window is open.

### Network interface

Transmitter automatically advertises the address of a physical Wi-Fi or
Ethernet adapter. Docker, VPN and VirtualBox host-only interfaces (`vboxnet*`,
`tun*`, `wg*`, and similar), loopback and link-local addresses are ignored. A
`192.168.x.x` address is preferred, and the default route is only a tie-breaker,
so a VPN tunnel does not win over the local network.

If the computer has several physical adapters, choose the one to advertise in
**Main menu → Settings → Connection → Network interface**. The QR code and the
link update immediately; the server keeps running on the same port.

> When Transmitter runs inside a virtual machine, a phone cannot reach the VM's
> NAT address (usually `10.0.2.15`). Use a **bridged** adapter in the VM settings
> and select it in Transmitter. A host-only adapter (usually `192.168.56.1`) is
> visible only to the host and is not reachable from the phone either.

### On the phone

The page is fully responsive and follows the phone's light or dark appearance.
It lists the files and text shared from the computer, and the same page uploads
files and sends text back to the desktop clipboard.

<p align="center">
  <img src="screenshots/phone-light.png" width="280" alt="Transmitter phone page in the light theme">
  <img src="screenshots/phone-dark.png" width="280" alt="Transmitter phone page in the dark theme">
</p>

### Nautilus

Select one or more files in Files, right-click, and choose
**Send via QR...** (English) or **Отправить по QR...** (Russian). The menu
item follows the system locale and also has Chinese, Spanish, French, and
German labels. If Transmitter is already running, the files are added to the
existing window; otherwise the app starts with them.

If `python3-nautilus` is not installed, the same action is available in the
**Scripts** submenu as **Send via QR**. The script requires the `transmitter`
binary to be on `PATH`.

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| <kbd>Ctrl</kbd>+<kbd>O</kbd> | Add files |
| <kbd>Ctrl</kbd>+<kbd>T</kbd> | Add text |
| <kbd>Ctrl</kbd>+<kbd>,</kbd> | Open settings |
| <kbd>Ctrl</kbd>+<kbd>Q</kbd> | Quit |
| <kbd>Esc</kbd> | Close the fullscreen QR code |

## How it works

When the window opens, Transmitter binds a tiny HTTP server to `0.0.0.0` on a
free, non-root port and creates a random 16-character hex token. The QR code
contains a URL in the form:

```
http://<lan-ip>:<port>/t/<token>/
```

Every page, upload, download, and API request must use the same token path;
requests without it receive `404`. The desktop finds a suitable LAN IPv4 address
from the routing table and falls back to interface enumeration.

The web page is embedded in the binary and rendered in the language sent by the
phone browser's `Accept-Language` header. It follows the phone's light or dark
color scheme, is responsive down to small screens, and polls the share list
every 2.5 seconds. Forms also work without JavaScript: a plain browser form
submission is redirected back to the page after the transfer.

Shared files are streamed from their original locations, so they do not take up
extra space. Uploaded files are written to the XDG Downloads folder, sanitized
to a safe file name, and given ` (1)`, ` (2)`, … when a file with the same name
already exists. Each upload is limited to 2 GiB.

## Themes, language, and settings

Transmitter follows the system theme and language by default. Both can be
changed in **Main menu → Settings**.

Settings are stored in:

```
~/.transmitter/settings.toml
```

Example:

```toml
appearance = "system"        # system | light | dark
language = "system"          # system | en | ru | zh_CN | es | fr | de
network_interface = "auto"   # auto or an interface name such as "wlp3s0"
```

The file is created with owner-only permissions. Desktop language detection
checks `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, and `LANG`, then falls back to
English. The phone page chooses its own language from the browser and is
independent of the desktop setting.

### Custom translations

The built-in strings live in `locales/en.toml`, `locales/ru.toml`,
`locales/zh_CN.toml`, `locales/es.toml`, `locales/fr.toml`, and
`locales/de.toml`. At runtime, Transmitter also looks for overrides in:

```
/usr/share/transmitter/locales/<lang>.toml
/usr/local/share/transmitter/locales/<lang>.toml
~/.transmitter/locales/<lang>.toml
```

To fix a string or add a local variation, copy the relevant file there and edit
it. Missing keys fall back to the bundled English text.

## Security notes

Transmitter is meant for a trusted home or office network:

- The URL contains a random token, so other devices cannot guess the page by
  scanning common ports. The token is regenerated every time the app starts.
- The server listens only while the window is open and uses a random high port.
- Transfers use plain HTTP and are not encrypted. Do not use Transmitter on an
  untrusted public network.
- Uploaded file names are sanitized; uploads cannot escape the Downloads folder.
- Nothing is sent to the internet. There is no cloud account, telemetry, or
  background service.

## Packaging

A Debian package can be built with [`cargo-deb`](https://github.com/kornelski/cargo-deb):

```bash
cargo install cargo-deb
make deb
```

A Fedora RPM can be built with `rpm-build`:

```bash
sudo dnf install rpm-build cargo rust gcc pkg-config gtk4-devel libadwaita-devel
make rpm
```

The RPM is written to `dist/x86_64/`. `make rpm` creates a source tarball and a
vendored-crate tarball in `dist/`; the first `cargo vendor` step may need
network access, but `rpmbuild` itself runs offline.

The desktop file, AppStream metadata, icon, Nautilus integration, and
translations are installed by `make install` and are also listed in
`[package.metadata.deb]` in `Cargo.toml`. The `.deb` installs the Nautilus
Python extension into `/usr/share/nautilus-python/extensions/` and the fallback
script into `/usr/share/nautilus/scripts/`. It declares `python3-nautilus` as a
recommended dependency, which `apt` installs by default. The RPM installs the
same files and declares `nautilus-python` as a weak dependency. Release
artifacts are attached to
[GitHub releases](https://github.com/Nebugodanesser/Transmitter/releases)
when a release is published:

```bash
# Debian / Ubuntu
sudo apt install ./transmitter_1.0.1-1_amd64.deb

# Fedora 45
sudo dnf install ./transmitter-1.0.1-1.fc45.x86_64.rpm

nautilus -q   # restart Files so the new menu item is loaded
```

If you installed with `--no-install-recommends`, add the Python bindings
manually:

```bash
sudo apt install python3-nautilus
nautilus -q
```

## Publishing

The AppStream metadata and clone URL point at
<https://github.com/Nebugodanesser/Transmitter>. The application ID is
`io.github.nebugodanesser.Transmitter`; if you fork the project, update it
consistently in the source, resources, desktop file, metainfo, icon path,
Makefile, and Debian metadata.

Before publishing a release, run:

```bash
cargo test
desktop-file-validate data/io.github.nebugodanesser.Transmitter.desktop
appstreamcli validate data/io.github.nebugodanesser.Transmitter.metainfo.xml
```

## Contributing

Issues and pull requests are welcome. Before sending a change:

```bash
cargo fmt
cargo test
cargo build --release
```

Please keep the interface minimal, test both themes, try the page on a real
phone, and make sure all bundled translation keys stay in sync. The Rust unit
tests start a real local server and exercise page rendering, text submission,
multipart uploads, token rejection, file-name sanitizing, and the translation
files.

## License

Transmitter is released under the [MIT License](LICENSE).

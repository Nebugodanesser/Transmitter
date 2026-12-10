Name:           transmitter
Version:        1.0.1
Release:        1%{?dist}
Summary:        Share files and text with your phone over the local network

License:        MIT
URL:            https://github.com/Nebugodanesser/Transmitter
Source0:        Transmitter-%{version}.tar.gz
Source1:        transmitter-%{version}-vendor.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconf-pkg-config
BuildRequires:  pkgconfig(gtk4) >= 4.6
BuildRequires:  pkgconfig(libadwaita-1) >= 1.1

Requires:       gtk4 >= 4.6
Requires:       libadwaita >= 1.1
Requires:       wl-clipboard
Recommends:     nautilus-python

%global app_id io.github.nebugodanesser.Transmitter

%description
Transmitter shares files and text with a phone over the local network.
The desktop application starts a tiny HTTP server and shows a QR code.
Scan it with the phone camera, and a responsive web page opens with
download, upload, and clipboard actions. No app is needed on the phone.

%prep
%autosetup -n Transmitter-%{version}
tar -xzf %{SOURCE1}
mkdir -p .cargo
cat > .cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
EOF

%build
cargo build --release --locked --offline

%check
cargo test --release --locked --offline

%install
install -Dpm0755 target/release/transmitter %{buildroot}%{_bindir}/transmitter
install -Dpm0644 data/%{app_id}.desktop %{buildroot}%{_datadir}/applications/%{app_id}.desktop
install -Dpm0644 data/%{app_id}.metainfo.xml %{buildroot}%{_datadir}/metainfo/%{app_id}.metainfo.xml
install -Dpm0644 assets/icons/scalable/apps/%{app_id}.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
install -Dpm0644 data/nautilus/transmitter.py %{buildroot}%{_datadir}/nautilus-python/extensions/transmitter.py
install -Dpm0755 "data/nautilus/scripts/Send via QR" "%{buildroot}%{_datadir}/nautilus/scripts/Send via QR"
for locale in locales/*.toml; do
    install -Dpm0644 "$locale" "%{buildroot}%{_datadir}/transmitter/locales/$(basename "$locale")"
done

%files
%license LICENSE
%doc README.md
%{_bindir}/transmitter
%{_datadir}/applications/%{app_id}.desktop
%{_datadir}/metainfo/%{app_id}.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/%{app_id}.svg
%{_datadir}/nautilus-python/extensions/transmitter.py
"%{_datadir}/nautilus/scripts/Send via QR"
%dir %{_datadir}/transmitter
%dir %{_datadir}/transmitter/locales
%{_datadir}/transmitter/locales/*.toml

%changelog
* Thu Dec 10 2026 Nebugodanesser <nebugodanesser@users.noreply.github.com> - 1.0.1-1
- Initial Fedora package for Transmitter 1.0.1.

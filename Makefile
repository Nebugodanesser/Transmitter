PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(PREFIX)/share
APPDIR ?= $(DATADIR)/applications
ICONDIR ?= $(DATADIR)/icons/hicolor/scalable/apps
METAINFODIR ?= $(DATADIR)/metainfo
LOCALEDIR ?= $(DATADIR)/transmitter/locales
NAUTILUSPYDIR ?= $(DATADIR)/nautilus-python/extensions
NAUTILUSSCRIPTSDIR ?= $(DATADIR)/nautilus/scripts

APP_ID := io.github.nebugodanesser.Transmitter
BINARY := target/release/transmitter
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
DISTDIR ?= dist
RPMBUILD ?= rpmbuild

.PHONY: all build test run install uninstall deb rpm rpm-vendor clean

all: build

build:
	cargo build --release

test:
	cargo test

run: build
	./$(BINARY)

deb: build
	cargo deb

$(DISTDIR)/transmitter-$(VERSION)-vendor.tar.gz:
	@mkdir -p $(DISTDIR)
	@tmp=$$(mktemp -d) && trap 'rm -rf "$$tmp"' EXIT && \
		git archive HEAD | tar -x -C "$$tmp" && \
		(cd "$$tmp" && cargo vendor --locked vendor >/dev/null) && \
		tar -czf "$@" -C "$$tmp" vendor

rpm-vendor: $(DISTDIR)/transmitter-$(VERSION)-vendor.tar.gz

rpm: rpm-vendor
	@mkdir -p $(DISTDIR)
	git archive --prefix=Transmitter-$(VERSION)/ HEAD | gzip -9 > $(DISTDIR)/Transmitter-$(VERSION).tar.gz
	$(RPMBUILD) -bb \
		--define "_sourcedir $(CURDIR)/$(DISTDIR)" \
		--define "_srcrpmdir $(CURDIR)/$(DISTDIR)" \
		--define "_rpmdir $(CURDIR)/$(DISTDIR)" \
		transmitter.spec

install:
	@test -x $(BINARY) || { echo "error: $(BINARY) not found; run 'make build' first" >&2; exit 1; }
	install -Dm755 $(BINARY) $(DESTDIR)$(BINDIR)/transmitter
	install -Dm644 data/$(APP_ID).desktop $(DESTDIR)$(APPDIR)/$(APP_ID).desktop
	install -Dm644 data/$(APP_ID).metainfo.xml $(DESTDIR)$(METAINFODIR)/$(APP_ID).metainfo.xml
	install -Dm644 assets/icons/scalable/apps/$(APP_ID).svg $(DESTDIR)$(ICONDIR)/$(APP_ID).svg
	install -Dm644 data/nautilus/transmitter.py $(DESTDIR)$(NAUTILUSPYDIR)/transmitter.py
	install -Dm755 "data/nautilus/scripts/Send via QR" "$(DESTDIR)$(NAUTILUSSCRIPTSDIR)/Send via QR"
	install -Dm644 locales/en.toml $(DESTDIR)$(LOCALEDIR)/en.toml
	install -Dm644 locales/ru.toml $(DESTDIR)$(LOCALEDIR)/ru.toml
	install -Dm644 locales/zh_CN.toml $(DESTDIR)$(LOCALEDIR)/zh_CN.toml
	install -Dm644 locales/es.toml $(DESTDIR)$(LOCALEDIR)/es.toml
	install -Dm644 locales/fr.toml $(DESTDIR)$(LOCALEDIR)/fr.toml
	install -Dm644 locales/de.toml $(DESTDIR)$(LOCALEDIR)/de.toml
	-gtk-update-icon-cache -qtf $(DESTDIR)$(DATADIR)/icons/hicolor 2>/dev/null || true
	-update-desktop-database $(DESTDIR)$(APPDIR) 2>/dev/null || true
	-appstreamcli refresh-cache --force 2>/dev/null || true

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/transmitter
	rm -f $(DESTDIR)$(APPDIR)/$(APP_ID).desktop
	rm -f $(DESTDIR)$(METAINFODIR)/$(APP_ID).metainfo.xml
	rm -f $(DESTDIR)$(ICONDIR)/$(APP_ID).svg
	rm -f $(DESTDIR)$(NAUTILUSPYDIR)/transmitter.py
	rm -f "$(DESTDIR)$(NAUTILUSSCRIPTSDIR)/Send via QR"
	rm -rf $(DESTDIR)$(LOCALEDIR)
	-gtk-update-icon-cache -qtf $(DESTDIR)$(DATADIR)/icons/hicolor 2>/dev/null || true
	-update-desktop-database $(DESTDIR)$(APPDIR) 2>/dev/null || true
	-appstreamcli refresh-cache --force 2>/dev/null || true

clean:
	cargo clean

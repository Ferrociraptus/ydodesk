# Run from the repository root with make -f packaging/Makefile.
SHELL := /bin/bash
.SHELLFLAGS := -e -o pipefail -c
VERSION := $(shell cargo metadata --format-version 1 --no-deps --locked | jq -er '.packages[] | select(.name=="ydodesk") | .version')
TARGET := x86_64-unknown-linux-musl
OUT := $(CURDIR)/target/packages
STAGE := $(OUT)/stage
DEB := $(OUT)/ydodesk_$(VERSION)-1_amd64.deb
RPM := $(OUT)/ydodesk-$(VERSION)-1.x86_64.rpm
BINARY := $(STAGE)/ydodesk
.PHONY: all build deb rpm verify

all: verify

build:
	test -n "$(VERSION)"
	cargo build --locked --release --target $(TARGET)
	install -Dm755 target/$(TARGET)/release/ydodesk $(BINARY)
	strip --strip-unneeded --remove-section=.comment $(BINARY)
	install -m644 README.md $(STAGE)/README.md
	$(BINARY) --version
	$(BINARY) --skill | cmp - prompts/SKILL.md

deb: build
	mkdir -p $(STAGE)/deb/DEBIAN
	sed 's/@VERSION@/$(VERSION)/g' packaging/debian.control > $(STAGE)/deb/DEBIAN/control
	install -Dm755 $(BINARY) $(STAGE)/deb/usr/bin/ydodesk
	install -Dm644 README.md $(STAGE)/deb/usr/share/doc/ydodesk/README.md
	dpkg-deb --root-owner-group --build $(STAGE)/deb $(DEB)

rpm: build
	rpmbuild -bb --define "_tmppath $(STAGE)" --define "_topdir $(STAGE)/rpm" --define "_sourcedir $(STAGE)" \
	  --define "ydodesk_version $(VERSION)" packaging/ydodesk.spec
	install -m644 $(STAGE)/rpm/RPMS/x86_64/$(notdir $(RPM)) $(RPM)

verify: deb rpm
	test "$$(dpkg-deb -f $(DEB) Version)" = "$(VERSION)-1"
	test "$$(rpm -qp --qf '%{VERSION}-%{RELEASE}' $(RPM))" = "$(VERSION)-1"
	dpkg-deb --fsys-tarfile $(DEB) | tar -xOf - ./usr/bin/ydodesk | cmp - $(BINARY)
	rpm2cpio $(RPM) > $(STAGE)/payload.cpio
	cpio --quiet -i --to-stdout ./usr/bin/ydodesk < $(STAGE)/payload.cpio | cmp - $(BINARY)
	cd $(OUT) && sha256sum $(notdir $(DEB)) $(notdir $(RPM)) > SHA256SUMS
	cd $(OUT) && sha256sum -c SHA256SUMS

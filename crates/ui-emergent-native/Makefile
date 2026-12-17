export CARGO_BUILD_JOBS := 2
export CARGO_TARGET_DIR ?= $(abspath ../../target)
APP := $(HOME)/Applications/CE-Net-Digital-Twin.app
MAC := $(APP)/Contents/MacOS/ui-emergent-native
AGENT := com.ce.emergent-dashboard-open
PLIST := $(HOME)/Library/LaunchAgents/$(AGENT).plist
DOMAIN := gui/$(shell id -u)
PROFILE ?= release
BIN := $(CARGO_TARGET_DIR)/$(PROFILE)
.PHONY: build test macos install-macos activate linux

test:
	cargo test --locked

build:
	cargo build --locked --release

macos: build
	cargo build --locked --release --example icon
	$(MAKE) install-macos activate

install-macos:
	mkdir -p "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources" "$(HOME)/Library/LaunchAgents" "$(HOME)/Library/Logs/ce-emergent-dashboard"
	"$(BIN)/examples/icon" "$(BIN)/Twin.iconset"
	iconutil -c icns "$(BIN)/Twin.iconset" -o "$(APP)/Contents/Resources/Twin.icns"
	install -m 644 packaging/Info.plist "$(APP)/Contents/Info.plist"
	install -m 755 "$(BIN)/ui-emergent-native" "$(MAC).next"
	mv -f "$(MAC).next" "$(MAC)"
	codesign --force --sign - "$(APP)"
	codesign --verify --strict "$(APP)"

activate:
	install -m 644 packaging/$(AGENT).plist "$(PLIST).next"
	plutil -insert ProgramArguments.0 -string "$(MAC)" "$(PLIST).next"
	plutil -replace StandardErrorPath -string "$(HOME)/Library/Logs/ce-emergent-dashboard/native.log" "$(PLIST).next"
	plutil -replace EnvironmentVariables.PATH -string "$(HOME)/.local/bin:$(HOME)/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin" "$(PLIST).next"
	plutil -lint "$(PLIST).next"
	-launchctl bootout "$(DOMAIN)/$(AGENT)"
	mv -f "$(PLIST).next" "$(PLIST)"
	launchctl enable "$(DOMAIN)/$(AGENT)"
	launchctl bootstrap "$(DOMAIN)" "$(PLIST)"

# Stage into DESTDIR for an image, or install on the local CE OS laptop.
linux:
	install -d "$(DESTDIR)/usr/local/bin" "$(DESTDIR)/etc/xdg/autostart" "$(DESTDIR)/usr/share/applications" "$(DESTDIR)/opt/ce-os/cells/ui-emergent-native/.cell"
	install -m755 "$(BIN)/ui-emergent-native" "$(DESTDIR)/usr/local/bin/ui-emergent-native"
	install -m644 packaging/ce-ops.desktop "$(DESTDIR)/etc/xdg/autostart/ce-ops.desktop"
	install -m644 packaging/ce-ops.desktop "$(DESTDIR)/usr/share/applications/ce-ops.desktop"
	install -m644 .cell/dna.json "$(DESTDIR)/opt/ce-os/cells/ui-emergent-native/.cell/dna.json"

	if test -f "$(DESTDIR)/usr/local/bin/ce-ops" && ! test -L "$(DESTDIR)/usr/local/bin/ce-ops"; then cp -pn "$(DESTDIR)/usr/local/bin/ce-ops" "$(DESTDIR)/usr/local/bin/ce-ops-diagnostics"; fi
	ln -sfn ui-emergent-native "$(DESTDIR)/usr/local/bin/ce-ops"

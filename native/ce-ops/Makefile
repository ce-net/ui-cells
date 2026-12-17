# The owner deployer calls build as the desktop user, then install as root.
export CARGO_BUILD_JOBS := 2
.PHONY: build install check
build:
	rustc --version
	cargo --version
	cargo test --workspace --locked
	cargo build --workspace --release --locked
	target/release/ce-ops --earnings-json >/dev/null

install:
	test -s /etc/ce-os/identity/sovereign.key
	test -s /etc/ce-os/identity/owner-root.pub
	test -s /etc/ce-os/ops-fleet.json
	install -d -m755 /etc/ce-os/ops-identity
	install -m644 /etc/ce-os/identity/owner-root.pub /etc/ce-os/identity/sovereign.pub /etc/ce-os/ops-identity/
	install -d -o defab -g defab -m 2770 /home/defab/ce-os/synced/ops-earnings
	install -d /usr/local/bin /opt/ce-os/cells/ce-ops/.cell /etc/xdg/autostart
	install -m644 .cell/dna.json /opt/ce-os/cells/ce-ops/.cell/dna.json
	install -m755 target/release/ce-ops-report /usr/local/bin/ce-ops-report.new
	install -m755 target/release/ce-ops /usr/local/bin/ce-ops-diagnostics.new
	install -m644 deploy/ce-ops-report.service /etc/systemd/system/ce-ops-report.service
	mv -f /usr/local/bin/ce-ops-report.new /usr/local/bin/ce-ops-report
	mv -f /usr/local/bin/ce-ops-diagnostics.new /usr/local/bin/ce-ops-diagnostics
	if ! test -x /usr/local/bin/ui-emergent-native; then \
		install -m644 deploy/ce-ops.desktop /etc/xdg/autostart/ce-ops.desktop; \
		ln -sfn ce-ops-diagnostics /usr/local/bin/ce-ops; \
	fi
	systemctl daemon-reload
	systemctl enable ce-ops-report.service
	systemctl restart ce-ops-report.service

check:
	systemctl is-enabled ce-ops-report.service
	systemctl is-active ce-ops-report.service
	test -x /usr/local/bin/ce-ops
	test -f /etc/xdg/autostart/ce-ops.desktop
	runuser -u defab -- /usr/local/bin/ce-ops-diagnostics --earnings-json

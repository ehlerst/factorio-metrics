#!/bin/bash

set -e

TARGET=$1
ARCH=$(echo $TARGET | cut -d'-' -f1)

# Create the deb package structure
mkdir -p deb/DEBIAN
mkdir -p deb/usr/bin
mkdir -p deb/usr/share/doc/factorio-metrics-exporter
mkdir -p deb/etc/systemd/system

# Copy binary
cp "target/$TARGET/release/factorio-metrics-exporter" deb/usr/bin/

# Create control file
cat > deb/DEBIAN/control << EOF
Package: factorio-metrics-exporter
Version: 0.1.0
Section: utils
Priority: optional
Architecture: $ARCH
Depends: libc6 (>= 2.27)
Maintainer: Factorio Metrics Team
Description: Factorio metrics exporter for extracting factory/game metrics from save files
EOF

# Create copyright file
cat > deb/usr/share/doc/factorio-metrics-exporter/copyright << EOF
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: factorio-metrics-exporter
Source: https://github.com/your-team/factorio-metrics

Files: *
Copyright: 2026 Factorio Metrics Team
License: MIT
EOF

# Create systemd service file
cat > deb/etc/systemd/system/factorio-metrics-exporter.service << EOF
[Unit]
Description=Factorio Metrics Exporter
After=network.target

[Service]
Type=simple
User=factorio-metrics
Group=factorio-metrics
ExecStart=/usr/bin/factorio-metrics-exporter
Restart=always

[Install]
WantedBy=multi-user.target
EOF

# Copy existing scripts
cp packaging/scripts/postinstall.sh deb/DEBIAN/postinst
cp packaging/scripts/preremove.sh deb/DEBIAN/preremove

chmod +x deb/DEBIAN/postinst
chmod +x deb/DEBIAN/preremove

# Build the package
dpkg-deb --build deb "factorio-metrics-exporter_${ARCH}.deb"

# Clean up
rm -rf deb
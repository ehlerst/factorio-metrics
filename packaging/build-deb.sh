#!/bin/bash
# Build .deb package for factorio-metrics-exporter

set -e

# Configuration
PACKAGE_NAME="factorio-metrics-exporter"
VERSION="0.1.0"
ARCHITECTURE="amd64"
BUILD_DIR="/tmp/${PACKAGE_NAME}-${VERSION}"
DEB_DIR="${BUILD_DIR}/DEBIAN"
CONTROL_FILE="${DEB_DIR}/control"
CONFFILES_FILE="${DEB_DIR}/conffiles"

# Create directory structure
mkdir -p "${BUILD_DIR}/usr/local/bin"
mkdir -p "${BUILD_DIR}/lib/systemd/system"
mkdir -p "${BUILD_DIR}/etc/default"
mkdir -p "${DEB_DIR}"

# Build the release binary
cd /home/tim/git/factorio-metrics
cargo build --release --bin factorio-metrics-exporter

# Copy the binary
cp target/release/factorio-metrics-exporter "${BUILD_DIR}/usr/local/bin/"

# Copy systemd service file
cp factorio-metrics-exporter.service "${BUILD_DIR}/lib/systemd/system/"
chmod 644 "${BUILD_DIR}/lib/systemd/system/factorio-metrics-exporter.service"

# Copy default configuration file
cp factorio-metrics-exporter.default "${BUILD_DIR}/etc/default/"
chmod 644 "${BUILD_DIR}/etc/default/factorio-metrics-exporter.default"

# Create control file
cat > "${CONTROL_FILE}" << EOF
Package: ${PACKAGE_NAME}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCHITECTURE}
Depends: libc6 (>= 2.35)
Maintainer: Factorio Metrics Team
Description: Factorio Metrics Exporter
 Exports metrics from Factorio save files to Prometheus and/or OTLP.
EOF

# Create conffiles list
echo "/etc/default/factorio-metrics-exporter" > "${CONFFILES_FILE}"

# Build the .deb package
dpkg-deb --build "${BUILD_DIR}" "${PACKAGE_NAME}_${VERSION}_${ARCHITECTURE}.deb"

# Clean up
rm -rf "${BUILD_DIR}"

echo "Created ${PACKAGE_NAME}_${VERSION}_${ARCHITECTURE}.deb"
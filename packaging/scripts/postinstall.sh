#!/bin/bash
# Post-installation script for factorio-metrics-exporter

# Create factorio user and group if they don't exist
if ! id "factorio" &>/dev/null; then
    groupadd -r factorio || true
    useradd -r -g factorio -d /var/lib/factorio -s /sbin/nologin factorio || true
fi

# Set proper permissions
chown -R factorio:factorio /var/lib/factorio 2>/dev/null || true

exit 0
#!/bin/bash
# Pre-remove script for factorio-metrics-exporter

# Stop the service if it's running
if systemctl is-active --quiet factorio-metrics-exporter.service; then
    systemctl stop factorio-metrics-exporter.service
fi

exit 0
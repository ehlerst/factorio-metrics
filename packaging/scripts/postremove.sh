#!/bin/bash
# Post-remove script for factorio-metrics-exporter

# Remove the factorio user and group if they exist and are unused
if id "factorio" &>/dev/null; then
    # Check if any processes are running as factorio user
    if ! pgrep -u factorio &>/dev/null; then
        userdel factorio 2>/dev/null || true
        groupdel factorio 2>/dev/null || true
    fi
fi

exit 0
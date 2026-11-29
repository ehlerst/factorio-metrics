#!/bin/bash

echo "Verifying factorio-metrics-exporter packaging setup..."

# Check that all required files exist
FILES=(
    "factorio-metrics-exporter.service"
    "factorio-metrics-exporter.default"
    "packaging/scripts/postinstall.sh"
    "packaging/scripts/preremove.sh"
    "packaging/scripts/postremove.sh"
    "packaging/build-deb.sh"
)

echo "Checking required files:"
for file in "${FILES[@]}"; do
    if [ -f "$file" ]; then
        echo "  ✓ $file"
    else
        echo "  ✗ $file (missing)"
        exit 1
    fi
done

# Check that the binary compiles
echo "Checking that factorio-metrics-exporter binary compiles..."
cd factorio-parser
cargo build --bin factorio-metrics-exporter
if [ $? -eq 0 ]; then
    echo "  ✓ Binary compiles successfully"
else
    echo "  ✗ Binary compilation failed"
    exit 1
fi

# Check that workspace builds
echo "Checking workspace compilation..."
cd ..
cargo check --workspace
if [ $? -eq 0 ]; then
    echo "  ✓ Workspace compiles successfully"
else
    echo "  ✗ Workspace compilation failed"
    exit 1
fi

echo "All verifications passed!"
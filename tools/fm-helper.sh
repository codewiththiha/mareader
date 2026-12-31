#!/usr/bin/env bash
# Builds the macOS 26 Apple Intelligence helper.

# Set SIGN_IDENTITY to the signing certificate before running.

set -euo pipefail
cd "$(dirname "$0")/.."
# The helper must speak the protocol of the fm-bridge crate we link.
if grep -q 'fm-bridge?rev=' Cargo.lock; then
  rev=$(grep -o 'fm-bridge?rev=[0-9a-f]*' Cargo.lock | head -1 | cut -d= -f2)
  src=.cache/ref/fm-bridge
  if [ ! -d "$src/.git" ]; then
    git clone -q https://github.com/codewiththiha/fm-bridge.git "$src"
  fi
  git -C "$src" fetch -q origin "$rev"
  git -C "$src" checkout -q --detach "$rev"
else
  version=$(sed -n '/^name = "fm-bridge"$/{n;s/^version = "\(.*\)"/\1/p;}' Cargo.lock)
  [ -n "$version" ] || { echo "error: fm-bridge is not in Cargo.lock" >&2; exit 1; }
  src=".cache/ref/fm-bridge-$version"
  if [ ! -f "$src/scripts/build-helper.sh" ]; then
    mkdir -p .cache/ref
    curl -fsSL "https://crates.io/api/v1/crates/fm-bridge/$version/download" \
      -o ".cache/ref/fm-bridge-$version.crate"
    tar -xzf ".cache/ref/fm-bridge-$version.crate" -C .cache/ref
  fi
  rev="crates.io $version"
fi
BUNDLE_ID="${BUNDLE_ID:-com.codewiththiha.mareader.FMBridge}" \
  "$src/scripts/build-helper.sh" "$PWD/apps/mareader/helper"
echo "built apps/mareader/helper/FMBridge from fm-bridge $rev"

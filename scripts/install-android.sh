#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 || ! -f "$1" ]]; then
  echo "Usage: $0 <debug.apk> [adb-device-serial]" >&2
  exit 2
fi

if ! command -v adb >/dev/null 2>&1; then
  echo "adb is required" >&2
  exit 1
fi

devices="$(adb devices)"
if [[ $# -eq 2 ]]; then
  serial="$2"
  if ! awk -v serial="$serial" '$1 == serial && $2 == "device" { found = 1 } END { exit !found }' <<< "$devices"; then
    echo "Device is not connected and authorized: $serial" >&2
    exit 1
  fi
else
  connected="$(awk '$2 == "device" { print $1 }' <<< "$devices")"
  if [[ -z "$connected" || "$connected" == *$'\n'* ]]; then
    echo "Connect exactly one authorized device or supply its adb serial" >&2
    exit 1
  fi
  serial="$connected"
fi

package="com.draftnote.desktop"
if [[ "$(adb -s "$serial" shell pm path "$package")" == package:* ]]; then
  echo "Uninstalling $package on $serial (app-private data will be removed; shared directory is not deleted)"
  adb -s "$serial" uninstall "$package"
fi
adb -s "$serial" install "$1"
echo "Installed on $serial. Grant shared storage access again when prompted; Documents/Draftnote is not removed."

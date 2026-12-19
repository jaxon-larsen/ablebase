#!/usr/bin/env bash
# Reclaim large hosted-runner SDKs only while free space is below a job threshold.
set -euo pipefail
threshold_gb="${1:?usage: reclaim-disk.sh THRESHOLD_GB}"
threshold_kb=$((threshold_gb * 1024 * 1024))

echo "Disk before cleanup (threshold ${threshold_gb} GiB):"
df -h
avail="$(df -Pk / | awk 'NR==2 { print $4 }')"
if [ "$avail" -ge "$threshold_kb" ]; then
  echo "Skipping SDK deletion; free space is already above the job threshold"
  exit 0
fi

for path in /usr/share/dotnet /usr/local/lib/android /opt/ghc /opt/hostedtoolcache/CodeQL; do
  avail="$(df -Pk / | awk 'NR==2 { print $4 }')"
  if [ "$avail" -ge "$threshold_kb" ]; then
    echo "Reached free-space threshold; stopping cleanup"
    break
  fi
  echo "Removing $path"
  sudo rm -rf "$path"
  df -h
done

avail="$(df -Pk / | awk 'NR==2 { print $4 }')"
if [ "$avail" -lt "$threshold_kb" ]; then
  echo "::warning::Free space is still below ${threshold_gb} GiB after SDK cleanup"
fi

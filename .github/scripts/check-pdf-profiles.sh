#!/usr/bin/env bash
# Validate exported PDFs against PDF/A-2a and PDF/UA-1 with a pinned veraPDF.
# Set VERAPDF to use an installed copy.
set -euo pipefail
samples="${1:?usage: check-pdf-profiles.sh SAMPLE_DIR}"
version=1.30.4
sha256=04415ef3f149526a3048b9889723e81320ddf013bd891bcc7f0f297f3eadcc23

if [ -z "${VERAPDF:-}" ]; then
  work="$(mktemp -d)"
  curl -fsSL --retry 3 -o "$work/verapdf.zip" \
    "https://software.verapdf.org/rel/${version%.*}/verapdf-greenfield-$version-installer.zip"
  echo "$sha256  $work/verapdf.zip" | sha256sum -c -
  unzip -q "$work/verapdf.zip" -d "$work"
  cat > "$work/install.xml" <<XML
<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<AutomatedInstallation langpack="eng">
<com.izforge.izpack.panels.htmlhello.HTMLHelloPanel id="welcome"/>
<com.izforge.izpack.panels.target.TargetPanel id="install_dir"><installpath>$work/app</installpath></com.izforge.izpack.panels.target.TargetPanel>
<com.izforge.izpack.panels.packs.PacksPanel id="sdk_pack_select"><pack index="0" name="veraPDF GUI" selected="true"/><pack index="1" name="veraPDF Mac and *nix Scripts" selected="true"/></com.izforge.izpack.panels.packs.PacksPanel>
<com.izforge.izpack.panels.install.InstallPanel id="install"/>
<com.izforge.izpack.panels.finish.FinishPanel id="finish"/>
</AutomatedInstallation>
XML
  java -jar "$(find "$work" -name '*installer*.jar' | head -n 1)" "$work/install.xml"
  VERAPDF="$work/app/verapdf"
fi

shopt -s nullglob
files=("$samples"/*.pdf)
if [ "${#files[@]}" -eq 0 ]; then
  echo "No sample PDFs in $samples" >&2
  exit 1
fi
failed=0
for profile in 2a ua1; do
  for file in "${files[@]}"; do
    # Read the verdict itself: an exit code alone can hide a file that was skipped.
    report="$("$VERAPDF" -f "$profile" --format text "$file" || true)"
    echo "$report"
    grep -q "^PASS .* $profile" <<<"$report" || failed=1
  done
done
exit "$failed"
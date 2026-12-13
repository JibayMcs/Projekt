#!/bin/sh
# UI audit of Projekt (see docs/gui-test.md, "Audit de l'interface", and docs/dev/ui-audit/CHARTE.md).
#
# Usage: sh scripts/ui-audit.sh [zone...]
#
# Plays every scenario of scripts/gui-test/audit/<zone>/*.scenario (all zones when none is given)
# with scripts/gui-test.sh, at 1600x900 then 1280x720 (PROJEKT_UI_AUDIT_SIZES overrides the list),
# the Projekt window filling the test screen. Captures go to target/ui-audit/<size>/<zone>/<scenario>/,
# then target/ui-audit/report.txt sums up the scenarios, their steps and the detector defects.
#
# Exit code: 0 if every scenario passed its checks and the detector found no unmarked defect,
# 1 otherwise, 2 if the environment or the arguments are wrong.
set -u

root=$(cd "$(dirname "$0")/.." && pwd)
audit="$root/scripts/gui-test/audit"
output=${PROJEKT_UI_AUDIT_OUTPUT:-"$root/target/ui-audit"}
sizes=${PROJEKT_UI_AUDIT_SIZES:-"1600x900 1280x720"}

if [ $# -eq 0 ]; then
    set --
    for d in "$audit"/*/; do
        zone=$(basename "$d")
        [ "$zone" = fixtures ] && continue
        set -- "$@" "$zone"
    done
fi
for zone in "$@"; do
    if [ "$zone" = fixtures ] || [ ! -d "$audit/$zone" ]; then
        echo "ui-audit: unknown zone: $zone (folders of scripts/gui-test/audit/)" >&2
        exit 2
    fi
done

# The previous captures of the audited zones are removed: the report only reads this run.
for size in $sizes; do
    for zone in "$@"; do
        rm -rf "${output:?}/$size/$zone"
    done
done
mkdir -p "$output" || exit 2

for size in $sizes; do
    for zone in "$@"; do
        for scenario in "$audit/$zone"/*.scenario; do
            [ -f "$scenario" ] || continue
            name=$(basename "$scenario" .scenario)
            dir="$output/$size/$zone/$name"
            mkdir -p "$dir"
            echo "ui-audit: $size $zone/$name"
            PROJEKT_GUI_TEST_SCREEN=$size sh "$root/scripts/gui-test.sh" "$scenario" "$dir" > "$dir/run.log" 2>&1
            rc=$?
            echo "$rc" > "$dir/status"
            if [ "$rc" -eq 2 ]; then
                echo "ui-audit: environment or scenario error, see $dir/run.log" >&2
                cat "$dir/run.log" >&2
                exit 2
            fi
        done
    done
done

python3 -I "$root/scripts/gui-test/painted.py" audit "$output" "$sizes" "$@" > "$output/report.txt"
rc=$?
tail -n 1 "$output/report.txt"
echo "ui-audit: report in $output/report.txt"
exit "$rc"

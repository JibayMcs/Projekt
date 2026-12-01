#!/bin/sh
# Visual test bench of the Projekt editor (see docs/gui-test.md).
#
# Usage: sh scripts/gui-test.sh <scenario.scenario> [output folder]
#
# Runs Projekt under Xvfb (1600x900x24 screen, private X server: nothing is displayed on the
# user's screen), on a temporary COPY of the scenario's project, then plays the scenario with
# xdotool and saves a PNG capture after each step. The output folder also receives
# report.txt (one line per step) and projekt.log.
#
# Safety: PROJEKT_MCP=0, and XDG_CONFIG_HOME / XDG_DATA_HOME / XDG_CACHE_HOME point to a
# temporary folder. The autosave therefore writes into that folder and never into the user's
# real session; the original project is never modified.
set -u

root=$(cd "$(dirname "$0")/.." && pwd)

# Relaunched under a private X server (xvfb-run): without it, the window would go to the current screen.
if [ -z "${PROJEKT_GUI_TEST_XVFB:-}" ]; then
    for tool in xvfb-run xdotool import python3; do
        if ! command -v "$tool" >/dev/null 2>&1; then
            echo "gui-test: missing tool: $tool" >&2
            exit 2
        fi
    done
    exec env PROJEKT_GUI_TEST_XVFB=1 xvfb-run -a -s "-screen 0 1600x900x24" sh "$root/scripts/gui-test.sh" "$@"
fi

if [ $# -lt 1 ] || [ ! -f "$1" ]; then
    echo "usage: sh scripts/gui-test.sh <scenario.scenario> [output folder]" >&2
    exit 2
fi
scenario=$1
scenario_name=$(basename "$scenario" .scenario)
output=${2:-"$root/target/gui-test/$scenario_name"}

project_rel=$(sed -n 's/^project //p' "$scenario" | head -n 1)
if [ -z "$project_rel" ] || [ ! -f "$root/$project_rel" ]; then
    echo "gui-test: the scenario must start with \"project <path relative to the root>\" ($project_rel)" >&2
    exit 2
fi
bin=${PROJEKT_BIN:-${CARGO_TARGET_DIR:-$root/target}/release/projekt}
if [ ! -x "$bin" ]; then
    echo "gui-test: binary missing: $bin (cargo build --release -p projekt-app)" >&2
    exit 2
fi

PAUSE=${PROJEKT_GUI_TEST_PAUSE:-0.6}
DELAY=${PROJEKT_GUI_TEST_DELAY:-20}
FAILURES=0
STEP=0

tmp=$(mktemp -d "${TMPDIR:-/tmp}/gui-test.XXXXXX")
app_pid=""
cleanup() {
    if [ -n "$app_pid" ]; then
        kill "$app_pid" 2>/dev/null
        wait "$app_pid" 2>/dev/null
    fi
    rm -rf "$tmp"
}
trap cleanup EXIT INT TERM

mkdir -p "$output" "$tmp/config" "$tmp/data" "$tmp/cache" || exit 2
cp -R "$(dirname "$root/$project_rel")" "$tmp/project" || exit 2
project="$tmp/project/$(basename "$project_rel")"
positions="$tmp/positions.json"
report="$output/report.txt"
: > "$report"

log() {
    echo "$*" | tee -a "$report"
}

# Application settings: no MCP, test helpers, and everything in the temporary folder.
# Wayland is ruled out so that the window speaks X11, the only server here.
env -u WAYLAND_DISPLAY WINIT_UNIX_BACKEND=x11 \
    PROJEKT_MCP=0 PROJEKT_GUI_TEST=1 PROJEKT_GUI_TEST_POSITIONS="$positions" \
    PROJEKT_MCP_PORT=47921 PROJEKT_LINK_PORT=47920 \
    XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" XDG_CACHE_HOME="$tmp/cache" \
    "$bin" --no-mcp "$project" > "$output/projekt.log" 2>&1 &
app_pid=$!

win=""
i=0
while [ -z "$win" ]; do
    win=$(xdotool search --onlyvisible --name '^Projekt$' 2>/dev/null | head -n 1)
    if [ -n "$win" ]; then
        break
    fi
    if ! kill -0 "$app_pid" 2>/dev/null; then
        echo "gui-test: Projekt exited before opening its window (see $output/projekt.log)" >&2
        exit 1
    fi
    i=$((i + 1))
    if [ "$i" -gt $((DELAY * 2)) ]; then
        echo "gui-test: Projekt window not found" >&2
        exit 1
    fi
    sleep 0.5
done
xdotool windowmove "$win" 0 0 2>/dev/null
# Without a window manager, the keyboard focus does not follow the mouse: Ctrl+wheel and the
# keys would then be sent elsewhere. The test window is therefore given the focus.
xdotool windowfocus --sync "$win" 2>/dev/null
eval "$(xdotool getwindowgeometry --shell "$win")"
OX=${X:-0}
OY=${Y:-0}
log "window $win at ($OX,$OY); scenario $scenario; project $project_rel (copy)"

# Waits for the editor to write its positions (first frame of the Editor tab).
i=0
while [ ! -s "$positions" ]; do
    i=$((i + 1))
    if [ "$i" -gt $((DELAY * 2)) ]; then
        echo "gui-test: no position recorded by the editor (see $output/projekt.log)" >&2
        exit 1
    fi
    sleep 0.5
done

# Position of a node: output "X Y WIDTH" (screen pixels), or code 3/4 if absent/out of the area.
locate() {
    read_out=$(python3 -I "$root/scripts/gui-test/node.py" "$positions" "$1" 2>"$tmp/error")
    rc=$?
    if [ "$rc" -eq 0 ]; then
        set -- $read_out
        lx=$(($1 + OX))
        ly=$(($2 + OY))
        lw=$3
    else
        LOCATE_ERROR=$(cat "$tmp/error")
    fi
    return "$rc"
}

# One wheel notch with Ctrl: without Ctrl, the wheel scrolls the editor instead of zooming.
# Button 4: zoom in; button 5: zoom out.
notch() {
    xdotool keydown ctrl click --repeat "$2" "$1"
    xdotool keyup ctrl
}

capture() {
    slug=$(printf '%s' "$1" | tr -cs 'A-Za-z0-9' '-' | cut -c1-40)
    png=$(printf '%s/%02d-%s.png' "$output" "$STEP" "$slug")
    import -window root "$png" 2>/dev/null || log "capture failed: $png"
}

next_step() {
    STEP=$((STEP + 1))
}

fail() {
    FAILURES=$((FAILURES + 1))
    log "  FAILURE: $*"
}

# View zoom ("zoom" field of the positions file), empty if absent.
current_zoom() {
    python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("zoom", ""))' "$positions" 2>/dev/null
}

# Wheel zoom at (x, y) until the view zoom reaches the given value (within 25%: one wheel notch changes the zoom by a factor of about 1.5).
zoom_to() {
    target=$1
    mx=$2
    my=$3
    xdotool mousemove "$((mx + OX))" "$((my + OY))"
    n=0
    while [ "$n" -lt 60 ]; do
        sleep 0.35
        z=$(current_zoom)
        [ -n "$z" ] || { fail "zoom-to: unknown zoom (PROJEKT_GUI_TEST_POSITIONS missing?)"; return; }
        ok=$(awk -v z="$z" -v c="$target" 'BEGIN { d = z / c - 1; print (d < 0.25 && d > -0.25) ? 1 : 0 }')
        if [ "$ok" -eq 1 ]; then
            log "  view zoom: $z (target $target, $n notches)"
            return
        fi
        if awk -v z="$z" -v c="$target" 'BEGIN { exit !(z < c) }'; then notch 4 1; else notch 5 1; fi
        n=$((n + 1))
    done
    fail "zoom-to: target $target not reached (zoom $z)"
}

# Wheel zoom on a node until the given factor (relative to its width at the start of the step).
# Factor > 1: zoom in (wheel up); factor < 1: zoom out.
zoom_node() {
    name=$1
    factor=$2
    locate "$name" || { fail "zoom: $LOCATE_ERROR"; return; }
    width0=$lw
    n=0
    while [ "$n" -lt 40 ]; do
        ratio=$(awk -v a="$lw" -v b="$width0" 'BEGIN { printf "%.3f", a / b }')
        reached=$(awk -v r="$ratio" -v f="$factor" 'BEGIN { if (f > 1) print (r >= f) ? 1 : 0; else print (r <= f) ? 1 : 0 }')
        if [ "$reached" -eq 1 ]; then
            log "  zoom \"$name\": width x$ratio (target x$factor after $n notches)"
            return
        fi
        button=4
        if awk -v f="$factor" 'BEGIN { exit !(f < 1) }'; then
            button=5
        fi
        xdotool mousemove "$lx" "$ly"
        notch "$button" 1
        sleep 0.25
        n=$((n + 1))
        if ! locate "$name"; then
            fail "zoom: $LOCATE_ERROR"
            return
        fi
    done
    fail "zoom \"$name\": target x$factor not reached (width x$ratio after 40 notches, editor zoom limit?)"
}

play() {
    line=$1
    cmd=${line%% *}
    arg=""
    case "$line" in
        *" "*) arg=${line#* } ;;
    esac
    case "$cmd" in
        wait)
            sleep "$arg" ;;
        move)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" ;;
        click)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1 ;;
        right-click)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 3 ;;
        shift-drag)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))"; sleep 0.3
            xdotool keydown shift; sleep 0.2
            xdotool mousedown 1; sleep 0.2
            xdotool mousemove "$(($3 + OX))" "$(($4 + OY))"; sleep 0.3
            xdotool mouseup 1; sleep 0.2
            xdotool keyup shift ;;
        drag)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))"; sleep 0.3
            xdotool mousedown 1; sleep 0.3
            xdotool mousemove "$(( ($1 + $3) / 2 + OX))" "$(( ($2 + $4) / 2 + OY))"; sleep 0.3
            xdotool mousemove "$(($3 + OX))" "$(($4 + OY))"; sleep 0.4
            xdotool mouseup 1 ;;
        drop)
            # File drop (paths relative to the repository root, separated by spaces) at the point
            # where the mouse is: see `Positions::drop_request` in gui_test.rs.
            : > "$positions.drop.tmp"
            for f in $arg; do
                case "$f" in /*) echo "$f" ;; *) echo "$root/$f" ;; esac >> "$positions.drop.tmp"
            done
            mv "$positions.drop.tmp" "$positions.drop" ;;
        double-click)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click --repeat 2 --delay 120 1 ;;
        wheel)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))"
            if [ "$3" -ge 0 ]; then
                notch 4 "$3"
            else
                notch 5 "$((-$3))"
            fi ;;
        key)
            xdotool key -- "$arg" ;;
        check-node)
            if locate "$arg"; then
                log "  node \"$arg\" visible at ($lx,$ly), width ${lw}px"
            else
                fail "$LOCATE_ERROR"
                python3 -I "$root/scripts/gui-test/node.py" "$positions" 2>/dev/null | sed 's/^/    recorded node: /' >> "$report"
            fi ;;
        wait-node)
            i=0
            while ! locate "$arg"; do
                i=$((i + 1))
                if [ "$i" -gt $((DELAY * 2)) ]; then
                    fail "wait: $LOCATE_ERROR"
                    return 0
                fi
                sleep 0.5
            done
            log "  node \"$arg\" present" ;;
        click-body|click-tree)
            # Click in the body (preview) of an editor node, or on its row in the tree.
            mode=body
            [ "$cmd" = click-tree ] && mode=tree
            if read_out=$(python3 -I "$root/scripts/gui-test/node.py" "$positions" "$arg" "$mode" 2>"$tmp/error"); then
                set -- $read_out
                xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1
            else
                fail "$(cat "$tmp/error")"
            fi ;;
        click-audio-source)
            # Opens the "Son à analyser" list of the panel: waits for it to be recorded (the panel
            # updates on the next frame), then clicks its center.
            i=0
            while ! read_out=$(python3 -I "$root/scripts/gui-test/node.py" "$positions" - audio-source 2>"$tmp/error"); do
                i=$((i + 1))
                if [ "$i" -gt $((DELAY * 2)) ]; then
                    fail "$(cat "$tmp/error")"
                    return 0
                fi
                sleep 0.5
            done
            set -- $read_out
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1 ;;
        click-up)
            if read_out=$(python3 -I "$root/scripts/gui-test/node.py" "$positions" - up 2>"$tmp/error"); then
                set -- $read_out
                xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1
            else
                fail "$(cat "$tmp/error")"
            fi ;;
        check-panel|check-level)
            # The parameters panel shows the given node / the editor shows the given component
            # ("Projet" for the root). Read several times: the interface updates on the next frame.
            mode=panel
            [ "$cmd" = check-level ] && mode=level
            i=0
            read_out=""
            while [ "$i" -lt 12 ]; do
                read_out=$(python3 -I "$root/scripts/gui-test/node.py" "$positions" - "$mode" 2>/dev/null)
                [ "$read_out" = "$arg" ] && break
                sleep 0.4
                i=$((i + 1))
            done
            if [ "$read_out" = "$arg" ]; then
                log "  $mode: \"$read_out\""
            else
                fail "$mode: \"$read_out\" instead of \"$arg\""
            fi ;;
        click-node|double-click-node|shift-click-node)
            if locate "$arg"; then
                if [ "$cmd" = shift-click-node ]; then
                    xdotool mousemove "$lx" "$ly"; sleep 0.4; xdotool keydown shift; sleep 0.2; xdotool click 1; sleep 0.2; xdotool keyup shift
                elif [ "$cmd" = double-click-node ]; then
                    xdotool mousemove "$lx" "$ly" click --repeat 2 --delay 120 1
                else
                    xdotool mousemove "$lx" "$ly" click 1
                fi
            else
                fail "$LOCATE_ERROR"
            fi ;;
        zoom-to)
            # Syntax: zoom-to ZOOM X Y
            set -- $arg
            zoom_to "$1" "$2" "$3" ;;
        zoom-node)
            # Syntax: zoom-node NAME | FACTOR
            name=${arg% | *}
            factor=${arg##* | }
            zoom_node "$name" "$factor" ;;
        *)
            fail "unknown command: $cmd" ;;
    esac
}

log "== step 0: initial state"
capture "initial"
while IFS= read -r line || [ -n "$line" ]; do
    line=$(printf '%s' "$line" | sed 's/^[[:space:]]*//; s/[[:space:]]*$//')
    case "$line" in
        ""|\#*|project\ *) continue ;;
    esac
    next_step
    log "== step $STEP: $line"
    play "$line"
    sleep "$PAUSE"
    capture "$line"
done < "$scenario"

log "== done: $STEP steps, $FAILURES failure(s); captures in $output"
[ "$FAILURES" -eq 0 ]

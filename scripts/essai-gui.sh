#!/bin/sh
# Banc d'essai visuel de l'éditeur de Projekt (voir docs/essai-gui.md).
#
# Usage : sh scripts/essai-gui.sh <scénario.essai> [dossier de sortie]
#
# Lance Projekt sous Xvfb (écran 1600x900x24, serveur X privé : rien ne s'affiche sur l'écran de
# l'utilisateur), sur une COPIE temporaire du projet du scénario, puis joue le scénario avec
# xdotool et enregistre une capture PNG après chaque étape. Le dossier de sortie reçoit aussi
# rapport.txt (une ligne par étape) et projekt.log.
#
# Sécurité : PROJEKT_MCP=0, et XDG_CONFIG_HOME / XDG_DATA_HOME / XDG_CACHE_HOME pointent vers un
# dossier temporaire. L'enregistrement automatique (autosave) écrit donc dans ce dossier et jamais
# dans la session réelle de l'utilisateur ; le projet d'origine n'est jamais modifié.
set -u

racine=$(cd "$(dirname "$0")/.." && pwd)

# Relancé sous un serveur X privé (xvfb-run) : sans lui, la fenêtre irait sur l'écran courant.
if [ -z "${PROJEKT_ESSAI_XVFB:-}" ]; then
    for outil in xvfb-run xdotool import python3; do
        if ! command -v "$outil" >/dev/null 2>&1; then
            echo "essai-gui : outil absent : $outil" >&2
            exit 2
        fi
    done
    exec env PROJEKT_ESSAI_XVFB=1 xvfb-run -a -s "-screen 0 1600x900x24" sh "$racine/scripts/essai-gui.sh" "$@"
fi

if [ $# -lt 1 ] || [ ! -f "$1" ]; then
    echo "usage : sh scripts/essai-gui.sh <scénario.essai> [dossier de sortie]" >&2
    exit 2
fi
scenario=$1
nom_scenario=$(basename "$scenario" .essai)
sortie=${2:-"$racine/target/essai-gui/$nom_scenario"}

projet_rel=$(sed -n 's/^projet //p' "$scenario" | head -n 1)
if [ -z "$projet_rel" ] || [ ! -f "$racine/$projet_rel" ]; then
    echo "essai-gui : le scénario doit commencer par « projet <chemin relatif à la racine> » ($projet_rel)" >&2
    exit 2
fi
bin=${PROJEKT_BIN:-${CARGO_TARGET_DIR:-$racine/target}/release/projekt}
if [ ! -x "$bin" ]; then
    echo "essai-gui : binaire absent : $bin (cargo build --release -p projekt-app)" >&2
    exit 2
fi

PAUSE=${PROJEKT_ESSAI_PAUSE:-0.6}
DELAI=${PROJEKT_ESSAI_DELAI:-20}
ECHECS=0
ETAPE=0

tmp=$(mktemp -d "${TMPDIR:-/tmp}/essai-gui.XXXXXX")
app_pid=""
nettoyer() {
    if [ -n "$app_pid" ]; then
        kill "$app_pid" 2>/dev/null
        wait "$app_pid" 2>/dev/null
    fi
    rm -rf "$tmp"
}
trap nettoyer EXIT INT TERM

mkdir -p "$sortie" "$tmp/config" "$tmp/data" "$tmp/cache" || exit 2
cp -R "$(dirname "$racine/$projet_rel")" "$tmp/projet" || exit 2
projet="$tmp/projet/$(basename "$projet_rel")"
positions="$tmp/positions.json"
rapport="$sortie/rapport.txt"
: > "$rapport"

journal() {
    echo "$*" | tee -a "$rapport"
}

# Réglages de l'application : pas de MCP, aides d'essai, et tout dans le dossier temporaire.
# Wayland est écarté pour que la fenêtre parle X11, seul serveur ici.
env -u WAYLAND_DISPLAY WINIT_UNIX_BACKEND=x11 \
    PROJEKT_MCP=0 PROJEKT_ESSAI=1 PROJEKT_ESSAI_POSITIONS="$positions" \
    PROJEKT_MCP_PORT=47921 PROJEKT_LINK_PORT=47920 \
    XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data" XDG_CACHE_HOME="$tmp/cache" \
    "$bin" --sans-mcp "$projet" > "$sortie/projekt.log" 2>&1 &
app_pid=$!

win=""
i=0
while [ -z "$win" ]; do
    win=$(xdotool search --onlyvisible --name '^Projekt$' 2>/dev/null | head -n 1)
    if [ -n "$win" ]; then
        break
    fi
    if ! kill -0 "$app_pid" 2>/dev/null; then
        echo "essai-gui : Projekt s'est arrêté avant d'ouvrir sa fenêtre (voir $sortie/projekt.log)" >&2
        exit 1
    fi
    i=$((i + 1))
    if [ "$i" -gt $((DELAI * 2)) ]; then
        echo "essai-gui : fenêtre de Projekt introuvable" >&2
        exit 1
    fi
    sleep 0.5
done
xdotool windowmove "$win" 0 0 2>/dev/null
# Sans gestionnaire de fenêtres, le focus clavier ne suit pas la souris : Ctrl+molette et les
# touches seraient alors envoyés ailleurs. On donne donc le focus à la fenêtre d'essai.
xdotool windowfocus --sync "$win" 2>/dev/null
eval "$(xdotool getwindowgeometry --shell "$win")"
OX=${X:-0}
OY=${Y:-0}
journal "fenêtre $win à ($OX,$OY) ; scénario $scenario ; projet $projet_rel (copie)"

# Attend que l'éditeur ait écrit ses positions (première image de l'onglet Éditeur).
i=0
while [ ! -s "$positions" ]; do
    i=$((i + 1))
    if [ "$i" -gt $((DELAI * 2)) ]; then
        echo "essai-gui : aucune position relevée par l'éditeur (voir $sortie/projekt.log)" >&2
        exit 1
    fi
    sleep 0.5
done

# Position d'un nœud : sortie « X Y LARGEUR » (pixels écran), ou code 3/4 si absent/hors zone.
localiser() {
    lu=$(python3 -I "$racine/scripts/essai-gui/noeud.py" "$positions" "$1" 2>"$tmp/erreur")
    rc=$?
    if [ "$rc" -eq 0 ]; then
        set -- $lu
        lx=$(($1 + OX))
        ly=$(($2 + OY))
        lw=$3
    else
        LOCALISER_ERREUR=$(cat "$tmp/erreur")
    fi
    return "$rc"
}

# Un cran de molette avec Ctrl : sans Ctrl, la molette fait défiler l'éditeur au lieu de zoomer.
# Bouton 4 : zoom avant ; bouton 5 : zoom arrière.
cran() {
    xdotool keydown ctrl click --repeat "$2" "$1"
    xdotool keyup ctrl
}

capturer() {
    slug=$(printf '%s' "$1" | tr -cs 'A-Za-z0-9' '-' | cut -c1-40)
    png=$(printf '%s/%02d-%s.png' "$sortie" "$ETAPE" "$slug")
    import -window root "$png" 2>/dev/null || journal "capture impossible : $png"
}

echo_etape() {
    ETAPE=$((ETAPE + 1))
}

echec() {
    ECHECS=$((ECHECS + 1))
    journal "  ECHEC : $*"
}

# Zoom de la vue (champ « zoom » du fichier de positions), vide si absent.
zoom_courant() {
    python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1])).get("zoom", ""))' "$positions" 2>/dev/null
}

# Zoom molette à (x, y) jusqu'à ce que le zoom de la vue atteigne la valeur donnée (à 25 % près : un cran de molette change le zoom d'un facteur d'environ 1,5).
zoom_vers() {
    cible=$1
    mx=$2
    my=$3
    xdotool mousemove "$((mx + OX))" "$((my + OY))"
    n=0
    while [ "$n" -lt 60 ]; do
        sleep 0.35
        z=$(zoom_courant)
        [ -n "$z" ] || { echec "zoom-vers : zoom inconnu (PROJEKT_ESSAI_POSITIONS absent ?)"; return; }
        ok=$(awk -v z="$z" -v c="$cible" 'BEGIN { d = z / c - 1; print (d < 0.25 && d > -0.25) ? 1 : 0 }')
        if [ "$ok" -eq 1 ]; then
            journal "  zoom de la vue : $z (cible $cible, $n crans)"
            return
        fi
        if awk -v z="$z" -v c="$cible" 'BEGIN { exit !(z < c) }'; then cran 4 1; else cran 5 1; fi
        n=$((n + 1))
    done
    echec "zoom-vers : cible $cible non atteinte (zoom $z)"
}

# Zoom molette sur un nœud jusqu'au facteur donné (relatif à sa largeur au début de l'étape).
# Facteur > 1 : zoom avant (molette vers le haut) ; facteur < 1 : zoom arrière.
zoomer_noeud() {
    nom=$1
    facteur=$2
    localiser "$nom" || { echec "zoom : $LOCALISER_ERREUR"; return; }
    largeur0=$lw
    n=0
    while [ "$n" -lt 40 ]; do
        ratio=$(awk -v a="$lw" -v b="$largeur0" 'BEGIN { printf "%.3f", a / b }')
        atteint=$(awk -v r="$ratio" -v f="$facteur" 'BEGIN { if (f > 1) print (r >= f) ? 1 : 0; else print (r <= f) ? 1 : 0 }')
        if [ "$atteint" -eq 1 ]; then
            journal "  zoom « $nom » : largeur x$ratio (cible x$facteur après $n crans)"
            return
        fi
        bouton=4
        if awk -v f="$facteur" 'BEGIN { exit !(f < 1) }'; then
            bouton=5
        fi
        xdotool mousemove "$lx" "$ly"
        cran "$bouton" 1
        sleep 0.25
        n=$((n + 1))
        if ! localiser "$nom"; then
            echec "zoom : $LOCALISER_ERREUR"
            return
        fi
    done
    echec "zoom « $nom » : cible x$facteur non atteinte (largeur x$ratio après 40 crans, limite de zoom de l'éditeur ?)"
}

jouer() {
    ligne=$1
    cmd=${ligne%% *}
    arg=""
    case "$ligne" in
        *" "*) arg=${ligne#* } ;;
    esac
    case "$cmd" in
        attendre)
            sleep "$arg" ;;
        deplacer)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" ;;
        clic)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1 ;;
        clic-droit)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 3 ;;
        glisser-maj)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))"; sleep 0.3
            xdotool keydown shift; sleep 0.2
            xdotool mousedown 1; sleep 0.2
            xdotool mousemove "$(($3 + OX))" "$(($4 + OY))"; sleep 0.3
            xdotool mouseup 1; sleep 0.2
            xdotool keyup shift ;;
        glisser)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))"; sleep 0.3
            xdotool mousedown 1; sleep 0.3
            xdotool mousemove "$(( ($1 + $3) / 2 + OX))" "$(( ($2 + $4) / 2 + OY))"; sleep 0.3
            xdotool mousemove "$(($3 + OX))" "$(($4 + OY))"; sleep 0.4
            xdotool mouseup 1 ;;
        deposer)
            # Dépôt de fichiers (chemins relatifs à la racine du dépôt, séparés par des espaces) au
            # point où se trouve la souris : voir `Positions::depot_demande` dans essai.rs.
            : > "$positions.depot.tmp"
            for f in $arg; do
                case "$f" in /*) echo "$f" ;; *) echo "$racine/$f" ;; esac >> "$positions.depot.tmp"
            done
            mv "$positions.depot.tmp" "$positions.depot" ;;
        double-clic)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click --repeat 2 --delay 120 1 ;;
        molette)
            set -- $arg
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))"
            if [ "$3" -ge 0 ]; then
                cran 4 "$3"
            else
                cran 5 "$((-$3))"
            fi ;;
        touche)
            xdotool key -- "$arg" ;;
        verifier-noeud)
            if localiser "$arg"; then
                journal "  nœud « $arg » visible à ($lx,$ly), largeur ${lw}px"
            else
                echec "$LOCALISER_ERREUR"
                python3 -I "$racine/scripts/essai-gui/noeud.py" "$positions" 2>/dev/null | sed 's/^/    nœud relevé : /' >> "$rapport"
            fi ;;
        attendre-noeud)
            i=0
            while ! localiser "$arg"; do
                i=$((i + 1))
                if [ "$i" -gt $((DELAI * 2)) ]; then
                    echec "attente : $LOCALISER_ERREUR"
                    return 0
                fi
                sleep 0.5
            done
            journal "  nœud « $arg » présent" ;;
        clic-corps|clic-arbre)
            # Clic dans le corps (aperçu) d'un nœud de l'éditeur, ou sur sa ligne de l'arborescence.
            mode=corps
            [ "$cmd" = clic-arbre ] && mode=arbre
            if lu=$(python3 -I "$racine/scripts/essai-gui/noeud.py" "$positions" "$arg" "$mode" 2>"$tmp/erreur"); then
                set -- $lu
                xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1
            else
                echec "$(cat "$tmp/erreur")"
            fi ;;
        clic-source-audio)
            # Ouvre la liste « Son à analyser » du panneau : attend qu'elle soit relevée (le panneau
            # se met à jour à l'image suivante), puis clique sur son centre.
            i=0
            while ! lu=$(python3 -I "$racine/scripts/essai-gui/noeud.py" "$positions" - source-audio 2>"$tmp/erreur"); do
                i=$((i + 1))
                if [ "$i" -gt $((DELAI * 2)) ]; then
                    echec "$(cat "$tmp/erreur")"
                    return 0
                fi
                sleep 0.5
            done
            set -- $lu
            xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1 ;;
        clic-remonter)
            if lu=$(python3 -I "$racine/scripts/essai-gui/noeud.py" "$positions" - remonter 2>"$tmp/erreur"); then
                set -- $lu
                xdotool mousemove "$(($1 + OX))" "$(($2 + OY))" click 1
            else
                echec "$(cat "$tmp/erreur")"
            fi ;;
        verifier-panneau|verifier-niveau)
            # Le panneau de paramètres montre le nœud donné / l'éditeur affiche le composant donné
            # (« Projet » pour la racine). Relevé plusieurs fois : l'interface se met à jour à l'image suivante.
            mode=panneau
            [ "$cmd" = verifier-niveau ] && mode=niveau
            i=0
            lu=""
            while [ "$i" -lt 12 ]; do
                lu=$(python3 -I "$racine/scripts/essai-gui/noeud.py" "$positions" - "$mode" 2>/dev/null)
                [ "$lu" = "$arg" ] && break
                sleep 0.4
                i=$((i + 1))
            done
            if [ "$lu" = "$arg" ]; then
                journal "  $mode : « $lu »"
            else
                echec "$mode : « $lu » au lieu de « $arg »"
            fi ;;
        clic-noeud|double-clic-noeud|clic-maj-noeud)
            if localiser "$arg"; then
                if [ "$cmd" = clic-maj-noeud ]; then
                    xdotool mousemove "$lx" "$ly"; sleep 0.4; xdotool keydown shift; sleep 0.2; xdotool click 1; sleep 0.2; xdotool keyup shift
                elif [ "$cmd" = double-clic-noeud ]; then
                    xdotool mousemove "$lx" "$ly" click --repeat 2 --delay 120 1
                else
                    xdotool mousemove "$lx" "$ly" click 1
                fi
            else
                echec "$LOCALISER_ERREUR"
            fi ;;
        zoom-vers)
            # Syntaxe : zoom-vers ZOOM X Y
            set -- $arg
            zoom_vers "$1" "$2" "$3" ;;
        zoomer-noeud)
            # Syntaxe : zoomer-noeud NOM | FACTEUR
            nom=${arg% | *}
            facteur=${arg##* | }
            zoomer_noeud "$nom" "$facteur" ;;
        *)
            echec "commande inconnue : $cmd" ;;
    esac
}

journal "== étape 0 : état initial"
capturer "initial"
while IFS= read -r ligne || [ -n "$ligne" ]; do
    ligne=$(printf '%s' "$ligne" | sed 's/^[[:space:]]*//; s/[[:space:]]*$//')
    case "$ligne" in
        ""|\#*|projet\ *) continue ;;
    esac
    echo_etape
    journal "== étape $ETAPE : $ligne"
    jouer "$ligne"
    sleep "$PAUSE"
    capturer "$ligne"
done < "$scenario"

journal "== terminé : $ETAPE étapes, $ECHECS échec(s) ; captures dans $sortie"
[ "$ECHECS" -eq 0 ]

#!/bin/sh
# Heuristic check that the code is written in English.
#
# Usage: sh scripts/check-english.sh [-q] [PATH...]
#   PATH   a directory (searched for *.rs) or a Rust file, e.g. crates/projekt-graph;
#          without any, all the Rust sources of the repository (crates and plugins)
#   -q     print only the summary
#
# It lists, with file:line, what still looks French in Rust sources:
#   - file and directory names (words of the name, split on `_` and `-`)
#   - identifiers declared with fn, let, struct, enum, mod, trait, const, static, type, and
#     struct fields, enum variants and parameters written one per line
#   - comments (`//`, `///`, `//!`): accented letters or common French function words
# The identifier and comment checks ignore string literals, raw strings, attributes and `use`
# lines. String literals are checked apart, by the `french_literals` test of the `projekt-i18n`
# crate (run through cargo on the same paths): the texts the user reads are French, and they
# must live in the catalog (`crates/projekt-i18n/locales/fr/`, see docs/dev/i18n.md), not in
# the Rust code. It lists `file:line: string literal "text"` for each French literal left.
#
# Exit status: 0 when nothing is found, 1 when something is listed, 2 on a usage error.
# It is a heuristic: a few false positives and misses are expected. To add a French word that is
# missed, add it to FRENCH_WORDS below; to silence a false positive, remove it.

quiet=0
if [ "$1" = "-q" ]; then
    quiet=1
    shift
fi
if [ "$#" -eq 0 ]; then
    cd "$(dirname "$0")/.." || exit 2
    set -- crates plugins
fi

# French words (accents removed, lowercase) that are not English words. Identifiers are split on
# `_` and on lower-to-upper case changes before the lookup.
FRENCH_WORDS="
abime absente absolue accelerateur accelerateurs accepte acceptee acceptes acces accumulee
accuser actes actif activable actualiser actuel actuelle actuels adaptateur adapte
adaptees additionne additionnent adoucit adresse adressent affaiblit affiche affichee
afficher affiches agissent aide aigu aigus ailleurs aire ajout ajoute ajouter ajustee
ajustement ajustements ajuster alea aleatoire alerte alignee aller alloue allumes amont
analysee analysees analyseur ancetres ancien ancienne anciens ancre animes anneau
annulable annulation annule annulent annuler apercevoir apercoit apercu apercus appareil
appareils appariees appariement appel appele appeler applique appliquee appliquer
approximatif apres arborescence arbre arete aretes arme arret arrete arriere arrivee
atomique attaque attaques atteint attendre attendu attendue attendus attente attenue
attributs au aucun aucune automatique autorisee autorisees autorises autour autre autres
aux aval avance avancer avant avec avertissement avertissements azimut balayage balayages
banc bandeau bandes barre bas basculer basses battement battements besoins bibliotheque
bien bilineaire blanc blanche bleu bloquer boite boites bon bonne bons booleen bord bords
bornee borner bornes bouchons bouclage boucle bouton brouillard bruit brume cadence
cadrage cadrer cadres calcul calcule calculees calculer cale canal canaux candidats
capacite capte carre carte cas casse categorie celle cellule cellules celui centree cercle
chacune chaine champ champs changement changements changer chaque charge chargeable
chargee chargement chargements chargent charger chaud chauffe chemin chemins chercher
chevauche chevauchement choisi choisir choisis choisit choix chromatique cible
cibles ciel cinq clair claire clairement classer classique clavier cle cles clics
coherents colle collecter coller colonne colonnes coloree colorent commande commandes
comme commence commencee commencer commentaire commentaires commun communs comparaison
comparent complet comporte composant composantes composants composent compte compteur
connecte connu connue conserve constante constructeur construire conteneur contenu
contexte contient continu continus contrat controle controler controles controleur
convertie converties copie corps correspondance cote couche coule couleur couleurs coup
coupee courant courante courantes courbes cours court courtes cout couts couture couvert
couvre couvrent cpal crans creees creer crees creux croisements croix cuire cuit curseur
cylindre dangereux dans de deborde debordement decalage decale declenche declenchee
declencheur declin decodage decodee decodees decodeur deconnecte deconnecter decrire
decrit decroit dedans defait defaut definir degroupe degrouper dehors delai deliee delier
demande demandee demander demandes demarrage demarrer demesure demi denominateur dep
deplace deplacee deplacement deplacements deplacer deplaces deposer depuis dernier
derniere derniers des desarme descente descripteur designe designee dessin dessine
dessiner dessins dessous dessus detecte detecter deterministe deux developpement devient
devine deviner differentes differents directionnel directionnelle disparus dispersee
disponible distinctes distinguees dit doit dominante donne donnee donnees donnent dont
dossier dossiers doublon doux drapeaux droite du dupliquer dure duree durees dus ecart
ecarts echange echantillon echantillonneur echantillons echec echecs echelle eclaire
ecoule ecoute ecran ecrans ecrase ecraser ecrire ecrit ecriture ecrivent editer editeur
effacer effectives effectue effet effets elaguer elle embranchement emet emissif emissifs
empaqueter empaquetes empile emplacement emplacements emporte empreinte en encadrer
enchaine encodee encodeur encore energie enfants englobante enregistre enregistree
enregistrement enregistrer enregistres entete entier entierement entrant entrants entre
entree entrees entrer enumerer enveloppe environnement envoi envoyee envoyer epingle
epingles equivalente erreur erreurs essai essais essayer est estime estimee et etale etape
etapes etat etats etrangers evalue evaluer evalues evenement evenements exces executer
exemple exemples existant existante existe expirent exporte exposant exposee exposer
exterieurs externe extraire fabrique fabriques faible fait falsifie fantome faux fenetre
fenetres fermee fermer fichier fichiers fige figer filtre fin fini fixe fixee flashent
fleche flottant flou fois fonction fonctionnalites fonctionne fond fondu forcee forme
francais franches franchissement frappe frequence fusionner futur galerie garanti garde
gardent garder gardes gauche genere generer generes geometrie gerer germe geste gestes
glisse glisser graine grand graphe grave grille grossier groupe groupement groupes hachage
hache hasard haut haute hauteur hauteurs heritant heritee historique homonymes horloge
horodatage hors hote hotes huit ici icone identifiant identifiants identique identite
ignoree ignorer il illimitee illisible importe impose impossibles inactives inattendu
inattendues inchangee inclinaison inconnu inconnue inconnus independante indicateur indice
indisponible inexistant insere inserer installable installee installer instantane integree
integrer interdits interieur intermediaire intermediaires interrogeable intervalle
introuvable inutile invalide invalides inversement inverser iterer jamais jeton joue jour
jusqu lacet laisse lampe lance lancement lancer lanceur langage largeur le lecteur
lecture legende lente les lettres leur liaison liaisons libelle liberer libre libres lie
liee lien liens lier ligne lignes limite lineaire lire lisent lisible lisibles lissage
lissees lisser liste lister logiciel loin longtemps longueur lors lot lourd lu lumiere
lumieres lumineux luminosite lus maillage maintenant maintien mais mal manifeste
manquantes mantisse manuelle marge marque marquer marques marqueur marqueurs masque
masquer materiau materiaux materielle matrice mauvais mauvaise meilleur memoire memoriser
mesure mesuree mesures met mettre milieu miroir mis mise modifie moins moitie molette
monde moniteur moniteurs montage monte montee montre morceaux mot moteur mots mouvement
moyen moyenne muet natif ne negatif nettoyage nettoyer nettoyes neuf neutre neutres ni
niveau niveaux noeud noeuds noir noire nom nombre nombres nomme nommer nommes noms non
normale normales normaliser norme noter notifier nouveau nouveaux nouvel nouvelle
nouvelles nul nulle nuls numerateur numeriques numero objet objets obligatoire occultent
occupe occupee occupes omettent onglet ont opacite operande operateur operateurs
optionnelle optionnels orbite orbites ordonnes ordre oriente orientee origine origines
orphelines oscille oublies ours outils ouvert ouverte ouvertes ouverts ouverture ouvrir
paire panneau papiers paquet par parametre parametres parcourir partage particule
particules partie pas passe passee passent pastille peintre pendant pendule pendules
periode peripherique peripheriques permuter persistance persiste peut pilotage pilote
pilotee piste plage plancher planete plantage plateforme plein pleine plie plier pluriel
plus plusieurs poignee pointent ponctuelle pont porte pose poser poses posterisation
pour poussee pousser preambule precedente prefixe premier premiers prendre preparer
presente presse pret principale pris processus prochain proche proches producteur produire
produit produite profil profondeur profondeurs projet projette propre publie publier
publique puis puissance puissances purger pyramide quand quatre que quelle quelques qui
raccourcis racines rafale rafraichir raisonnables rang rangee rangement ranger rangs
rapide rappel rapport rapporte rapportee rayon recadrage recalcule recalculees recente
recevoir recharge rechargee rechargement recherche rechercher reconcilier reconnexions
reconnu reconstitue recouvre recouvrement recouvrent recreees recu recule recus redescend
redonne reducteur reduire reduite reduites reecrire reecrit reessayee reessayer refaire
refractaire refus refuse refusee registre reglable reglage reglages regle regler
regroupe regroupement reimporte reinit reinitialiser reinjecte rejoue relache relachement
relance relancer relatif relatifs relativiser relecture relever relie reliee reliees
relier relisent relit relu remapper remet remettre remonte remonter remplace remplacement
remplacer rempli remplir remplit rend rendre rendu renomme renommer renseignee renvoie
reparenter repart repli repond repondent repondre reponse reproductible requete requetes
requis reseau resolu resolus resoudre resout respectent ressort ressources restauration
restaure reste restent restes resultat resultats resync resynchro retabli retablit retarde
retire retirer retombe retour retourne retrait retroaction retrouve reutilisee reveil
reveils revele rien rouge routeur sa sale sans saturee sauf saut sauts sauvegarde
sauvegarder scalaire se secondaires seconde secondes selecteur selectionner selectionnes
selon separateur separe serie sert serveur servie ses seuil seul seule seulement seuls si
signale signalee signalees signaler signe signee simule soleil sommet sommets son sonde
sonder sont sort sortantes sortants sortie sorties soumis soumission sous soustraction
soustraire statut stockage structurel subdivise successifs suffixe suit suite suivant
suivante suivent suivre supporte suppression supprime supprimer supprimes sur surcharge
sures survol survole survolee survoles synchroniser systeme taille tailles tampon tampons
tangage tard taux teintes telecharger televersement televerser telle temporaire temporel
temps tenue termine terminer tete texte tient tirage tire titre titres topologique tore
touche touches tour tourne tournee tournent tourner tous tout toutes traduire traduit
traiter traits transparents travail travers traverse traversent trois tronque tronquer
trop trou trouve trouves un une uniforme uniformes uniques unitaires utilisateur utilise
utilises va valeur valeurs valide valider valides varie vaut vecteurs vectoriel velocite
verifie verifiees verifier verrou vers veut vide vider vides vient vieux vingt visent
visibles visionneuse visite visuels vitesse vont voulu voulue voulus vu vue vues vumetre
vus zone zoomer
"

# Function words that mark a comment as French (the accents are tested apart).
FRENCH_STOPWORDS="le la les des du une est et pour avec dans sur qui que sans sont ses aux cette ces mais ont pas ne peut sous elle entre chaque lors quand"

tmp=$(mktemp) || exit 2
trap 'rm -f "$tmp"' EXIT HUP INT TERM

for p in "$@"; do
    if [ ! -e "$p" ]; then
        echo "check-english: $p: no such file or directory" >&2
        exit 2
    fi
done

for p in "$@"; do
    find "$p" \( -name target -o -name .git -o -name graphify-out -o -name node_modules \) -prune -o -type f -name '*.rs' -print
done | sort -u > "$tmp.files"

# ---- names of files and directories -------------------------------------------------------
for p in "$@"; do
    find "$p" \( -name target -o -name .git -o -name graphify-out -o -name node_modules \) -prune -o \( -type d -o -name '*.rs' \) -print
done | sort -u | awk -v words="$FRENCH_WORDS" '
BEGIN { n = split(words, w, /[ \n]+/); for (i = 1; i <= n; i++) if (w[i] != "") fr[w[i]] = 1 }
{
    path = $0
    base = path; sub(/.*\//, "", base); sub(/\.rs$/, "", base)
    m = split(tolower(base), t, /[_-]/)
    found = ""
    for (i = 1; i <= m; i++) {
        tok = t[i]; gsub(/[0-9]+$/, "", tok)
        if (tok == "en" && i == m) continue  # language suffix
        if (tok in fr) found = found (found == "" ? "" : ", ") tok
    }
    if (found != "") print path ": file name (" found ")"
}' >> "$tmp"

# ---- identifiers and comments -------------------------------------------------------------
while IFS= read -r file; do
    awk -v file="$file" -v words="$FRENCH_WORDS" -v stops="$FRENCH_STOPWORDS" '
    BEGIN {
        n = split(words, w, /[ \n]+/); for (i = 1; i <= n; i++) if (w[i] != "") fr[w[i]] = 1
        n = split(stops, s, / +/); for (i = 1; i <= n; i++) stop[s[i]] = 1
        raw = 0
    }
    function frwords(id,    t, m, i, tok, found) {
        # split CamelCase: put `_` before each capital that follows a lower case letter or digit
        while (match(id, /[a-z0-9][A-Z]/)) id = substr(id, 1, RSTART) "_" substr(id, RSTART + 1)
        m = split(tolower(id), t, "_")
        found = ""
        for (i = 1; i <= m; i++) {
            tok = t[i]; gsub(/[0-9]+$/, "", tok)
            if (tok == "en" && i == m) continue  # language suffix
            if (tok in fr) found = found (found == "" ? "" : ", ") tok
        }
        return found
    }
    function report(kind, text) { printf "%s:%d: %s\n", file, NR, kind " " text }
    function check_ident(kind, id,    f) {
        if (id ~ /[^A-Za-z0-9_]/) return
        f = frwords(id)
        if (f != "") report(kind, "`" id "` (" f ")")
    }
    {
        line = $0
        # raw strings r#"..."# may span lines: skip their content
        if (raw) {
            if (index(line, "\"#") > 0) { raw = 0; sub(/^.*"#/, "", line) } else next
        }
        while ((p = index(line, "r#\"")) > 0) {
            rest = substr(line, p + 3)
            q = index(rest, "\"#")
            if (q > 0) line = substr(line, 1, p - 1) "\"\"" substr(rest, q + 2)
            else { line = substr(line, 1, p - 1) "\"\""; raw = 1; break }
        }
        gsub(/\047"\047/, "\047\047", line)
        gsub(/\047\\"\047/, "\047\047", line)
        gsub(/"([^"\\]|\\.)*"/, "\"\"", line)
        comment = ""
        c = index(line, "//")
        if (c > 0) { comment = substr(line, c); line = substr(line, 1, c - 1) }
        if (line ~ /^[ \t]*#\[/ || line ~ /^[ \t]*(pub(\([a-z]+\))? +)?use /) line = ""

        rest = line
        while (match(rest, /(^|[^A-Za-z0-9_])(fn|let mut|let|struct|enum|mod|trait|const|static|type)[ \t]+[A-Za-z_][A-Za-z0-9_]*/)) {
            piece = substr(rest, RSTART, RLENGTH)
            rest = substr(rest, RSTART + RLENGTH)
            sub(/^[^A-Za-z]*/, "", piece)
            kw = piece; sub(/[ \t].*/, "", kw)
            id = piece; sub(/^.*[ \t]/, "", id)
            if (kw == "let" && id == "mut") continue
            check_ident(kw, id)
        }
        # struct fields, parameters and enum variants, one per line
        if (match(line, /^[ \t]*(pub(\([a-z]+\))?[ \t]+)?[a-z_][A-Za-z0-9_]*[ \t]*:[^:]/)) {
            id = substr(line, RSTART, RLENGTH); sub(/^[ \t]*(pub(\([a-z]+\))?[ \t]+)?/, "", id); sub(/[ \t]*:.*/, "", id)
            if (id !~ /^(pub|let|fn|mut|if|for|match|else|where|impl|return|use|mod|type|const|static)$/) check_ident("field", id)
        } else if (match(line, /^[ \t]*[A-Z][A-Za-z0-9]*[ \t]*([,{(=]|$)/)) {
            id = substr(line, RSTART, RLENGTH); sub(/^[ \t]*/, "", id); sub(/[ \t]*([,{(=]|$).*/, "", id)
            check_ident("variant", id)
        }

        if (comment != "") {
            text = comment; sub(/^\/\/[\/!]?[ \t]*/, "", text)
            french = 0
            if (text ~ /[éèêëàâùûôîïçœÉÈÀÇ]/) french = 1
            else {
                m = split(tolower(text), t, /[^a-z]+/)
                for (i = 1; i <= m; i++) if (t[i] in stop) { french = 1; break }
            }
            if (french) { if (length(text) > 90) text = substr(text, 1, 87) "..."; report("comment:", text) }
        }
    }' "$file"
done < "$tmp.files" >> "$tmp"
rm -f "$tmp.files"

# Cargo names the artifacts of workspace crates by a hash that ignores the checkout path: when
# several worktrees share one CARGO_TARGET_DIR they overwrite each other's artifacts, and Cargo's
# mtime-based freshness check can then reuse another worktree's build (old catalog, foreign nodes,
# baked paths of a deleted worktree). Same isolation as
# scripts/check-rust.sh: give each checkout its own subdirectory of the shared one.
if [ -n "$CARGO_TARGET_DIR" ]; then
  case "$CARGO_TARGET_DIR" in
    */by-checkout/*) ;;
    *) CARGO_TARGET_DIR="$CARGO_TARGET_DIR/by-checkout/$(basename "$(pwd -P)")"; export CARGO_TARGET_DIR ;;
  esac
fi

# ---- French string literals (the test of the translation crate) ---------------------------
if [ -f crates/projekt-i18n/Cargo.toml ] && command -v cargo >/dev/null 2>&1; then
    scan_paths=""
    for p in "$@"; do
        scan_paths="$scan_paths $(cd "$(dirname "$p")" && pwd)/$(basename "$p")"
    done
    if literal_out=$(PROJEKT_I18N_PATHS="$scan_paths" cargo test --quiet -p projekt-i18n --test french_literals no_french_literal_outside_the_catalog 2>&1); then
        :
    else
        printf '%s\n' "$literal_out" | grep -E '^[^ ]+:[0-9]+: "' | sort -u | sed -E 's/^([^ ]+:[0-9]+): /\1: string literal /' >> "$tmp"
        if ! grep -q 'string literal' "$tmp"; then
            echo "check-english: the french_literals test failed to run:" >&2
            printf '%s\n' "$literal_out" | tail -20 >&2
            exit 2
        fi
    fi
fi

sort -t: -k1,1 -k2,2n -s "$tmp" > "$tmp.sorted"
if [ "$quiet" -eq 0 ]; then
    cat "$tmp.sorted"
fi
total=$(wc -l < "$tmp.sorted" | tr -d ' ')
awk '
{
    if ($0 ~ /: file name \(/) k = "file names"
    else if ($0 ~ /: comment: /) k = "comments"
    else if ($0 ~ /: string literal /) k = "string literals"
    else k = "identifiers"
    c[k]++
}
END { printf "check-english: %d file name(s), %d identifier(s), %d comment(s), %d string literal(s) still look French\n", c["file names"], c["identifiers"], c["comments"], c["string literals"] }' "$tmp.sorted" >&2
rm -f "$tmp.sorted"
[ "$total" -eq 0 ]

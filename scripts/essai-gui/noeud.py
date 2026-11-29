"""Position à l'écran de l'en-tête d'un nœud, relevée par l'aide d'essai de Projekt.

Usage :
  python3 -I noeud.py POSITIONS NOM     affiche « X Y LARGEUR » en pixels, relatifs à la fenêtre :
                                        centre de l'en-tête et sa largeur
  python3 -I noeud.py POSITIONS         liste les noms des nœuds relevés
  python3 -I noeud.py POSITIONS NOM corps    point dans le corps du nœud (cadre entier, bas : l'aperçu)
  python3 -I noeud.py POSITIONS NOM arbre    centre de la ligne du nœud dans l'arborescence
  python3 -I noeud.py POSITIONS - panneau    nom du nœud affiché dans le panneau de paramètres
  python3 -I noeud.py POSITIONS - niveau     nom du composant ouvert (« Projet » à la racine)
  python3 -I noeud.py POSITIONS - remonter   centre du bouton flottant « Remonter »
  python3 -I noeud.py POSITIONS - source-audio  centre de la liste « Son à analyser » du panneau

Codes de sortie : 0 trouvé et visible dans la zone de l'éditeur, 2 usage,
3 absent (ou fichier illisible), 4 présent mais hors de la zone visible.
"""

import json
import sys

USAGE, ABSENT, HORS_ZONE = 2, 3, 4


def charger(chemin):
    with open(chemin, encoding="utf-8") as f:
        return json.load(f)


def main(argv):
    if len(argv) not in (2, 3, 4):
        print(__doc__, file=sys.stderr)
        return USAGE
    try:
        etat = charger(argv[1])
    except (OSError, ValueError) as erreur:
        print(f"positions illisibles : {erreur}", file=sys.stderr)
        return ABSENT
    if len(argv) == 2:
        for n in etat.get("noeuds", []):
            print(n["nom"])
        return 0
    nom = argv[2]
    echelle = float(etat.get("echelle", 1.0))
    mode = argv[3] if len(argv) == 4 else "entete"
    if mode == "panneau":
        print(etat.get("panneau") or "")
        return 0 if etat.get("panneau") else ABSENT
    if mode == "niveau":
        print(etat.get("niveau") or "")
        return 0
    if mode == "source-audio":
        b = etat.get("source_audio")
        if not b:
            print("liste « Son à analyser » absente du panneau", file=sys.stderr)
            return ABSENT
        print(f"{(b['x'] + b['largeur'] / 2) * echelle:.0f} {(b['y'] + b['hauteur'] / 2) * echelle:.0f} {b['largeur'] * echelle:.0f}")
        return 0
    if mode == "remonter":
        b = etat.get("bouton_remonter")
        if not b:
            print("bouton Remonter absent", file=sys.stderr)
            return ABSENT
        print(f"{(b['x'] + b['largeur'] / 2) * echelle:.0f} {(b['y'] + b['hauteur'] / 2) * echelle:.0f} {b['largeur'] * echelle:.0f}")
        return 0
    cle = {"entete": "noeuds", "corps": "cadres", "arbre": "arbre"}.get(mode)
    if cle is None:
        print(f"mode inconnu : {mode}", file=sys.stderr)
        return USAGE
    trouves = [n for n in etat.get(cle, []) if n.get("nom") == nom]
    if not trouves:
        print(f"nœud « {nom} » absent de l'éditeur", file=sys.stderr)
        return ABSENT
    r = trouves[0]["rect"]
    zone = etat["zone"]
    # Les rectangles sont en points egui ; la souris et les captures travaillent en pixels.
    centre_x = r["x"] + r["largeur"] / 2
    centre_y = r["y"] + r["hauteur"] / 2
    if mode == "corps":
        # Bas du cadre : l'aperçu (ou le corps), loin de l'en-tête.
        centre_y = r["y"] + r["hauteur"] * 0.72
    dans_zone = mode == "arbre" or (
        zone["x"] <= centre_x <= zone["x"] + zone["largeur"]
        and zone["y"] <= centre_y <= zone["y"] + zone["hauteur"]
    )
    if not dans_zone:
        print(
            f"nœud « {nom} » hors de la zone visible de l'éditeur "
            f"(centre {centre_x:.0f},{centre_y:.0f} ; zone {zone['x']:.0f},{zone['y']:.0f} "
            f"{zone['largeur']:.0f}x{zone['hauteur']:.0f})",
            file=sys.stderr,
        )
        return HORS_ZONE
    print(f"{centre_x * echelle:.0f} {centre_y * echelle:.0f} {r['largeur'] * echelle:.0f}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

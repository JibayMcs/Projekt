# Graph Report - noeuds-canaux-ableton-dans-le-moteur  (2026-11-27)

## Corpus Check
- 140 files · ~97,210 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 10 file(s) not represented in the graph (top: (none) 4, .projekt 3, .toml 2)

## Summary
- 1899 nodes · 4434 edges · 122 communities (84 shown, 38 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 274 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `0124beea`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- moteur
- Vue
- app.rs
- master.rs
- NodeKindDef
- Contexte
- Operateur
- osc.rs
- cli.rs
- projet.rs
- projekt-graph/src/tests.rs
- Phase
- emitter.rs
- plein_ecran.rs
- Projekt Link (plugin VST3)
- Engine
- Graph
- graph.rs
- operateurs/texture_video.rs
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- VideoDecoder
- ParamValue
- queue.rs
- operateurs/texture_glsl.rs
- History
- HwBackend
- ProjektLinkMaster
- Command
- TextureNoeud
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkNotes
- ProjektLinkFx
- TamponCode
- operateur.rs
- state.rs
- projekt-video-probe.rs
- decoder.rs
- 2. L'opérateur (projekt-engine)
- Control
- Act
- operateurs/texture_shader.rs
- master_ui.rs
- super
- AudioIOLayout
- EngineError
- NodeId
- Registry
- App
- Projekt v3 sous Windows
- Graph
- Incoming
- Params
- src/composant.rs
- PortType
- Projekt v3
- presse_papiers.rs
- ModeResolution
- sync.rs
- projekt-link/build-windows.sh
- scripts/build-windows.sh
- projekt-engine
- ffmpeg-dev.sh
- video-probe.sh
- noeuds/canaux_horloge.rs
- noeuds/sortie_ecran.rs
- noeuds/texture_degrade.rs
- noeuds/texture_recadrage.rs
- projekt-link-core
- check-rust.sh
- test-plugin.sh
- lecteur.rs
- Ring<T>
- StatusShared
- crate
- ecrans.rs
- courbes.rs
- recherche.rs
- ajout
- launch.rs
- Params<'a>
- time
- Lecteur
- operateurs/texture_image.rs
- registry.rs
- .remplacer
- appliquer
- projekt-engine/src/lib.rs
- operateurs/canaux_maths.rs
- operateurs/texture_flou.rs
- Image
- operateurs/canaux_declencheur.rs
- operateurs/canaux_lissage.rs
- Bruit
- operateurs/canaux_horloge.rs
- FrameFormat
- noeuds/ableton_notes.rs
- noeuds/ableton_presence.rs
- noeuds/ableton_transport.rs
- noeuds/canaux_bruit.rs
- noeuds/canaux_constante.rs
- noeuds/canaux_declencheur.rs
- noeuds/canaux_lissage.rs
- noeuds/canaux_maths.rs
- noeuds/composant.rs
- composant_entree.rs
- composant_sortie.rs
- noeuds/texture_bruit.rs
- noeuds/texture_composite.rs
- noeuds/texture_couleur.rs
- noeuds/texture_glsl.rs
- noeuds/texture_mix.rs
- noeuds/texture_niveaux.rs
- noeuds/texture_retroaction.rs
- noeuds/texture_shader.rs
- noeuds/texture_transformation.rs
- noeuds/valeur_lfo.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 203 edges
2. `GraphError` - 72 edges
3. `moteur()` - 70 edges
4. `App` - 65 edges
5. `Command` - 64 edges
6. `ajouter()` - 63 edges
7. `param()` - 63 edges
8. `Engine` - 60 edges
9. `NodeKindDef` - 56 edges
10. `History` - 50 edges

## Surprising Connections (you probably didn't know these)
- `main()` --calls--> `port_from_env()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/lib.rs
- `msg_macro()` --references--> `Incoming`  [EXTRACTED]
  crates/projekt-engine/src/tests.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `status_bytes()` --calls--> `encode_status()`  [INFERRED]
  crates/projekt-link/src/server.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`

## Communities (122 total, 38 thin omitted)

### Community 0 - "moteur"
Cohesion: 0.15
Nodes (39): sans_etat_ableton_absent(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), l_opacite_melange_le_dessus(), degrade_lineaire_de_rouge_a_bleu(), glsl_invalide_garde_la_derniere_image_valide(), glsl_valide_rend_une_image(), mix_a_un_demi() (+31 more)

### Community 1 - "Vue"
Cohesion: 0.09
Nodes (6): Apercus, couleur_port(), menu_ajout(), MINIATURE, Recherche, Vue

### Community 2 - "app.rs"
Cohesion: 0.13
Nodes (14): AUTOSAVE, choix_ecran(), DialogueComposant, FenetreSortie, g_ajout(), lancer(), menu_recherche(), Onglet (+6 more)

### Community 3 - "master.rs"
Cohesion: 0.18
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 4 - "NodeKindDef"
Cohesion: 0.13
Nodes (7): definition(), definition(), definition(), definition(), definition(), definition(), NodeKindDef

### Community 5 - "Contexte"
Cohesion: 0.06
Nodes (22): Contexte, Composite, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT, Mix, .ENTREES (+14 more)

### Community 6 - "Operateur"
Cohesion: 0.06
Nodes (19): Operateur, Resultat, Canaux, Image, Inchange, Relais, Valeur, Transport (+11 more)

### Community 7 - "osc.rs"
Cohesion: 0.05
Nodes (51): BPM, main(), NOTES, handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master() (+43 more)

### Community 8 - "cli.rs"
Cohesion: 0.11
Nodes (20): AIDE, analyser(), Commande, Aide, Info, Interface, Snapshot, Version (+12 more)

### Community 9 - "projet.rs"
Cohesion: 0.15
Nodes (12): annuler_jusqu_a_l_etat_enregistre_rend_non_modifie(), Configuration, DEMO, dossier_temp(), ecrire(), enregistrer_puis_ouvrir_redonne_le_meme_graphe(), la_demo_est_valide_et_complete(), la_resolution_du_projet_compte_comme_une_modification() (+4 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.06
Nodes (48): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+40 more)

### Community 11 - "Phase"
Cohesion: 0.22
Nodes (9): avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien, Relache (+1 more)

### Community 12 - "emitter.rs"
Cohesion: 0.11
Nodes (27): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, controls(), drain(), Emitter (+19 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.12
Nodes (8): plein_ecran!, nettoyer_erreur(), OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link (plugin VST3)"
Cohesion: 0.08
Nodes (23): Capture, Côté Projekt, Deux plugins dans le même binaire, Export hors ligne, Identification, Messages, Messages plugin vers Projekt, Messages Projekt vers plugin (+15 more)

### Community 15 - "Engine"
Cohesion: 0.10
Nodes (3): Engine, canal(), rouge()

### Community 16 - "Graph"
Cohesion: 0.17
Nodes (3): Graph, Liaison, resolution_valide()

### Community 17 - "graph.rs"
Cohesion: 0.11
Nodes (13): check_pos(), Link, PortRef, pref(), MODEL_VERSION, COTE_MAX, PARAM_FORMAT, PARAM_HAUTEUR (+5 more)

### Community 18 - "operateurs/texture_video.rs"
Cohesion: 0.06
Nodes (28): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), Ajustement (+20 more)

### Community 19 - "sender.rs"
Cohesion: 0.12
Nodes (12): AudioBlock, bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts (+4 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.19
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "Contexte<'a>"
Cohesion: 0.16
Nodes (3): Contexte<'a>, format_wgpu(), Ressources

### Community 23 - "VideoDecoder"
Cohesion: 0.16
Nodes (8): compacter(), err(), VideoDecoder, VideoError, AcceleraterInconnu, AccelerateurIndisponible, AucunFluxVideo, Ffmpeg

### Community 24 - "ParamValue"
Cohesion: 0.07
Nodes (24): est_liable(), ligne(), resume(), sources(), texte_valeur(), parametre_type(), parametres_communs(), ParamDef (+16 more)

### Community 25 - "queue.rs"
Cohesion: 0.24
Nodes (7): channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T>, Ring

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.13
Nodes (11): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+3 more)

### Community 27 - "History"
Cohesion: 0.18
Nodes (9): Applied, auto_key(), Entry, GestureKey, Custom, Liaison, Move, Param (+1 more)

### Community 28 - "HwBackend"
Cohesion: 0.14
Nodes (7): nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "Command"
Cohesion: 0.08
Nodes (24): commande_supprimer(), Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+16 more)

### Community 31 - "TextureNoeud"
Cohesion: 0.36
Nodes (5): creer_texture(), TextureNoeud, FormatTexture, Rgba16Float, Rgba8

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.13
Nodes (14): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Intégration dans Projekt (nœud `texture.video`), Linux natif (+6 more)

### Community 33 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .VST3_SUBCATEGORIES, .VST3_SUBCATEGORIES, ProjektLinkNotes, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR (+3 more)

### Community 34 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+3 more)

### Community 36 - "operateur.rs"
Cohesion: 0.18
Nodes (6): creer_par_defaut(), Entree, fabrique(), FabriqueOperateur, fabriques(), operateur!

### Community 37 - "state.rs"
Cohesion: 0.08
Nodes (22): Attack, beat_bar_pulse(), decay(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), frac(), HeldNote (+14 more)

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "decoder.rs"
Cohesion: 0.13
Nodes (7): choisir_format(), codec_supporte(), creer_peripherique(), DecoderOptions, hw_params(), init_ffmpeg(), ordre_auto()

### Community 40 - "2. L'opérateur (projekt-engine)"
Cohesion: 0.15
Nodes (12): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Conventions, Lire l'état Ableton (nœuds `ableton.*`) (+4 more)

### Community 41 - "Control"
Cohesion: 0.15
Nodes (13): Control, Black, Capture, Export, ExportCancel, Fullscreen, Scene, Event (+5 more)

### Community 43 - "Act"
Cohesion: 0.07
Nodes (31): Act, Aide, AjouterCommentaire, Annuler, BasculerSortie, Cadrer, ChoisirEcran, Coller (+23 more)

### Community 44 - "operateurs/texture_shader.rs"
Cohesion: 0.12
Nodes (8): ADAPTATEUR_EFFET, ENTREES, PREAMBULE_SHADER, Shader, source_shader(), utilise_le_temps(), entete(), OperateurPleinEcran<T>

### Community 45 - "master_ui.rs"
Cohesion: 0.18
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 46 - "super"
Cohesion: 0.16
Nodes (10): DELAI, AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, DEFAULT_PORT, parse_port(), port_from_env(), QUEUE_CAPACITY (+2 more)

### Community 47 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 48 - "EngineError"
Cohesion: 0.14
Nodes (12): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND, EngineError, Adaptateur, Graphe (+4 more)

### Community 49 - "NodeId"
Cohesion: 0.24
Nodes (5): EtatNoeud, texture_de(), NodeId, Graph, SortieTexture

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "Graph"
Cohesion: 0.14
Nodes (6): FichierComposant, Graph, ParamExpose, remapper_references(), un_composant_exporte_puis_importe_est_une_copie_independante(), Node

### Community 54 - "Incoming"
Cohesion: 0.16
Nodes (25): assert_proche(), canal(), enveloppe_monte_tient_et_redescend(), filtre_de_note_et_de_slot(), frappe_decroit_meme_si_la_note_est_tenue(), montage(), sans_etat_ableton_valeurs_neutres(), presence_expire_apres_cinq_secondes() (+17 more)

### Community 55 - "Params"
Cohesion: 0.10
Nodes (12): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, Bruit (+4 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.14
Nodes (21): ajout(), contenu(), deconnecter(), exemple(), exposer_et_masquer_un_parametre_s_annulent(), EXTENSION, FORMAT_FICHIER, grouper_puis_degrouper_rend_le_graphe_identique() (+13 more)

### Community 57 - "PortType"
Cohesion: 0.15
Nodes (9): entier_du_type(), est_kind_port(), noeud_structurel(), type_depuis_entier(), TYPES, PortType, Canaux, Geometrie (+1 more)

### Community 58 - "Projekt v3"
Cohesion: 0.20
Nodes (9): Compiler, Composants (sous-graphes), Organisation, Projekt v3, Sorties, Tests, Vidéo, Windows (+1 more)

### Community 59 - "presse_papiers.rs"
Cohesion: 0.23
Nodes (15): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+7 more)

### Community 60 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

### Community 61 - "sync.rs"
Cohesion: 0.15
Nodes (16): boite_noeuds(), commande_delier(), commande_deplacer_cadre(), commande_encadrer(), commande_vider_entree(), commande_vider_sortie(), index_entree(), index_sortie() (+8 more)

### Community 62 - "projekt-link/build-windows.sh"
Cohesion: 0.50
Nodes (3): CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, build-windows.sh script

### Community 63 - "scripts/build-windows.sh"
Cohesion: 0.22
Nodes (8): BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, FFMPEG_DIR, PKG_CONFIG_ALLOW_CROSS, PKG_CONFIG_PATH, PKG_CONFIG_SYSROOT_DIR, build-windows.sh script

### Community 65 - "projekt-engine"
Cohesion: 0.67
Nodes (4): projekt-app, projekt-engine, projekt-graph, projekt-video

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "lecteur.rs"
Cohesion: 0.14
Nodes (16): CAPACITE_FILE, Commande, Chercher, Envoi, Arret, Interrompu, Ok, envoyer() (+8 more)

### Community 78 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 79 - "crate"
Cohesion: 0.20
Nodes (8): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), chaque_mode_donne_la_couleur_attendue(), DESSOUS, DESSUS, octet(), reference()

### Community 80 - "ecrans.rs"
Cohesion: 0.21
Nodes (12): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+4 more)

### Community 81 - "courbes.rs"
Cohesion: 0.19
Nodes (10): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+2 more)

### Community 82 - "recherche.rs"
Cohesion: 0.19
Nodes (12): commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie(), lien_sous_point(), lien_sous_point_dans() (+4 more)

### Community 83 - "ajout"
Cohesion: 0.23
Nodes (9): ajout(), appliquer_deplacements(), deplacer_un_groupe_est_une_seule_entree_d_historique(), le_miroir_n_affiche_que_le_composant_ouvert(), le_miroir_suit_le_graphe(), Miroir, un_deplacement_de_l_editeur_devient_un_move_node_unique_par_geste(), un_lien_de_types_incompatibles_est_refuse_par_le_graphe() (+1 more)

### Community 84 - "launch.rs"
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 85 - "Params<'a>"
Cohesion: 0.20
Nodes (3): ajuster(), l_image_est_ajustee_sans_deformation(), Params<'a>

### Community 86 - "time"
Cohesion: 0.22
Nodes (9): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+1 more)

### Community 87 - "Lecteur"
Cohesion: 0.19
Nodes (3): StreamInfo, Lecteur, VideoFrame

### Community 88 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 89 - "registry.rs"
Cohesion: 0.22
Nodes (4): CadrageEntree, EnregistrementNoeud, definir_noeud!, PortDef

### Community 90 - ".remplacer"
Cohesion: 0.31
Nodes (4): Dialogue, Remplacement, Nouveau, Ouvrir

### Community 91 - "appliquer"
Cohesion: 0.42
Nodes (9): relier(), ajout(), inserer_sur_un_lien_est_un_seul_pas(), un_type_sans_port_compatible_ne_s_insere_pas(), appliquer(), commande_relier(), relier_une_entree_occupee_remplace_le_lien_en_une_entree_d_historique(), supprimer_plusieurs_noeuds_s_annule_d_un_coup() (+1 more)

### Community 93 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 94 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 95 - "Image"
Cohesion: 0.29
Nodes (4): resoudre_chemin(), Dessin, empreinte(), Image

### Community 96 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 97 - "operateurs/canaux_lissage.rs"
Cohesion: 0.57
Nodes (5): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), passe_bas_premier_ordre()

### Community 99 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 100 - "FrameFormat"
Cohesion: 0.50
Nodes (3): FrameFormat, Nv12, Rgba

## Knowledge Gaps
- **358 isolated node(s):** `AUTOSAVE`, `Editeur`, `Visionneuse`, `Nouveau`, `Ouvrir` (+353 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 565 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **38 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `moteur`, `Vue`, `app.rs`, `Contexte`, `Operateur`, `projekt-graph/src/tests.rs`, `Engine`, `Graph`, `graph.rs`, `operateurs/texture_video.rs`, `GraphError`, `Contexte<'a>`, `ParamValue`, `History`, `Command`, `TamponCode`, `Act`, `EngineError`, `App`, `Graph`, `Incoming`, `src/composant.rs`, `PortType`, `presse_papiers.rs`, `sync.rs`, `crate`, `courbes.rs`, `recherche.rs`, `ajout`, `time`, `appliquer`, `projekt-engine/src/lib.rs`, `operateurs/canaux_maths.rs`, `operateurs/texture_flou.rs`, `operateurs/canaux_declencheur.rs`, `operateurs/canaux_lissage.rs`, `operateurs/canaux_horloge.rs`?**
  _High betweenness centrality (0.205) - this node is a cross-community bridge._
- **Are the 55 inferred relationships involving `moteur()` (e.g. with `huit_macros_du_slot_choisi()` and `sans_etat_ableton_valeurs_neutres()`) actually correct?**
  _`moteur()` has 55 INFERRED edges - model-reasoned connections that need verification._
- **What connects `AUTOSAVE`, `Editeur`, `Visionneuse` to the rest of the system?**
  _358 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Vue` be split into smaller, more focused modules?**
  _Cohesion score 0.09142857142857143 - nodes in this community are weakly interconnected._
- **Why does `Contexte` connect `Contexte` to `Bruit`, `operateur.rs`, `state.rs`, `Operateur`, `Phase`, `operateurs/texture_shader.rs`, `NodeId`, `operateurs/texture_video.rs`, `Contexte<'a>`, `Params`, `Image`, `TextureNoeud`?**
  _High betweenness centrality (0.071) - this node is a cross-community bridge._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.13333333333333333 - nodes in this community are weakly interconnected._
- **Why does `Engine` connect `Engine` to `moteur`, `Vue`, `app.rs`, `operateurs/texture_video.rs`, `Contexte<'a>`, `ParamValue`, `TextureNoeud`, `state.rs`, `EngineError`, `NodeId`, `App`, `Incoming`, `crate`, `time`, `projekt-engine/src/lib.rs`, `operateurs/canaux_maths.rs`, `operateurs/canaux_declencheur.rs`, `operateurs/canaux_lissage.rs`, `operateurs/canaux_horloge.rs`?**
  _High betweenness centrality (0.061) - this node is a cross-community bridge._
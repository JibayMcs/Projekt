# Graph Report - application-reception-ableton-et-command  (2026-11-27)

## Corpus Check
- 141 files · ~100,085 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 10 file(s) not represented in the graph (top: (none) 4, .projekt 3, .toml 2)

## Summary
- 1955 nodes · 4575 edges · 113 communities (84 shown, 29 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 279 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `20717463`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- moteur
- Vue
- app.rs
- projekt-link/src/master.rs
- noeuds/ableton_macros.rs
- Contexte
- Operateur
- osc.rs
- cli.rs
- projet.rs
- projekt-graph/src/tests.rs
- Phase
- emitter.rs
- plein_ecran.rs
- Projekt Link - protocole Ableton (ou tout DAW) vers Projekt
- Engine
- graph.rs
- resolution.rs
- Video
- sender.rs
- GraphError
- plugin/src/lib.rs
- TextureNoeud
- VideoDecoder
- ParamValue
- queue.rs
- operateurs/texture_glsl.rs
- History
- HwBackend
- ProjektLinkMaster
- Command
- Emitter
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkNotes
- ProjektLinkFx
- TamponCode
- operateur.rs
- state.rs
- projekt-video-probe.rs
- decoder.rs
- 2. L'opérateur (projekt-engine)
- plugins/projekt-link/src/lib.rs
- Act
- operateurs/texture_shader.rs
- master_ui.rs
- afficher
- AudioIOLayout
- super
- projekt-app/src/master.rs
- NodeKindDef
- App
- Projekt v3 sous Windows
- NodeId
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
- .traiter
- noeuds/sortie_ecran.rs
- .new
- CommentId
- projekt-link-core
- check-rust.sh
- test-plugin.sh
- lecteur.rs
- Ring<T>
- operateurs/ableton_notes.rs
- crate
- ecrans.rs
- liaison.rs
- .texture_noeud
- EngineError
- Apercus
- Params<'a>
- time
- Lecteur
- operateurs/texture_image.rs
- Projekt Link (plugin VST3)
- .remplacer
- appliquer
- projekt-engine/src/lib.rs
- operateurs/canaux_maths.rs
- operateurs/texture_flou.rs
- Image
- operateurs/canaux_declencheur.rs
- operateurs/canaux_lissage.rs
- ParamKind
- Version 2 : pilotage, capture et export du clip
- Ableton
- lire_scene
- noeuds/ableton_presence.rs
- noeuds/ableton_transport.rs
- noeuds/canaux_bruit.rs
- noeuds/canaux_constante.rs
- noeuds/texture_flou.rs
- noeuds/canaux_lissage.rs
- noeuds/texture_seuil.rs
- composant_sortie.rs
- noeuds/texture_couleur.rs
- noeuds/texture_glsl.rs
- noeuds/texture_shader.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 203 edges
2. `App` - 76 edges
3. `GraphError` - 72 edges
4. `moteur()` - 70 edges
5. `Command` - 66 edges
6. `ajouter()` - 63 edges
7. `param()` - 63 edges
8. `Engine` - 60 edges
9. `NodeKindDef` - 56 edges
10. `History` - 50 edges

## Surprising Connections (you probably didn't know these)
- `main()` --calls--> `port_from_env()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/lib.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `msg_note()` --references--> `Incoming`  [EXTRACTED]
  crates/projekt-engine/src/tests.rs → plugins/projekt-link/src/osc.rs
- `msg_note_off()` --references--> `Incoming`  [EXTRACTED]
  crates/projekt-engine/src/tests.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`

## Communities (113 total, 29 thin omitted)

### Community 0 - "moteur"
Cohesion: 0.15
Nodes (40): sans_etat_ableton_valeurs_neutres(), sans_etat_ableton_absent(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), l_opacite_melange_le_dessus(), degrade_lineaire_de_rouge_a_bleu(), le_flou_directionnel_suit_l_angle(), glsl_invalide_garde_la_derniere_image_valide() (+32 more)

### Community 1 - "Vue"
Cohesion: 0.08
Nodes (14): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+6 more)

### Community 2 - "app.rs"
Cohesion: 0.15
Nodes (13): ajuster(), AUTOSAVE, DialogueComposant, FenetreSortie, l_image_est_ajustee_sans_deformation(), lancer(), menu_recherche(), Onglet (+5 more)

### Community 3 - "projekt-link/src/master.rs"
Cohesion: 0.07
Nodes (28): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+20 more)

### Community 5 - "Contexte"
Cohesion: 0.06
Nodes (22): Contexte, Composite, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT, Mix, .ENTREES (+14 more)

### Community 6 - "Operateur"
Cohesion: 0.05
Nodes (22): creer_par_defaut(), Operateur, Resultat, Canaux, Image, Inchange, Relais, Valeur (+14 more)

### Community 7 - "osc.rs"
Cohesion: 0.05
Nodes (52): l_indicateur_montre_le_tempo_les_slots_et_les_notes(), BPM, main(), NOTES, handle(), LinkHandle, lock(), MAX_CONTROLS (+44 more)

### Community 8 - "cli.rs"
Cohesion: 0.05
Nodes (32): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), AIDE (+24 more)

### Community 9 - "projet.rs"
Cohesion: 0.15
Nodes (13): annuler_jusqu_a_l_etat_enregistre_rend_non_modifie(), Configuration, DEMO, dossier_temp(), ecrire(), enregistrer_puis_ouvrir_redonne_le_meme_graphe(), la_demo_est_valide_et_complete(), la_resolution_du_projet_compte_comme_une_modification() (+5 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.11
Nodes (27): add(), aller_retour(), cadre(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses(), commentaires_serialises_et_anciens_fichiers_lisibles() (+19 more)

### Community 11 - "Phase"
Cohesion: 0.22
Nodes (9): avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien, Relache (+1 more)

### Community 12 - "emitter.rs"
Cohesion: 0.16
Nodes (17): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+9 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.12
Nodes (8): plein_ecran!, nettoyer_erreur(), OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.12
Nodes (3): Engine, canal(), rouge()

### Community 16 - "graph.rs"
Cohesion: 0.11
Nodes (12): check_pos(), Graph, la_scene_n_est_l_entree_n_moins_un(), les_reglages_font_l_aller_retour_json(), Liaison, Link, PortRef, pref() (+4 more)

### Community 17 - "resolution.rs"
Cohesion: 0.10
Nodes (13): MODEL_VERSION, CadrageEntree, EnregistrementNoeud, definir_noeud!, COTE_MAX, PARAM_FORMAT, PARAM_HAUTEUR, PARAM_LARGEUR (+5 more)

### Community 18 - "Video"
Cohesion: 0.23
Nodes (4): accelerateur(), Cadence, Planes, Video

### Community 19 - "sender.rs"
Cohesion: 0.15
Nodes (10): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, POLL, recv() (+2 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.18
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "TextureNoeud"
Cohesion: 0.13
Nodes (8): creer_texture(), Contexte<'a>, format_wgpu(), Ressources, TextureNoeud, FormatTexture, Rgba16Float, Rgba8

### Community 23 - "VideoDecoder"
Cohesion: 0.15
Nodes (7): compacter(), err(), VideoDecoder, FrameFormat, Nv12, Rgba, VideoFrame

### Community 24 - "ParamValue"
Cohesion: 0.13
Nodes (10): parametre_type(), ParamDef, ParamValue, Bool, Couleur, Float, Int, Texte (+2 more)

### Community 25 - "queue.rs"
Cohesion: 0.24
Nodes (7): channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T>, Ring

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.13
Nodes (11): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+3 more)

### Community 27 - "History"
Cohesion: 0.17
Nodes (11): ATTENTE_CALE, dossier(), FRAGMENT, image_a(), la_mire_est_decodee_et_convertie_en_rgb(), le_mode_cale_est_deterministe(), mesure_de_cadence(), mire() (+3 more)

### Community 28 - "HwBackend"
Cohesion: 0.12
Nodes (12): nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi, VideoError (+4 more)

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "Command"
Cohesion: 0.08
Nodes (31): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+23 more)

### Community 31 - "Emitter"
Cohesion: 0.17
Nodes (12): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, Emitter, note_poussee(), setup() (+4 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.13
Nodes (14): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Intégration dans Projekt (nœud `texture.video`), Linux natif (+6 more)

### Community 33 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .MIDI_INPUT, .MIDI_INPUT, ProjektLinkNotes, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL (+3 more)

### Community 34 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION, .VST3_CLASS_ID (+3 more)

### Community 35 - "TamponCode"
Cohesion: 0.31
Nodes (3): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode

### Community 36 - "operateur.rs"
Cohesion: 0.28
Nodes (5): Entree, fabrique(), FabriqueOperateur, fabriques(), operateur!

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

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.09
Nodes (22): AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black, Capture, Export, ExportCancel (+14 more)

### Community 43 - "Act"
Cohesion: 0.08
Nodes (31): Act, Aide, AjouterCommentaire, Annuler, BasculerSortie, Cadrer, ChoisirEcran, Coller (+23 more)

### Community 44 - "operateurs/texture_shader.rs"
Cohesion: 0.12
Nodes (8): ADAPTATEUR_EFFET, ENTREES, PREAMBULE_SHADER, Shader, source_shader(), utilise_le_temps(), entete(), OperateurPleinEcran<T>

### Community 45 - "master_ui.rs"
Cohesion: 0.20
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 46 - "afficher"
Cohesion: 0.16
Nodes (13): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+5 more)

### Community 47 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 48 - "super"
Cohesion: 0.24
Nodes (5): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND

### Community 49 - "projekt-app/src/master.rs"
Cohesion: 0.18
Nodes (6): MESSAGE_CAPTURE, message_erreur_liaison(), Resume, SlotActif, texte_resume(), un_port_occupe_donne_un_message_clair()

### Community 50 - "NodeKindDef"
Cohesion: 0.05
Nodes (20): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+12 more)

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.13
Nodes (10): EtatNoeud, texture_de(), est_kind_port(), Graph, un_composant_exporte_puis_importe_est_une_copie_independante(), NodeId, Graph, SortieTexture (+2 more)

### Community 54 - "Incoming"
Cohesion: 0.20
Nodes (17): presence_expire_apres_cinq_secondes(), assert_proche(), canal(), CANAUX, nouvel_etat_recalcule_a_temps_identique(), sans_etat_ableton_valeurs_neutres(), transport_a_l_arret_sans_extrapolation(), transport_simule_avec_phases_et_pulse() (+9 more)

### Community 55 - "Params"
Cohesion: 0.09
Nodes (12): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, EtatCanal (+4 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.10
Nodes (28): ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), exposer_et_masquer_un_parametre_s_annulent(), EXTENSION, FichierComposant (+20 more)

### Community 57 - "PortType"
Cohesion: 0.18
Nodes (6): TYPES, PortDef, PortType, Canaux, Geometrie, Valeur

### Community 58 - "Projekt v3"
Cohesion: 0.20
Nodes (9): Compiler, Composants (sous-graphes), Organisation, Projekt v3, Sorties, Tests, Vidéo, Windows (+1 more)

### Community 59 - "presse_papiers.rs"
Cohesion: 0.21
Nodes (16): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+8 more)

### Community 60 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

### Community 61 - "sync.rs"
Cohesion: 0.07
Nodes (45): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+37 more)

### Community 62 - "projekt-link/build-windows.sh"
Cohesion: 0.50
Nodes (3): CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, build-windows.sh script

### Community 63 - "scripts/build-windows.sh"
Cohesion: 0.22
Nodes (8): BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, FFMPEG_DIR, PKG_CONFIG_ALLOW_CROSS, PKG_CONFIG_PATH, PKG_CONFIG_SYSROOT_DIR, build-windows.sh script

### Community 65 - "projekt-engine"
Cohesion: 0.67
Nodes (4): projekt-app, projekt-engine, projekt-graph, projekt-video

### Community 69 - ".traiter"
Cohesion: 0.22
Nodes (9): dossier(), Effet, PleinEcran, Scene, la_scene_vient_de_la_table_relative_au_projet(), le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet(), le_statut_renvoie_scene_capture_export_et_message(), Pilotage (+1 more)

### Community 71 - ".new"
Cohesion: 0.33
Nodes (3): choix_ecran(), selecteur_noeud(), widget_param()

### Community 72 - "CommentId"
Cohesion: 0.23
Nodes (7): Edition, EtatCommentaires, Commentaire, CommentId, GenreCommentaire, Cadre, Note

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "lecteur.rs"
Cohesion: 0.14
Nodes (16): CAPACITE_FILE, Commande, Chercher, Envoi, Arret, Interrompu, Ok, envoyer() (+8 more)

### Community 78 - "operateurs/ableton_notes.rs"
Cohesion: 0.44
Nodes (9): assert_proche(), canal(), enveloppe_monte_tient_et_redescend(), filtre_de_note_et_de_slot(), frappe_decroit_meme_si_la_note_est_tenue(), montage(), sans_etat_ableton_valeurs_neutres(), msg_note() (+1 more)

### Community 79 - "crate"
Cohesion: 0.16
Nodes (12): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4(), chaque_mode_donne_la_couleur_attendue() (+4 more)

### Community 80 - "ecrans.rs"
Cohesion: 0.21
Nodes (12): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+4 more)

### Community 81 - "liaison.rs"
Cohesion: 0.27
Nodes (6): est_liable(), ligne(), resume(), sources(), texte_valeur(), sans_slot_ni_transport_l_indicateur_attend()

### Community 82 - ".texture_noeud"
Cohesion: 0.20
Nodes (3): Chargee, Dessin, Texture

### Community 83 - "EngineError"
Cohesion: 0.24
Nodes (7): EngineError, Adaptateur, Graphe, Lecture, PasDeTexture, Peripherique, f16_vers_f32()

### Community 86 - "time"
Cohesion: 0.27
Nodes (7): assert_proche(), canal(), huit_macros_du_slot_choisi(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres()

### Community 88 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 90 - ".remplacer"
Cohesion: 0.31
Nodes (4): Dialogue, Remplacement, Nouveau, Ouvrir

### Community 93 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 94 - "operateurs/texture_flou.rs"
Cohesion: 0.32
Nodes (6): ECHANTILLONS, FRAGMENT, point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 95 - "Image"
Cohesion: 0.29
Nodes (4): resoudre_chemin(), Dessin, empreinte(), Image

### Community 96 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 97 - "operateurs/canaux_lissage.rs"
Cohesion: 0.57
Nodes (5): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), passe_bas_premier_ordre()

### Community 98 - "ParamKind"
Cohesion: 0.25
Nodes (8): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 99 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

## Knowledge Gaps
- **361 isolated node(s):** `AUTOSAVE`, `Editeur`, `Visionneuse`, `Nouveau`, `Ouvrir` (+356 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 580 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **29 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `moteur`, `Vue`, `app.rs`, `Contexte`, `Operateur`, `cli.rs`, `projekt-graph/src/tests.rs`, `Engine`, `graph.rs`, `GraphError`, `TextureNoeud`, `ParamValue`, `History`, `Command`, `TamponCode`, `Act`, `afficher`, `App`, `Incoming`, `src/composant.rs`, `presse_papiers.rs`, `sync.rs`, `.new`, `CommentId`, `operateurs/ableton_notes.rs`, `crate`, `liaison.rs`, `.texture_noeud`, `EngineError`, `Apercus`, `time`, `appliquer`, `projekt-engine/src/lib.rs`, `operateurs/canaux_maths.rs`, `operateurs/texture_flou.rs`, `operateurs/canaux_declencheur.rs`, `operateurs/canaux_lissage.rs`?**
  _High betweenness centrality (0.229) - this node is a cross-community bridge._
- **Are the 55 inferred relationships involving `moteur()` (e.g. with `huit_macros_du_slot_choisi()` and `sans_etat_ableton_valeurs_neutres()`) actually correct?**
  _`moteur()` has 55 INFERRED edges - model-reasoned connections that need verification._
- **What connects `AUTOSAVE`, `Editeur`, `Visionneuse` to the rest of the system?**
  _361 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Vue` be split into smaller, more focused modules?**
  _Cohesion score 0.07743496672716274 - nodes in this community are weakly interconnected._
- **Why does `Contexte` connect `Contexte` to `operateur.rs`, `state.rs`, `Operateur`, `Phase`, `operateurs/texture_shader.rs`, `Video`, `NodeId`, `TextureNoeud`, `Params`, `Image`?**
  _High betweenness centrality (0.068) - this node is a cross-community bridge._
- **Should `projekt-link/src/master.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06545879602571596 - nodes in this community are weakly interconnected._
- **Why does `App` connect `App` to `Vue`, `app.rs`, `TamponCode`, `Ableton`, `.traiter`, `.new`, `CommentId`, `projet.rs`, `osc.rs`, `Act`, `Engine`, `ecrans.rs`, `Apercus`, `NodeId`, `.remplacer`, `appliquer`, `sync.rs`?**
  _High betweenness centrality (0.064) - this node is a cross-community bridge._
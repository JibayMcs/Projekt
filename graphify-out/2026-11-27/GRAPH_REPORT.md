# Graph Report - application-serveur-mcp-integre  (2026-11-27)

## Corpus Check
- 157 files · ~111,447 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 10 file(s) not represented in the graph (top: (none) 4, .projekt 3, .toml 2)

## Summary
- 2270 nodes · 5222 edges · 112 communities (96 shown, 16 thin omitted)
- Extraction: 95% EXTRACTED · 5% INFERRED · 0% AMBIGUOUS · INFERRED: 262 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `666fa63f`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- moteur
- Vue
- app.rs
- super
- tests/outils.rs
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
- Graph
- graph.rs
- Video
- sender.rs
- GraphError
- plugin/src/lib.rs
- TextureNoeud
- VideoDecoder
- ParamValue
- queue.rs
- operateurs/texture_glsl.rs
- operateurs/texture_video.rs
- HwBackend
- ProjektLinkMaster
- Command
- src/outils.rs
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
- analyse.rs
- AudioIOLayout
- EngineError
- projekt-app/src/master.rs
- crate
- App
- Projekt v3 sous Windows
- Graph
- Incoming
- Params
- src/composant.rs
- CommandeMcp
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
- NodeId
- projekt-mcp/src/lib.rs
- src/mcp.rs
- projekt-link-core
- check-rust.sh
- test-plugin.sh
- lecteur.rs
- Ring<T>
- History
- operateurs/texture_composite.rs
- ecrans.rs
- liaison.rs
- Texture
- projekt-link/src/master.rs
- recherche.rs
- Params<'a>
- time
- Lecteur
- operateurs/texture_image.rs
- Projekt Link (plugin VST3)
- .remplacer
- service.rs
- projekt-engine/src/lib.rs
- operateurs/canaux_maths.rs
- launch.rs
- Image
- operateurs/canaux_declencheur.rs
- operateurs/canaux_lissage.rs
- ParamKind
- Version 2 : pilotage, capture et export du clip
- HoteMemoire
- lire_scene
- Partage
- serveur.rs
- Serveur MCP de Projekt (v3)
- un_composant_exporte_puis_importe_est_une_copie_independante
- Instantane
- operateurs/canaux_horloge.rs
- EtatGraphe
- Bruit
- FrameFormat
- .mcp.json

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 215 edges
2. `App` - 78 edges
3. `GraphError` - 72 edges
4. `moteur()` - 71 edges
5. `Command` - 67 edges
6. `Engine` - 65 edges
7. `ajouter()` - 64 edges
8. `param()` - 64 edges
9. `NodeKindDef` - 57 edges
10. `History` - 55 edges

## Surprising Connections (you probably didn't know these)
- `main()` --calls--> `port_from_env()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/lib.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`

## Communities (112 total, 16 thin omitted)

### Community 0 - "moteur"
Cohesion: 0.13
Nodes (47): sans_etat_ableton_valeurs_neutres(), sans_etat_ableton_absent(), sans_peripherique_rend_zeros(), amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), ligne_invalide_signalee(), plusieurs_canaux_nommes() (+39 more)

### Community 1 - "Vue"
Cohesion: 0.09
Nodes (6): Apercus, couleur_port(), menu_ajout(), MINIATURE, Recherche, Vue

### Community 2 - "app.rs"
Cohesion: 0.12
Nodes (14): AUTOSAVE, choix_ecran(), DialogueComposant, FenetreSortie, g_ajout(), lancer(), menu_recherche(), Onglet (+6 more)

### Community 3 - "super"
Cohesion: 0.14
Nodes (8): DELAI, Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.08
Nodes (24): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), Banc, create_shader_glsl() (+16 more)

### Community 5 - "Contexte"
Cohesion: 0.06
Nodes (22): Contexte, Composite, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT, Mix, .ENTREES (+14 more)

### Community 6 - "Operateur"
Cohesion: 0.05
Nodes (21): creer_par_defaut(), Operateur, Resultat, Canaux, Image, Inchange, Relais, Valeur (+13 more)

### Community 7 - "osc.rs"
Cohesion: 0.06
Nodes (50): l_indicateur_montre_le_tempo_les_slots_et_les_notes(), main(), handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive() (+42 more)

### Community 8 - "cli.rs"
Cohesion: 0.11
Nodes (20): AIDE, analyser(), Commande, Aide, Info, Interface, Snapshot, Version (+12 more)

### Community 9 - "projet.rs"
Cohesion: 0.07
Nodes (25): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), annuler_jusqu_a_l_etat_enregistre_rend_non_modifie() (+17 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.06
Nodes (49): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+41 more)

### Community 11 - "Phase"
Cohesion: 0.22
Nodes (9): avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien, Relache (+1 more)

### Community 12 - "emitter.rs"
Cohesion: 0.11
Nodes (27): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, controls(), drain(), Emitter (+19 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.12
Nodes (8): plein_ecran!, nettoyer_erreur(), OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.09
Nodes (3): Engine, canal(), rouge()

### Community 16 - "Graph"
Cohesion: 0.14
Nodes (6): Graph, les_reglages_font_l_aller_retour_json(), Liaison, un_graphe_sans_reglages_ne_les_ecrit_pas(), une_commande_se_defait_et_se_rejoue(), resolution_valide()

### Community 17 - "graph.rs"
Cohesion: 0.08
Nodes (17): Ableton, .SCENES_MAX, check_pos(), la_scene_n_est_l_entree_n_moins_un(), Link, PortRef, pref(), reglages() (+9 more)

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (12): AudioBlock, bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts (+4 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.19
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "TextureNoeud"
Cohesion: 0.13
Nodes (8): creer_texture(), Contexte<'a>, format_wgpu(), Ressources, TextureNoeud, FormatTexture, Rgba16Float, Rgba8

### Community 23 - "VideoDecoder"
Cohesion: 0.16
Nodes (8): compacter(), err(), VideoDecoder, VideoError, AcceleraterInconnu, AccelerateurIndisponible, AucunFluxVideo, Ffmpeg

### Community 24 - "ParamValue"
Cohesion: 0.12
Nodes (12): est_liable(), parametre_type(), parametres_communs(), ParamDef, ParamValue, Bool, Couleur, Float (+4 more)

### Community 25 - "queue.rs"
Cohesion: 0.16
Nodes (9): canal(), CONTINUS, channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T> (+1 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.13
Nodes (11): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+3 more)

### Community 27 - "operateurs/texture_video.rs"
Cohesion: 0.33
Nodes (9): ATTENTE_CALE, dossier(), FRAGMENT, image_a(), la_mire_est_decodee_et_convertie_en_rgb(), le_mode_cale_est_deterministe(), mesure_de_cadence(), mire() (+1 more)

### Community 28 - "HwBackend"
Cohesion: 0.13
Nodes (8): accelerateur(), nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "Command"
Cohesion: 0.08
Nodes (24): commande_delier(), Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+16 more)

### Community 31 - "src/outils.rs"
Cohesion: 0.10
Nodes (20): Requete, Ableton, Annuler, Appliquer, Erreurs, Graphe, Refaire, Snapshot (+12 more)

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

### Community 46 - "analyse.rs"
Cohesion: 0.11
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 48 - "EngineError"
Cohesion: 0.14
Nodes (12): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND, EngineError, Adaptateur, Graphe (+4 more)

### Community 49 - "projekt-app/src/master.rs"
Cohesion: 0.19
Nodes (6): MESSAGE_CAPTURE, message_erreur_liaison(), Resume, SlotActif, texte_resume(), un_port_occupe_donne_un_message_clair()

### Community 50 - "crate"
Cohesion: 0.03
Nodes (43): ECHANTILLONS, FRAGMENT, rouge(), FRAGMENT, definition(), definition(), definition(), definition() (+35 more)

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "Graph"
Cohesion: 0.17
Nodes (3): est_kind_port(), Graph, Node

### Community 54 - "Incoming"
Cohesion: 0.15
Nodes (26): assert_proche(), canal(), enveloppe_monte_tient_et_redescend(), filtre_de_note_et_de_slot(), frappe_decroit_meme_si_la_note_est_tenue(), montage(), sans_etat_ableton_valeurs_neutres(), presence_expire_apres_cinq_secondes() (+18 more)

### Community 55 - "Params"
Cohesion: 0.08
Nodes (12): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, EtatCanal (+4 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.09
Nodes (30): ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), exposer_et_masquer_un_parametre_s_annulent(), EXTENSION, FORMAT_FICHIER (+22 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.13
Nodes (24): appliquer_commandes(), CommandeMcp, AjouterNoeud, Delier, DelierModulation, DeplacerNoeud, LierModulation, ReglerParametre (+16 more)

### Community 58 - "Projekt v3"
Cohesion: 0.18
Nodes (10): Compiler, Composants (sous-graphes), Organisation, Projekt v3, Serveur MCP, Sorties, Tests, Vidéo (+2 more)

### Community 59 - "presse_papiers.rs"
Cohesion: 0.21
Nodes (16): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+8 more)

### Community 60 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

### Community 61 - "sync.rs"
Cohesion: 0.11
Nodes (30): ajout(), appliquer(), appliquer_deplacements(), boite_noeuds(), commande_deplacer_cadre(), commande_encadrer(), commande_relier(), commande_supprimer() (+22 more)

### Community 62 - "projekt-link/build-windows.sh"
Cohesion: 0.50
Nodes (3): CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, build-windows.sh script

### Community 63 - "scripts/build-windows.sh"
Cohesion: 0.22
Nodes (8): BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, FFMPEG_DIR, PKG_CONFIG_ALLOW_CROSS, PKG_CONFIG_PATH, PKG_CONFIG_SYSROOT_DIR, build-windows.sh script

### Community 65 - "projekt-engine"
Cohesion: 0.47
Nodes (6): projekt-app, projekt-audio, projekt-engine, projekt-graph, projekt-mcp, projekt-video

### Community 69 - ".traiter"
Cohesion: 0.20
Nodes (9): dossier(), Effet, PleinEcran, Scene, la_scene_vient_de_la_table_relative_au_projet(), le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet(), le_statut_renvoie_scene_capture_export_et_message(), Pilotage (+1 more)

### Community 70 - "NodeId"
Cohesion: 0.15
Nodes (13): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+5 more)

### Community 71 - "projekt-mcp/src/lib.rs"
Cohesion: 0.14
Nodes (17): canal(), ErreurNoeud, Hote, Message, Pont, RapportErreurs, repondre(), Reponse (+9 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.11
Nodes (10): etat_ableton(), HoteMcp, la_valeur_d_un_parametre_passe_par_history(), lancer(), Mcp, SANS_GPU, sortie_par_defaut(), un_ajout_par_lot_s_annule_par_undo() (+2 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "lecteur.rs"
Cohesion: 0.14
Nodes (16): CAPACITE_FILE, Commande, Chercher, Envoi, Arret, Interrompu, Ok, envoyer() (+8 more)

### Community 78 - "History"
Cohesion: 0.18
Nodes (9): Applied, auto_key(), Entry, GestureKey, Custom, Liaison, Move, Param (+1 more)

### Community 79 - "operateurs/texture_composite.rs"
Cohesion: 0.47
Nodes (5): chaque_mode_donne_la_couleur_attendue(), DESSOUS, DESSUS, octet(), reference()

### Community 80 - "ecrans.rs"
Cohesion: 0.21
Nodes (12): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+4 more)

### Community 81 - "liaison.rs"
Cohesion: 0.24
Nodes (5): ligne(), resume(), sources(), texte_valeur(), sans_slot_ni_transport_l_indicateur_attend()

### Community 82 - "Texture"
Cohesion: 0.29
Nodes (4): Chargee, Dessin, Planes, Texture

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 84 - "recherche.rs"
Cohesion: 0.17
Nodes (15): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+7 more)

### Community 85 - "Params<'a>"
Cohesion: 0.20
Nodes (3): ajuster(), l_image_est_ajustee_sans_deformation(), Params<'a>

### Community 86 - "time"
Cohesion: 0.20
Nodes (9): assert_proche(), canal(), huit_macros_du_slot_choisi(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres(), BPM (+1 more)

### Community 87 - "Lecteur"
Cohesion: 0.17
Nodes (3): StreamInfo, Lecteur, VideoFrame

### Community 88 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 90 - ".remplacer"
Cohesion: 0.43
Nodes (4): Dialogue, Remplacement, Nouveau, Ouvrir

### Community 91 - "service.rs"
Cohesion: 0.12
Nodes (7): NOMS_CANAUX, BLOCS_EN_ATTENTE, construire(), NB_VALEURS, nom_du_peripherique(), peripherique_inconnu_signale_une_erreur_et_rend_zeros(), peripheriques()

### Community 92 - "projekt-engine/src/lib.rs"
Cohesion: 0.40
Nodes (4): EtatNoeud, EvalReport, texture_de(), valeur_liee()

### Community 93 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 94 - "launch.rs"
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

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

### Community 100 - "HoteMemoire"
Cohesion: 0.18
Nodes (4): png_borne(), ResultatHistorique, HoteMemoire, HoteSansAbleton

### Community 102 - "Partage"
Cohesion: 0.23
Nodes (5): EntreeAudio, executer(), ouvrir(), Partage, REGISTRE

### Community 103 - "serveur.rs"
Cohesion: 0.17
Nodes (5): PORT_DEFAUT, port_depuis(), port_par_defaut(), ServeurMcp, VARIABLE_PORT

### Community 104 - "Serveur MCP de Projekt (v3)"
Cohesion: 0.17
Nodes (11): Architecture, Commandes de `apply_commands`, Configuration de Claude Code, Lancement, Modifications et annulation, Outils, Port, Rendu (`snapshot`) (+3 more)

### Community 105 - "un_composant_exporte_puis_importe_est_une_copie_independante"
Cohesion: 0.27
Nodes (3): FichierComposant, remapper_references(), un_composant_exporte_puis_importe_est_une_copie_independante()

### Community 107 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 110 - "FrameFormat"
Cohesion: 0.50
Nodes (3): FrameFormat, Nv12, Rgba

## Knowledge Gaps
- **418 isolated node(s):** `projekt-v3`, `AUTOSAVE`, `Editeur`, `Visionneuse`, `Nouveau` (+413 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 688 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **16 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `moteur`, `Vue`, `app.rs`, `Contexte`, `Operateur`, `projet.rs`, `projekt-graph/src/tests.rs`, `Engine`, `Graph`, `graph.rs`, `GraphError`, `TextureNoeud`, `ParamValue`, `queue.rs`, `operateurs/texture_video.rs`, `Command`, `src/outils.rs`, `TamponCode`, `Act`, `EngineError`, `crate`, `App`, `Graph`, `Incoming`, `src/composant.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `projekt-mcp/src/lib.rs`, `src/mcp.rs`, `History`, `liaison.rs`, `Texture`, `recherche.rs`, `time`, `projekt-engine/src/lib.rs`, `operateurs/canaux_maths.rs`, `operateurs/canaux_declencheur.rs`, `operateurs/canaux_lissage.rs`, `HoteMemoire`, `un_composant_exporte_puis_importe_est_une_copie_independante`, `operateurs/canaux_horloge.rs`, `EtatGraphe`?**
  _High betweenness centrality (0.257) - this node is a cross-community bridge._
- **Are the 56 inferred relationships involving `moteur()` (e.g. with `huit_macros_du_slot_choisi()` and `sans_etat_ableton_valeurs_neutres()`) actually correct?**
  _`moteur()` has 56 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `AUTOSAVE`, `Editeur` to the rest of the system?**
  _418 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `moteur` be split into smaller, more focused modules?**
  _Cohesion score 0.13019607843137254 - nodes in this community are weakly interconnected._
- **Why does `Contexte` connect `Contexte` to `operateur.rs`, `state.rs`, `Operateur`, `NodeId`, `Phase`, `operateurs/texture_shader.rs`, `Bruit`, `Video`, `TextureNoeud`, `Params`, `operateurs/texture_glsl.rs`, `projekt-engine/src/lib.rs`, `Image`?**
  _High betweenness centrality (0.067) - this node is a cross-community bridge._
- **Should `Vue` be split into smaller, more focused modules?**
  _Cohesion score 0.09142857142857143 - nodes in this community are weakly interconnected._
- **Why does `GraphError` connect `GraphError` to `NodeId`, `un_composant_exporte_puis_importe_est_une_copie_independante`, `projekt-graph/src/tests.rs`, `History`, `EngineError`, `graph.rs`, `Graph`, `Graph`, `src/composant.rs`, `ParamValue`?**
  _High betweenness centrality (0.059) - this node is a cross-community bridge._
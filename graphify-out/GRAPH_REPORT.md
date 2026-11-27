# Graph Report - noeuds-incrustation-contours-et-couleurs  (2026-11-27)

## Corpus Check
- 176 files · ~126,707 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 11 file(s) not represented in the graph (top: (none) 4, .projekt 4, .toml 2)

## Summary
- 2575 nodes · 5977 edges · 166 communities (113 shown, 53 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 361 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `6ae65f95`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- moteur
- Vue
- Onglet
- StatusShared
- repondre
- Uniformes
- Contexte
- osc.rs
- cli.rs
- projet.rs
- projekt-graph/src/tests.rs
- Phase
- emitter.rs
- PipelinePleinEcran
- Projekt Link - protocole Ableton (ou tout DAW) vers Projekt
- Engine
- graph.rs
- resolution.rs
- Video
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- VideoDecoder
- ParamValue
- queue.rs
- operateurs/texture_glsl.rs
- operateurs/texture_video.rs
- HwBackend
- ProjektLinkMaster
- Command
- tests/outils.rs
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkNotes
- ProjektLinkFx
- Emitter
- Operateur
- state.rs
- projekt-video-probe.rs
- decoder.rs
- 2. L'opérateur (projekt-engine)
- plugins/projekt-link/src/lib.rs
- Act
- service.rs
- master_ui.rs
- analyse.rs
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
- Partage
- server.rs
- projekt-mcp/src/lib.rs
- src/mcp.rs
- projekt-link-core
- check-rust.sh
- test-plugin.sh
- lecteur.rs
- Ring<T>
- pulse.rs
- crate
- afficher
- Apercus
- PipelineCompute
- projekt-link/src/master.rs
- .traiter
- groupe
- bibliotheque.rs
- Lecteur
- operateurs/texture_image.rs
- Projekt Link (plugin VST3)
- .enregistrer
- app.rs
- operateurs/canaux_maths.rs
- launch.rs
- Image
- operateurs/canaux_declencheur.rs
- operateurs/canaux_lissage.rs
- Params<'a>
- Version 2 : pilotage, capture et export du clip
- HoteMemoire
- projekt-link-sim.rs
- rendre
- serveur.rs
- Serveur MCP de Projekt (v3)
- rendu3d.rs
- ConfigRendu3d
- NoeudCanaux
- operateurs/ableton_transport.rs
- TextureNoeud
- FrameFormat
- .mcp.json
- History
- operateurs/texture_shader.rs
- CommentId
- decode_message
- noeuds/audio_analyse.rs
- noeuds/sortie_ecran.rs
- EtatGpu
- noeuds/ableton_macros.rs
- noeuds/ableton_presence.rs
- noeuds/ableton_transport.rs
- noeuds/canaux_bruit.rs
- composant_entree.rs
- operateurs/texture_flou.rs
- noeuds/texture_composite.rs
- TypeLiaison
- noeuds/texture_recadrage.rs
- noeuds/texture_retroaction.rs
- noeuds/texture_seuil.rs
- EngineError
- noeuds/texture_transformation.rs
- Source
- Registry
- gpu.rs
- DispositionSommets
- Commande
- Bruit
- registry.rs
- operateurs/texture_retroaction.rs
- Contours
- Mix
- noeuds/ableton_niveau.rs
- noeuds/canaux_constante.rs
- noeuds/canaux_declencheur.rs
- noeuds/texture_bruit.rs
- Niveaux
- Transformation
- noeuds/texture_incrustation_couleur.rs
- noeuds/texture_incrustation_luminance.rs
- noeuds/texture_mix.rs
- noeuds/texture_niveaux.rs
- lire_scene
- AnalyseAudio
- noeuds/ableton_notes.rs
- noeuds/canaux_horloge.rs
- noeuds/canaux_maths.rs
- noeuds/composant.rs
- noeuds/texture_contours.rs
- noeuds/texture_couleur.rs
- noeuds/texture_degrade.rs
- noeuds/texture_image.rs
- noeuds/texture_masque.rs
- noeuds/texture_shader.rs
- noeuds/texture_video.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 227 edges
2. `moteur()` - 93 edges
3. `ajouter()` - 88 edges
4. `param()` - 84 edges
5. `App` - 83 edges
6. `GraphError` - 72 edges
7. `History` - 68 edges
8. `Command` - 67 edges
9. `Engine` - 64 edges
10. `NodeKindDef` - 63 edges

## Surprising Connections (you probably didn't know these)
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `status_bytes()` --calls--> `encode_status()`  [INFERRED]
  crates/projekt-link/src/server.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`

## Communities (166 total, 53 thin omitted)

### Community 0 - "moteur"
Cohesion: 0.11
Nodes (55): sans_etat_ableton_absent(), sans_peripherique_l_erreur_est_signalee_et_reessayee(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), l_opacite_melange_le_dessus(), bord_detecte_et_fond_ailleurs(), bord_vertical(), lignes_de_niveau_couvrent_une_partie_de_l_image() (+47 more)

### Community 1 - "Vue"
Cohesion: 0.07
Nodes (16): menu_recherche(), bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes() (+8 more)

### Community 2 - "Onglet"
Cohesion: 0.67
Nodes (3): Onglet, Editeur, Visionneuse

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "repondre"
Cohesion: 0.17
Nodes (11): Hote, repondre(), Reponse, Ableton, Appliquer, Canaux, Chemin, Erreurs (+3 more)

### Community 5 - "Uniformes"
Cohesion: 0.06
Nodes (21): Composite, .ENTREES, .FRAGMENT, DecalageChromatique, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT (+13 more)

### Community 6 - "Contexte"
Cohesion: 0.05
Nodes (22): Contexte, Resultat, Canaux, Image, Inchange, Relais, Valeur, Transport (+14 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (26): audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control(), encode_event() (+18 more)

### Community 8 - "cli.rs"
Cohesion: 0.18
Nodes (11): AIDE, analyser(), IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), lancer(), position_analysee(), rendre_a_position() (+3 more)

### Community 9 - "projet.rs"
Cohesion: 0.12
Nodes (22): annuler_jusqu_a_l_etat_enregistre_rend_non_modifie(), Configuration, DEMO, deux_chargements_de_scene_gardent_le_projet_principal(), dossier_temp(), ecrire(), enregistrer_document(), enregistrer_document_ecrit_le_chemin_donne_ou_celui_du_projet() (+14 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.12
Nodes (26): add(), aller_retour(), c(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_serialises_et_anciens_fichiers_lisibles(), connect(), liaison_commandes_et_inverses() (+18 more)

### Community 11 - "Phase"
Cohesion: 0.22
Nodes (9): avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien, Relache (+1 more)

### Community 12 - "emitter.rs"
Cohesion: 0.17
Nodes (19): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+11 more)

### Community 13 - "PipelinePleinEcran"
Cohesion: 0.18
Nodes (3): Entree, passe(), PipelinePleinEcran

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.08
Nodes (5): Engine, EvalReport, valeur_liee(), canal(), rouge()

### Community 16 - "graph.rs"
Cohesion: 0.09
Nodes (13): Ableton, .SCENES_MAX, check_pos(), Graph, la_scene_n_est_l_entree_n_moins_un(), les_reglages_font_l_aller_retour_json(), Liaison, Link (+5 more)

### Community 17 - "resolution.rs"
Cohesion: 0.13
Nodes (10): MODEL_VERSION, COTE_MAX, PARAM_FORMAT, PARAM_HAUTEUR, PARAM_LARGEUR, PARAM_RESOLUTION, PREFIXE_COMMUN, RESOLUTION_HISTORIQUE (+2 more)

### Community 18 - "Video"
Cohesion: 0.20
Nodes (5): accelerateur(), Cadence, Dessin, Planes, Video

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (11): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts, POLL (+3 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.19
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "Contexte<'a>"
Cohesion: 0.13
Nodes (3): Contexte<'a>, format_wgpu(), Ressources

### Community 23 - "VideoDecoder"
Cohesion: 0.18
Nodes (8): err(), hw_params(), VideoDecoder, VideoError, AcceleraterInconnu, AccelerateurIndisponible, AucunFluxVideo, Ffmpeg

### Community 24 - "ParamValue"
Cohesion: 0.06
Nodes (26): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode, est_liable(), ligne(), sources(), texte_valeur(), parametre_type() (+18 more)

### Community 25 - "queue.rs"
Cohesion: 0.24
Nodes (7): channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T>, Ring

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.13
Nodes (11): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+3 more)

### Community 27 - "operateurs/texture_video.rs"
Cohesion: 0.33
Nodes (9): ATTENTE_CALE, dossier(), FRAGMENT, image_a(), la_mire_est_decodee_et_convertie_en_rgb(), le_mode_cale_est_deterministe(), mesure_de_cadence(), mire() (+1 more)

### Community 28 - "HwBackend"
Cohesion: 0.14
Nodes (8): nom_accelerateur(), ordre_auto(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "Command"
Cohesion: 0.08
Nodes (31): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+23 more)

### Community 31 - "tests/outils.rs"
Cohesion: 0.05
Nodes (45): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), CanauxParams, CreateShaderParams, DELAI_REPONSE, EnregistrerParams, HistoriqueParams (+37 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.13
Nodes (14): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Intégration dans Projekt (nœud `texture.video`), Linux natif (+6 more)

### Community 33 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .VST3_SUBCATEGORIES, .VST3_SUBCATEGORIES, ProjektLinkNotes, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR (+3 more)

### Community 34 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+3 more)

### Community 35 - "Emitter"
Cohesion: 0.18
Nodes (9): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, Emitter, setup_master(), to_i16() (+1 more)

### Community 36 - "Operateur"
Cohesion: 0.12
Nodes (10): creer_par_defaut(), fabrique(), FabriqueOperateur, fabriques(), operateur!, Operateur, Flou, pas() (+2 more)

### Community 37 - "state.rs"
Cohesion: 0.08
Nodes (22): Attack, beat_bar_pulse(), decay(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), frac(), HeldNote (+14 more)

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "decoder.rs"
Cohesion: 0.13
Nodes (4): choisir_format(), codec_supporte(), creer_peripherique(), init_ffmpeg()

### Community 40 - "2. L'opérateur (projekt-engine)"
Cohesion: 0.14
Nodes (13): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Compute et 3D : passes avancées, Conventions (+5 more)

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.09
Nodes (23): main(), AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black, Capture, Export (+15 more)

### Community 43 - "Act"
Cohesion: 0.08
Nodes (31): Act, Aide, AjouterCommentaire, Annuler, BasculerSortie, Cadrer, ChoisirEcran, Coller (+23 more)

### Community 44 - "service.rs"
Cohesion: 0.11
Nodes (11): NOMS_CANAUX, BLOCS_EN_ATTENTE, composer_liste(), construire(), liste_commence_par_la_sortie_systeme_sans_doublon(), moniteurs(), NB_VALEURS, nom_du_peripherique() (+3 more)

### Community 45 - "master_ui.rs"
Cohesion: 0.20
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 46 - "analyse.rs"
Cohesion: 0.11
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 48 - "super"
Cohesion: 0.17
Nodes (5): Ajustement, Etirer, Remplir, ToutMontrer, WGSL_AJUSTEMENT

### Community 49 - "projekt-app/src/master.rs"
Cohesion: 0.13
Nodes (14): resume(), dossier(), Scene, l_indicateur_montre_le_tempo_les_slots_et_les_notes(), la_scene_vient_de_la_table_relative_au_projet(), le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet(), MESSAGE_CAPTURE, message_erreur_liaison() (+6 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.12
Nodes (8): definition(), definition(), definition(), definition(), definition(), definition(), definition(), NodeKindDef

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.15
Nodes (10): est_kind_port(), exposer_et_masquer_un_parametre_s_annulent(), Graph, grouper_puis_degrouper_rend_le_graphe_identique(), renommer_un_port_renomme_ses_liens_et_changer_son_type_est_verifie(), un_composant_exporte_puis_importe_est_une_copie_independante(), Node, NodeId (+2 more)

### Community 54 - "Incoming"
Cohesion: 0.12
Nodes (27): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+19 more)

### Community 55 - "Params"
Cohesion: 0.10
Nodes (11): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, EtatCanal (+3 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.07
Nodes (30): ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), EXTENSION, FichierComposant, FORMAT_FICHIER (+22 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.12
Nodes (25): appliquer_commandes(), CommandeMcp, AjouterNoeud, Delier, DelierModulation, DeplacerNoeud, LierModulation, ReglerParametre (+17 more)

### Community 58 - "Projekt v3"
Cohesion: 0.17
Nodes (11): Compiler, Composants (sous-graphes), Exemples, Organisation, Projekt v3, Serveur MCP, Sorties, Tests (+3 more)

### Community 59 - "presse_papiers.rs"
Cohesion: 0.21
Nodes (16): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+8 more)

### Community 60 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

### Community 61 - "sync.rs"
Cohesion: 0.07
Nodes (46): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+38 more)

### Community 62 - "projekt-link/build-windows.sh"
Cohesion: 0.50
Nodes (3): CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, build-windows.sh script

### Community 63 - "scripts/build-windows.sh"
Cohesion: 0.22
Nodes (8): BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, FFMPEG_DIR, PKG_CONFIG_ALLOW_CROSS, PKG_CONFIG_PATH, PKG_CONFIG_SYSROOT_DIR, build-windows.sh script

### Community 65 - "projekt-engine"
Cohesion: 0.53
Nodes (6): projekt-app, projekt-audio, projekt-engine, projekt-graph, projekt-mcp, projekt-video

### Community 69 - "Partage"
Cohesion: 0.16
Nodes (10): EntreeAudio, executer(), flux_cpal(), Instantane, ouvrir(), ouvrir_pulse(), ouvrir_sortie_systeme(), Partage (+2 more)

### Community 70 - "server.rs"
Cohesion: 0.14
Nodes (11): handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages(), reponse_status_au_master() (+3 more)

### Community 71 - "projekt-mcp/src/lib.rs"
Cohesion: 0.10
Nodes (19): canal(), ErreurNoeud, Message, Pont, RapportErreurs, Requete, Ableton, Annuler (+11 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.13
Nodes (16): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), etat_ableton(), hote(), HoteMcp, la_valeur_d_un_parametre_passe_par_history(), lancer(), Mcp (+8 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "lecteur.rs"
Cohesion: 0.14
Nodes (16): CAPACITE_FILE, Commande, Chercher, Envoi, Arret, Interrompu, Ok, envoyer() (+8 more)

### Community 78 - "pulse.rs"
Cohesion: 0.12
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 79 - "crate"
Cohesion: 0.12
Nodes (14): CONTINUS, DELAI_NOUVEL_ESSAI, amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), assert_proche(), canal(), signature_6_8_et_retour_a_zero() (+6 more)

### Community 80 - "afficher"
Cohesion: 0.09
Nodes (27): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+19 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 84 - ".traiter"
Cohesion: 0.24
Nodes (5): chemin_relatif_valide(), Effet, PleinEcran, le_statut_renvoie_scene_capture_export_et_message(), Pilotage

### Community 85 - "groupe"
Cohesion: 0.16
Nodes (8): disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture, TextureStockage, Uniforme

### Community 86 - "bibliotheque.rs"
Cohesion: 0.44
Nodes (7): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte()

### Community 87 - "Lecteur"
Cohesion: 0.16
Nodes (3): StreamInfo, Lecteur, VideoFrame

### Community 88 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 90 - ".enregistrer"
Cohesion: 0.33
Nodes (4): Dialogue, Remplacement, Nouveau, Ouvrir

### Community 92 - "app.rs"
Cohesion: 0.17
Nodes (10): AUTOSAVE, choix_ecran(), choix_peripherique(), DialogueComposant, FenetreSortie, lancer(), RACCOURCIS, RESOLUTIONS (+2 more)

### Community 93 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 94 - "launch.rs"
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 95 - "Image"
Cohesion: 0.22
Nodes (5): resoudre_chemin(), Chargee, Dessin, empreinte(), Image

### Community 96 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 97 - "operateurs/canaux_lissage.rs"
Cohesion: 0.57
Nodes (5): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), passe_bas_premier_ordre()

### Community 98 - "Params<'a>"
Cohesion: 0.20
Nodes (3): ajuster(), l_image_est_ajustee_sans_deformation(), Params<'a>

### Community 99 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

### Community 100 - "HoteMemoire"
Cohesion: 0.10
Nodes (8): annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, EtatGraphe, ResultatHistorique, HoteMemoire, HoteSansAbleton

### Community 102 - "rendre"
Cohesion: 0.47
Nodes (7): l_exemple_retroaction_montre_des_trainees(), la_demo_se_rend_sans_fenetre(), rendre(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis()

### Community 103 - "serveur.rs"
Cohesion: 0.13
Nodes (8): HOTES_AUTORISES, les_hotes_et_origines_etrangers_sont_refuses(), ORIGINES_AUTORISEES, PORT_DEFAUT, port_depuis(), port_par_defaut(), ServeurMcp, VARIABLE_PORT

### Community 104 - "Serveur MCP de Projekt (v3)"
Cohesion: 0.13
Nodes (14): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Configuration de Claude Code, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`), Lancement, Modifications et annulation (+6 more)

### Community 105 - "rendu3d.rs"
Cohesion: 0.22
Nodes (9): Camera, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran(), multiplier(), normaliser(), produit_scalaire(), produit_vectoriel(), SHADER (+1 more)

### Community 106 - "ConfigRendu3d"
Cohesion: 0.13
Nodes (6): nettoyer_erreur(), Cible3d, ConfigRendu3d, Dessin, PipelineRendu3d, un_triangle_est_rendu_avec_profondeur_et_camera_perspective()

### Community 107 - "NoeudCanaux"
Cohesion: 0.39
Nodes (4): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux()

### Community 108 - "operateurs/ableton_transport.rs"
Cohesion: 0.50
Nodes (8): assert_proche(), canal(), CANAUX, nouvel_etat_recalcule_a_temps_identique(), sans_etat_ableton_valeurs_neutres(), transport_a_l_arret_sans_extrapolation(), transport_simule_avec_phases_et_pulse(), msg_transport()

### Community 109 - "TextureNoeud"
Cohesion: 0.15
Nodes (10): FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TextureHistorique, creer_texture(), EtatNoeud, texture_de(), TextureNoeud, FormatTexture (+2 more)

### Community 110 - "FrameFormat"
Cohesion: 0.25
Nodes (5): compacter(), DecoderOptions, FrameFormat, Nv12, Rgba

### Community 112 - "History"
Cohesion: 0.14
Nodes (10): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), History, Origin (+2 more)

### Community 113 - "operateurs/texture_shader.rs"
Cohesion: 0.09
Nodes (11): ADAPTATEUR_EFFET, ENTREES, PREAMBULE_SHADER, Shader, source_shader(), utilise_le_temps(), entete(), OperateurPleinEcran<T> (+3 more)

### Community 114 - "CommentId"
Cohesion: 0.22
Nodes (8): Commentaire, CommentId, GenreCommentaire, Cadre, Note, cadre(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses()

### Community 115 - "decode_message"
Cohesion: 0.31
Nodes (11): Arg, B, D, F, H, I, S, decode_message() (+3 more)

### Community 124 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 126 - "TypeLiaison"
Cohesion: 0.25
Nodes (7): TypeLiaison, Echantillonneur, Stockage, Texture, TextureFiltrable, TextureStockage, Uniforme

### Community 130 - "EngineError"
Cohesion: 0.14
Nodes (12): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND, EngineError, Adaptateur, Graphe (+4 more)

### Community 132 - "Source"
Cohesion: 0.38
Nodes (7): est_moniteur(), Source, source_de(), Entree, EntreeDefaut, Moniteur, SortieSysteme

### Community 136 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

### Community 138 - "registry.rs"
Cohesion: 0.22
Nodes (4): CadrageEntree, EnregistrementNoeud, definir_noeud!, PortDef

### Community 139 - "operateurs/texture_retroaction.rs"
Cohesion: 0.53
Nodes (5): couleur(), FRAGMENT, la_chaine_classique_produit_des_trainees(), sans_cible_l_image_n_vaut_l_entree_de_n_moins_1(), une_cible_inconnue_se_comporte_comme_sans_cible()

### Community 140 - "Contours"
Cohesion: 0.33
Nodes (3): Contours, .ENTREES, .FRAGMENT

### Community 142 - "Mix"
Cohesion: 0.40
Nodes (3): Mix, .ENTREES, .FRAGMENT

### Community 147 - "Niveaux"
Cohesion: 0.40
Nodes (3): Niveaux, .ENTREES, .FRAGMENT

### Community 148 - "Transformation"
Cohesion: 0.40
Nodes (3): Transformation, .ENTREES, .FRAGMENT

## Knowledge Gaps
- **464 isolated node(s):** `projekt-v3`, `AUTOSAVE`, `Editeur`, `Visionneuse`, `Nouveau` (+459 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 782 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **53 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `moteur`, `Vue`, `EngineError`, `repondre`, `Contexte`, `projekt-graph/src/tests.rs`, `operateurs/texture_retroaction.rs`, `Engine`, `graph.rs`, `GraphError`, `Contexte<'a>`, `ParamValue`, `operateurs/texture_video.rs`, `Command`, `Act`, `App`, `Incoming`, `src/composant.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `projekt-mcp/src/lib.rs`, `src/mcp.rs`, `crate`, `afficher`, `Apercus`, `bibliotheque.rs`, `.signaler`, `app.rs`, `operateurs/canaux_maths.rs`, `operateurs/canaux_declencheur.rs`, `operateurs/canaux_lissage.rs`, `HoteMemoire`, `NoeudCanaux`, `operateurs/ableton_transport.rs`, `TextureNoeud`, `History`, `CommentId`, `operateurs/texture_flou.rs`?**
  _High betweenness centrality (0.181) - this node is a cross-community bridge._
- **Are the 75 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 75 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `AUTOSAVE`, `Editeur` to the rest of the system?**
  _464 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `moteur` be split into smaller, more focused modules?**
  _Cohesion score 0.11475409836065574 - nodes in this community are weakly interconnected._
- **Why does `Contexte` connect `Contexte` to `Operateur`, `state.rs`, `Uniformes`, `Bruit`, `Phase`, `Contours`, `PipelinePleinEcran`, `TextureNoeud`, `Mix`, `operateurs/texture_shader.rs`, `Video`, `Niveaux`, `Transformation`, `NodeId`, `Contexte<'a>`, `Params`, `AnalyseAudio`, `Image`?**
  _High betweenness centrality (0.057) - this node is a cross-community bridge._
- **Are the 70 inferred relationships involving `ajouter()` (e.g. with `huit_macros_du_slot_choisi()` and `sans_etat_ableton_valeurs_neutres()`) actually correct?**
  _`ajouter()` has 70 INFERRED edges - model-reasoned connections that need verification._
- **Should `Vue` be split into smaller, more focused modules?**
  _Cohesion score 0.0726775956284153 - nodes in this community are weakly interconnected._
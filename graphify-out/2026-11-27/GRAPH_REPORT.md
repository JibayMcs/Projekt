# Graph Report - modes-d-apercu-et-pause-de-l-animation  (2026-11-27)

## Corpus Check
- 204 files · ~300,007 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 28 file(s) not represented in the graph (top: .essai 13, .projekt 7, (none) 4)

## Summary
- 3154 nodes · 7349 edges · 180 communities (132 shown, 48 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 439 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `3485b325`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- operateurs/canaux_maths.rs
- courbes.rs
- app.rs
- StatusShared
- tests/outils.rs
- Uniformes
- Operateur
- osc.rs
- cli.rs
- projet.rs
- projekt-graph/src/tests.rs
- param
- emitter.rs
- plein_ecran.rs
- Projekt Link - protocole Ableton (ou tout DAW) vers Projekt
- Engine
- graph.rs
- resolution.rs
- decoder.rs
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- VideoDecoder
- noeuds/texture_particules.rs
- operateurs/texture_datamosh.rs
- operateurs/texture_glsl.rs
- pulse.rs
- HwBackend
- ProjektLinkMaster
- serveur.rs
- src/outils.rs
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkNotes
- ProjektLinkFx
- TextureNoeud
- Video
- state.rs
- projekt-video-probe.rs
- projekt-app/src/master.rs
- 2. L'opérateur (projekt-engine)
- plugins/projekt-link/src/lib.rs
- Act
- Emitter
- master_ui.rs
- analyse.rs
- AudioIOLayout
- vue.rs
- theme.rs
- NodeKindDef
- App
- Projekt v3 sous Windows
- NodeId
- time
- Params
- src/composant.rs
- CommandeMcp
- Projekt v3
- presse_papiers.rs
- formats.rs
- sync.rs
- projekt-link/build-windows.sh
- scripts/build-windows.sh
- projekt-engine
- ffmpeg-dev.sh
- video-probe.sh
- Contexte
- modes_apercu.rs
- repondre
- src/mcp.rs
- projekt-link-core
- check-rust.sh
- test-plugin.sh
- Lecteur
- Ring<T>
- tests/mcp.rs
- apercus.rs
- Command
- rendu3d.rs
- TypeLiaison
- projekt-link/src/master.rs
- Vue
- server.rs
- operateurs/texture_video.rs
- ajouter_parametres_camera
- Etat
- Projekt Link (plugin VST3)
- operateurs/texture_shader.rs
- afficher
- service.rs
- super
- launch.rs
- LecteurAudio
- NoeudCanaux
- LecteurFichier
- Partage
- queue.rs
- projekt-mcp/src/lib.rs
- ParamValue
- ecrans.rs
- operateurs/canaux_declencheur.rs
- Serveur MCP de Projekt (v3)
- recherche.rs
- operateurs/texture_flou.rs
- operateurs/audio_lecteur.rs
- essai-gui.sh
- moteur
- .mcp.json
- operateurs/texture_image.rs
- Ui
- path
- projekt-video/src/lib.rs
- History
- Flou
- ouvrir
- projekt-link-sim.rs
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- essai.rs
- crate
- projekt-audio/src/lecteur.rs
- HoteMcp
- noeud.py
- lier
- Banc
- Médias des exemples v3
- liaison.rs
- Onglet
- Params<'a>
- operateur.rs
- projekt-engine/src/lib.rs
- noeuds/audio_analyse.rs
- noeuds/sortie_ecran.rs
- PortType
- Bruit
- decode_message
- .show_graph_menu
- rendre
- soleil_rend_avec_la_video
- Instantane
- Deplacement
- Niveaux
- AnalyseAudio
- Source
- operateurs/texture_composite.rs
- Lecteur audio (`audio.lecteur`)
- Version 2 : pilotage, capture et export du clip
- Contours
- noeuds/texture_degrade.rs
- noeuds/canaux_horloge.rs
- noeuds/texture_glsl.rs
- Bruit
- noeuds/texture_masque.rs
- Seuil
- gpu.rs
- Commande
- Transformation
- ModeResolution
- construire
- noeuds/texture_recadrage.rs
- noeuds/texture_video.rs
- Particules
- apercu_de_composant
- noeuds/composant.rs
- noeuds/texture_bruit.rs
- noeuds/ableton_presence.rs
- noeuds/canaux_bruit.rs
- noeuds/texture_couleur.rs
- noeuds/texture_composite.rs
- noeuds/texture_datamosh.rs
- noeuds/texture_image.rs
- noeuds/texture_incrustation_couleur.rs
- noeuds/texture_mix.rs
- noeuds/texture_retroaction.rs
- noeuds/valeur_lfo.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 268 edges
2. `moteur()` - 119 edges
3. `param()` - 100 edges
4. `ajouter()` - 98 edges
5. `App` - 97 edges
6. `Engine` - 77 edges
7. `History` - 73 edges
8. `GraphError` - 72 edges
9. `Command` - 71 edges
10. `NodeKindDef` - 71 edges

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

## Communities (180 total, 48 thin omitted)

### Community 0 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 1 - "courbes.rs"
Cohesion: 0.18
Nodes (10): bornes(), c(), COULEURS, dessiner(), FENETRE, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures(), LEGENDE_MAX (+2 more)

### Community 2 - "app.rs"
Cohesion: 0.11
Nodes (21): ajuster(), AUTOSAVE, champs_numeriques(), choix_ecran(), choix_peripherique(), diagnostic(), DialogueComposant, FenetreSortie (+13 more)

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.16
Nodes (26): appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), create_shader_glsl(), create_shader_wgsl_valide_et_invalide(), describe_capabilities_vient_du_registre(), est_erreur(), get_ableton_disponible_ou_non() (+18 more)

### Community 5 - "Uniformes"
Cohesion: 0.05
Nodes (24): Composite, .ENTREES, .FRAGMENT, DecalageChromatique, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT (+16 more)

### Community 6 - "Operateur"
Cohesion: 0.05
Nodes (21): Operateur, Resultat, Canaux, Image, Inchange, Relais, Valeur, Transport (+13 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (26): audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control(), encode_event() (+18 more)

### Community 8 - "cli.rs"
Cohesion: 0.16
Nodes (13): AIDE, analyser(), BPM_SNAPSHOT, DELAI_PREMIERE_IMAGE, IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), lancer() (+5 more)

### Community 9 - "projet.rs"
Cohesion: 0.12
Nodes (23): annuler_jusqu_a_l_etat_enregistre_rend_non_modifie(), Configuration, ctrl_s_et_save_project_ecrivent_le_fichier_ouvert(), DEMO, deux_chargements_de_scene_gardent_le_projet_principal(), dossier_temp(), ecrire(), enregistrer_document() (+15 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.11
Nodes (28): add(), aller_retour(), c(), cadre(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses() (+20 more)

### Community 11 - "param"
Cohesion: 0.12
Nodes (36): degrade(), directionnel_separe_rouge_et_bleu(), radial_laisse_une_couleur_uniforme_inchangee(), glsl_invalide_garde_la_derniere_image_valide(), glsl_valide_rend_une_image(), image(), inverser_echange_la_selection(), luminance_entre_les_bornes_reste_opaque() (+28 more)

### Community 12 - "emitter.rs"
Cohesion: 0.17
Nodes (19): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+11 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.15
Nodes (4): plein_ecran!, OperateurPleinEcran, passe(), PipelinePleinEcran

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.07
Nodes (11): creer_headless(), Engine, EngineError, Adaptateur, Graphe, Lecture, PasDeTexture, Peripherique (+3 more)

### Community 16 - "graph.rs"
Cohesion: 0.07
Nodes (20): Edition, EtatCommentaires, Ableton, .SCENES_MAX, check_pos(), Batch, Commentaire, CommentId (+12 more)

### Community 17 - "resolution.rs"
Cohesion: 0.11
Nodes (13): MODEL_VERSION, definition(), CadrageEntree, EnregistrementNoeud, definir_noeud!, COTE_MAX, PARAM_FORMAT, PARAM_HAUTEUR (+5 more)

### Community 18 - "decoder.rs"
Cohesion: 0.13
Nodes (11): champ_mouvement(), choisir_format(), compacter(), empaqueter_natif(), init_ffmpeg(), matrice_de(), Natif, nv12_depuis_yuv420() (+3 more)

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (11): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts, POLL (+3 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.19
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 23 - "VideoDecoder"
Cohesion: 0.13
Nodes (11): codec_supporte(), creer_peripherique(), DecoderOptions, err(), hw_params(), VideoDecoder, VideoError, AcceleraterInconnu (+3 more)

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.15
Nodes (16): avec_figer_a_un_et_un_mouvement_constant_l_image_accumulee_se_deplace(), Champ, COPIE, Datamosh, encoder_estimation(), ESTIMATION, l_estimation_gpu_retrouve_une_translation_connue(), lire_rgba16f() (+8 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.13
Nodes (11): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+3 more)

### Community 27 - "pulse.rs"
Cohesion: 0.13
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 28 - "HwBackend"
Cohesion: 0.16
Nodes (9): accelerateur(), nom_accelerateur(), ordre_auto(), HwBackend, Aucun, Auto, Cuda, D3d11va (+1 more)

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "serveur.rs"
Cohesion: 0.09
Nodes (16): lancer(), lancer_avec_reveil(), Mcp, canal(), Message, Pont, demarrer(), demarrer_avec_reveil() (+8 more)

### Community 31 - "src/outils.rs"
Cohesion: 0.13
Nodes (17): ArrangeNodesParams, CanauxParams, CreateShaderParams, DELAI_REPONSE, EnregistrerParams, HistoriqueParams, inattendu(), json_erreur() (+9 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.09
Nodes (21): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Cadences UHD mesurées, Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Formats pris en charge (+13 more)

### Community 33 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .VST3_SUBCATEGORIES, .VST3_SUBCATEGORIES, ProjektLinkNotes, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR (+3 more)

### Community 34 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+3 more)

### Community 35 - "TextureNoeud"
Cohesion: 0.12
Nodes (10): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique, TextureNoeud, FORMAT_CHAMP, FormatTexture (+2 more)

### Community 36 - "Video"
Cohesion: 0.17
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

### Community 37 - "state.rs"
Cohesion: 0.08
Nodes (22): Attack, beat_bar_pulse(), decay(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), frac(), HeldNote (+14 more)

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "projekt-app/src/master.rs"
Cohesion: 0.09
Nodes (20): chemin_relatif_valide(), dossier(), Effet, PleinEcran, Scene, l_indicateur_montre_le_tempo_les_slots_et_les_notes(), la_scene_vient_de_la_table_relative_au_projet(), le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet() (+12 more)

### Community 40 - "2. L'opérateur (projekt-engine)"
Cohesion: 0.12
Nodes (15): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Annexe : le nœud Particules (`texture.particules`), Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Compute et 3D : passes avancées (+7 more)

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.09
Nodes (23): main(), AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black, Capture, Export (+15 more)

### Community 43 - "Act"
Cohesion: 0.07
Nodes (33): Act, Aide, AjouterCommentaire, Annuler, BasculerPause, BasculerSortie, Cadrer, ChoisirEcran (+25 more)

### Community 44 - "Emitter"
Cohesion: 0.18
Nodes (9): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, Emitter, setup_master(), to_i16() (+1 more)

### Community 45 - "master_ui.rs"
Cohesion: 0.18
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 46 - "analyse.rs"
Cohesion: 0.12
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 48 - "vue.rs"
Cohesion: 0.15
Nodes (13): AnimationVue, borner(), des_crans_successifs_s_additionnent_et_le_zoom_reste_borne(), la_premiere_vue_est_acceptee_telle_quelle(), le_glisser_n_est_pas_retarde(), style_editeur(), un_cadrage_impose_est_anime_vers_la_cible_bornee(), un_zoom_a_la_molette_est_anime_et_garde_le_point_sous_le_curseur() (+5 more)

### Community 49 - "theme.rs"
Cohesion: 0.10
Nodes (26): ACCENT, appliquer(), AVERTISSEMENT, BORD, BORD_NOEUD, CATEGORIES, couleur_categorie(), couleur_port() (+18 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.04
Nodes (22): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+14 more)

### Community 51 - "App"
Cohesion: 0.12
Nodes (6): App, Dialogue, g_ajout(), Remplacement, Nouveau, Ouvrir

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.13
Nodes (12): EtatNoeud, texture_de(), est_kind_port(), Graph, ParamExpose, un_composant_exporte_puis_importe_est_une_copie_independante(), Link, Node (+4 more)

### Community 54 - "time"
Cohesion: 0.09
Nodes (36): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+28 more)

### Community 55 - "Params"
Cohesion: 0.08
Nodes (19): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, avancer() (+11 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.10
Nodes (26): ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), exposer_et_masquer_un_parametre_s_annulent(), EXTENSION, FichierComposant (+18 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.08
Nodes (34): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3 (+26 more)

### Community 58 - "Projekt v3"
Cohesion: 0.15
Nodes (12): Compiler, Composants (sous-graphes), Dépendances système (Linux), Exemples, Organisation, Projekt v3, Serveur MCP, Sorties (+4 more)

### Community 59 - "presse_papiers.rs"
Cohesion: 0.21
Nodes (16): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+8 more)

### Community 60 - "formats.rs"
Cohesion: 0.36
Nodes (16): demarrage_decale_et_cadences_courantes(), dossier(), ecart_moyen(), echantillons(), ffmpeg(), hevc_10_bits_4k_avec_acceleration_materielle(), hevc_10_bits_4k_en_logiciel_est_identique_a_ffmpeg(), la_boucle_ne_demande_aucun_saut() (+8 more)

### Community 61 - "sync.rs"
Cohesion: 0.10
Nodes (33): ajout(), appliquer(), appliquer_deplacements(), boite_noeuds(), commande_delier(), commande_deplacer_cadre(), commande_encadrer(), commande_relier() (+25 more)

### Community 62 - "projekt-link/build-windows.sh"
Cohesion: 0.50
Nodes (3): CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, build-windows.sh script

### Community 63 - "scripts/build-windows.sh"
Cohesion: 0.22
Nodes (8): BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, FFMPEG_DIR, PKG_CONFIG_ALLOW_CROSS, PKG_CONFIG_PATH, PKG_CONFIG_SYSROOT_DIR, build-windows.sh script

### Community 65 - "projekt-engine"
Cohesion: 0.53
Nodes (6): projekt-app, projekt-audio, projekt-engine, projekt-graph, projekt-mcp, projekt-video

### Community 69 - "Contexte"
Cohesion: 0.15
Nodes (9): Contexte, camera(), CHAMPS, EN_TETE, grille(), LIAISONS, PleinEcran, .ENTREES (+1 more)

### Community 70 - "modes_apercu.rs"
Cohesion: 0.10
Nodes (19): Besoins, Donnees, ensemble(), fige_ne_garde_que_les_sorties(), Horloge, id(), l_horloge_ne_compte_pas_la_pause(), ModeApercu (+11 more)

### Community 71 - "repondre"
Cohesion: 0.16
Nodes (12): Hote, repondre(), Reponse, Ableton, Appliquer, Canaux, Chemin, Erreurs (+4 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.17
Nodes (22): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), dossier_mcp(), EXTENSION_PROJET, hote(), la_valeur_d_un_parametre_passe_par_history(), meme_fichier(), open_project_refuse_un_fichier_qui_n_est_pas_un_projekt() (+14 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "Lecteur"
Cohesion: 0.09
Nodes (19): StreamInfo, CAPACITE_FILE, Commande, Chercher, DEPART_DECALE, Envoi, Arret, Interrompu (+11 more)

### Community 78 - "tests/mcp.rs"
Cohesion: 0.15
Nodes (3): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario()

### Community 79 - "apercus.rs"
Cohesion: 0.10
Nodes (11): Apercus, ECHANTILLONS_MAX, FORMAT_MINIATURE, hors_de_vue(), LARGEUR_MIN, largeur_miniature(), les_miniatures_hors_de_vue_sont_a_liberer(), Miniature (+3 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (37): Applied, Command, AddComment, AddNode, BindParam, Connect, Disconnect, ExposeParam (+29 more)

### Community 81 - "rendu3d.rs"
Cohesion: 0.09
Nodes (15): tampon(), Camera, ConfigRendu3d, Dessin, DispositionSommets, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran(), multiplier() (+7 more)

### Community 82 - "TypeLiaison"
Cohesion: 0.07
Nodes (18): PipelineCompute, un_compute_ecrit_une_texture_puis_un_autre_la_relit(), disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture (+10 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 85 - "server.rs"
Cohesion: 0.14
Nodes (10): handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages(), Shared (+2 more)

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.16
Nodes (24): ATTENTE_CALE, CONVERSION, dossier(), ecart_par_blocs(), ffmpeg_ok(), FRAGMENT, FRAGMENT_16, H264_8 (+16 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.32
Nodes (4): ajouter_parametres_camera(), definition(), definition(), definition()

### Community 88 - "Etat"
Cohesion: 0.11
Nodes (10): Piste, construire(), echantillon(), Etat, nom_de(), normaliser(), ouvrir_flux(), remplir() (+2 more)

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 90 - "operateurs/texture_shader.rs"
Cohesion: 0.12
Nodes (8): ADAPTATEUR_EFFET, ENTREES, PREAMBULE_SHADER, Shader, source_shader(), utilise_le_temps(), entete(), OperateurPleinEcran<T>

### Community 91 - "afficher"
Cohesion: 0.16
Nodes (13): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+5 more)

### Community 92 - "service.rs"
Cohesion: 0.16
Nodes (13): actualiser_peripheriques(), BLOCS_EN_ATTENTE, CACHE_PERIPHERIQUES, CachePeripheriques, composer_liste(), DELAI_PERIPHERIQUES, liste_commence_par_la_sortie_systeme_sans_doublon(), moniteurs() (+5 more)

### Community 93 - "super"
Cohesion: 0.05
Nodes (39): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), DELAI (+31 more)

### Community 94 - "launch.rs"
Cohesion: 0.22
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 95 - "LecteurAudio"
Cohesion: 0.14
Nodes (6): resoudre_chemin(), LecteurAudio, Chargee, Dessin, empreinte(), Image

### Community 96 - "NoeudCanaux"
Cohesion: 0.39
Nodes (4): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux()

### Community 97 - "LecteurFichier"
Cohesion: 0.15
Nodes (7): analyse_suit_le_son_et_retombe_en_pause(), attaques_aux_temps_d_une_piste_a_120_bpm(), clics(), horloge_interne_avance_boucle_et_s_arrete(), instants_attaques(), LecteurFichier, sortie_introuvable_garde_l_horloge_interne()

### Community 98 - "Partage"
Cohesion: 0.28
Nodes (4): EntreeAudio, executer(), Partage, peripherique_inconnu_signale_une_erreur_et_rend_zeros()

### Community 99 - "queue.rs"
Cohesion: 0.24
Nodes (7): channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T>, Ring

### Community 100 - "projekt-mcp/src/lib.rs"
Cohesion: 0.09
Nodes (18): DemandeApercu, ErreurNoeud, EtatApercu, RapportErreurs, Requete, Ableton, Annuler, Appliquer (+10 more)

### Community 101 - "ParamValue"
Cohesion: 0.13
Nodes (11): parametre_type(), parametres_communs(), ParamDef, ParamValue, Bool, Couleur, Float, Int (+3 more)

### Community 102 - "ecrans.rs"
Cohesion: 0.21
Nodes (12): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+4 more)

### Community 103 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 104 - "Serveur MCP de Projekt (v3)"
Cohesion: 0.13
Nodes (14): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Configuration de Claude Code, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`), Lancement, Modifications et annulation (+6 more)

### Community 105 - "recherche.rs"
Cohesion: 0.17
Nodes (15): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+7 more)

### Community 106 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 107 - "operateurs/audio_lecteur.rs"
Cohesion: 0.16
Nodes (10): CONTINUS, DELAI_NOUVEL_ESSAI, sans_peripherique_l_erreur_est_signalee_et_reessayee(), attendre(), canal(), CANAUX_TRANSPORT, DELAI_NOUVEL_ESSAI, fichier() (+2 more)

### Community 108 - "essai-gui.sh"
Cohesion: 0.41
Nodes (11): capturer(), cran(), echec(), echo_etape(), jouer(), journal(), localiser(), essai-gui.sh script (+3 more)

### Community 109 - "moteur"
Cohesion: 0.20
Nodes (17): avec_figer_a_zero_la_sortie_est_l_entree(), montage(), reinitialiser_reinjecte_l_image_cle(), sans_entree_mouvement_le_noeud_estime_le_mouvement_et_fonctionne(), COMMUN, emission_depuis_une_texture_blanche_remplit(), emission_depuis_une_texture_noire_n_emet_rien(), l_etat_persiste_d_une_image_a_l_autre() (+9 more)

### Community 112 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 113 - "Ui"
Cohesion: 0.19
Nodes (7): bandeau_erreur(), cadre_apercu(), etiquette_port(), info_port(), MINIATURE, pastille_modulation(), texte_fixe()

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.10
Nodes (13): bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), FrameFormat, Nv12, Rgba, Yuv16 (+5 more)

### Community 117 - "History"
Cohesion: 0.27
Nodes (7): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), History

### Community 119 - "ouvrir"
Cohesion: 0.46
Nodes (5): flux_cpal(), nom_du_peripherique(), ouvrir(), ouvrir_pulse(), ouvrir_sortie_systeme()

### Community 121 - "Banc d'essai visuel de l'éditeur"
Cohesion: 0.11
Nodes (18): Aides d'essai de l'application, Aperçus, Apparence de l'éditeur (palette, catégories, ports), Banc d'essai visuel de l'éditeur, Captures, Format du scénario, Limites, Mesure du coût par image (+10 more)

### Community 122 - "Nœud Datamosh"
Cohesion: 0.29
Nodes (6): Nœud Datamosh, Paramètres (tous modulables), Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "essai.rs"
Cohesion: 0.15
Nodes (8): ecrire_atomique(), ecrit_les_titres_sans_reecrire_un_contenu_identique(), Positions, Profil, rect_json(), VARIABLE_ACTIVATION, VARIABLE_POSITIONS, VARIABLE_PROFIL

### Community 124 - "crate"
Cohesion: 0.09
Nodes (23): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), assert_proche(), canal() (+15 more)

### Community 125 - "projekt-audio/src/lecteur.rs"
Cohesion: 0.17
Nodes (10): decoder(), CLICS_120, flac_et_ogg_generes_par_ffmpeg_sont_decodes(), generer(), mp3_genere_par_ffmpeg(), SR, transport(), transport_beats_phases_et_pulse() (+2 more)

### Community 126 - "HoteMcp"
Cohesion: 0.08
Nodes (12): etat_ableton(), HoteMcp, sortie_par_defaut(), annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, EtatGraphe (+4 more)

### Community 128 - "lier"
Cohesion: 0.18
Nodes (17): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), passe_bas_premier_ordre(), bord_detecte_et_fond_ailleurs(), bord_vertical(), lignes_de_niveau_couvrent_une_partie_de_l_image() (+9 more)

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "liaison.rs"
Cohesion: 0.31
Nodes (6): est_liable(), ligne(), resume(), source_canal(), sources(), texte_valeur()

### Community 132 - "Onglet"
Cohesion: 0.67
Nodes (3): Onglet, Editeur, Visionneuse

### Community 134 - "operateur.rs"
Cohesion: 0.15
Nodes (7): creer_par_defaut(), Entree, fabrique(), FabriqueOperateur, fabriques(), operateur!, Ressources

### Community 135 - "projekt-engine/src/lib.rs"
Cohesion: 0.19
Nodes (6): creer_texture(), EvalReport, usages_noeud(), valeur_liee(), format_wgpu(), chaque_format_de_noeud_a_les_usages_que_wgpu_accepte()

### Community 138 - "PortType"
Cohesion: 0.15
Nodes (8): nom_type(), TYPES, PortDef, PortType, Canaux, Geometrie, Texture, Valeur

### Community 140 - "decode_message"
Cohesion: 0.27
Nodes (12): reponse_status_au_master(), Arg, B, D, F, H, I, S (+4 more)

### Community 142 - "rendre"
Cohesion: 0.40
Nodes (8): l_exemple_retroaction_montre_des_trainees(), la_demo_se_rend_sans_fenetre(), rendre(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis(), un_snapshot_de_video_rend_la_video()

### Community 143 - "soleil_rend_avec_la_video"
Cohesion: 0.33
Nodes (8): dossier_soleil(), erreurs_soleil(), luminance_moyenne(), mesure_de_cadence_soleil_1080p(), rendre_soleil(), soleil_genere(), soleil_rend_avec_la_video(), soleil_sans_video_rend_le_repli()

### Community 145 - "Deplacement"
Cohesion: 0.40
Nodes (3): Deplacement, .ENTREES, .FRAGMENT

### Community 146 - "Niveaux"
Cohesion: 0.40
Nodes (3): Niveaux, .ENTREES, .FRAGMENT

### Community 148 - "Source"
Cohesion: 0.38
Nodes (7): est_moniteur(), Source, source_de(), Entree, EntreeDefaut, Moniteur, SortieSysteme

### Community 149 - "operateurs/texture_composite.rs"
Cohesion: 0.38
Nodes (6): chaque_mode_donne_la_couleur_attendue(), DESSOUS, DESSUS, l_opacite_melange_le_dessus(), octet(), reference()

### Community 150 - "Lecteur audio (`audio.lecteur`)"
Cohesion: 0.29
Nodes (6): Canaux, Commandes (interface, MCP), Lecteur audio (`audio.lecteur`), Paramètres, Sans carte son, Tests

### Community 151 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

### Community 152 - "Contours"
Cohesion: 0.33
Nodes (3): Contours, .ENTREES, .FRAGMENT

### Community 156 - "Bruit"
Cohesion: 0.40
Nodes (3): Bruit, valeur_au_point(), bruit()

### Community 158 - "Seuil"
Cohesion: 0.40
Nodes (3): Seuil, .ENTREES, .FRAGMENT

### Community 160 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

### Community 161 - "Transformation"
Cohesion: 0.40
Nodes (3): Transformation, .ENTREES, .FRAGMENT

### Community 162 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

## Knowledge Gaps
- **563 isolated node(s):** `projekt-v3`, `LARGEUR_MIN`, `ECHANTILLONS_MAX`, `SHADER`, `Reduction` (+558 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 954 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **48 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `lier`, `courbes.rs`, `app.rs`, `liaison.rs`, `operateurs/canaux_maths.rs`, `Operateur`, `projekt-engine/src/lib.rs`, `projekt-graph/src/tests.rs`, `param`, `.show_graph_menu`, `Engine`, `graph.rs`, `GraphError`, `Contexte<'a>`, `operateurs/texture_datamosh.rs`, `apercu_de_composant`, `Act`, `vue.rs`, `App`, `time`, `src/composant.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `Contexte`, `modes_apercu.rs`, `repondre`, `apercus.rs`, `Command`, `Vue`, `operateurs/texture_video.rs`, `afficher`, `super`, `NoeudCanaux`, `projekt-mcp/src/lib.rs`, `ParamValue`, `operateurs/canaux_declencheur.rs`, `recherche.rs`, `operateurs/texture_flou.rs`, `operateurs/audio_lecteur.rs`, `moteur`, `.ui`, `Ui`, `.signaler`, `History`, `essai.rs`, `crate`, `HoteMcp`?**
  _High betweenness centrality (0.200) - this node is a cross-community bridge._
- **Are the 97 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 97 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `LARGEUR_MIN`, `ECHANTILLONS_MAX` to the rest of the system?**
  _563 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.1126984126984127 - nodes in this community are weakly interconnected._
- **Why does `Engine` connect `Engine` to `lier`, `operateurs/canaux_maths.rs`, `app.rs`, `liaison.rs`, `tests/outils.rs`, `operateur.rs`, `projekt-engine/src/lib.rs`, `param`, `soleil_rend_avec_la_video`, `operateurs/texture_datamosh.rs`, `TextureNoeud`, `state.rs`, `vue.rs`, `App`, `NodeId`, `time`, `src/mcp.rs`, `apercus.rs`, `Vue`, `operateurs/texture_video.rs`, `ParamValue`, `operateurs/canaux_declencheur.rs`, `operateurs/audio_lecteur.rs`, `moteur`, `crate`, `HoteMcp`?**
  _High betweenness centrality (0.064) - this node is a cross-community bridge._
- **Are the 82 inferred relationships involving `param()` (e.g. with `filtre_de_note_et_de_slot()` and `montage()`) actually correct?**
  _`param()` has 82 INFERRED edges - model-reasoned connections that need verification._
- **Should `Uniformes` be split into smaller, more focused modules?**
  _Cohesion score 0.05 - nodes in this community are weakly interconnected._
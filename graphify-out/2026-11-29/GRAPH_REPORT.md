# Graph Report - correction-relecture-performance-gpu-3  (2026-11-27)

## Corpus Check
- 243 files · ~492,873 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 41 file(s) not represented in the graph (top: .essai 21, .projekt 11, (none) 4)

## Summary
- 3896 nodes · 9244 edges · 200 communities (155 shown, 45 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 626 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `21918041`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- operateurs/canaux_maths.rs
- LinkSnapshot
- app.rs
- StatusShared
- tests/outils.rs
- Uniformes
- Operateur
- osc.rs
- cli.rs
- projet.rs
- projekt-graph/src/tests.rs
- moteur
- emitter.rs
- plein_ecran.rs
- Projekt Link (plugin VST3)
- NodeId
- graph.rs
- resolution.rs
- decoder.rs
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- VideoDecoder
- mesure_gpu.rs
- operateurs/texture_datamosh.rs
- operateurs/texture_glsl.rs
- pulse.rs
- HwBackend
- CallToolResult
- serveur.rs
- .cuire
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkFx
- Geometrie
- TextureNoeud
- Video
- state.rs
- projekt-video-probe.rs
- projekt-app/src/master.rs
- 2. L'opérateur (projekt-engine)
- plugins/projekt-link/src/lib.rs
- Act
- App
- Maillage
- analyse.rs
- toasts.rs
- vue.rs
- theme.rs
- NodeKindDef
- App
- Projekt v3 sous Windows
- Graph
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
- lier
- apercus.rs
- Command
- Piste
- liaisons.rs
- projekt-link/src/master.rs
- Vue
- server.rs
- operateurs/texture_video.rs
- ajouter_parametres_camera
- Etat
- TypeLiaison
- operateurs/geometrie_import_gltf.rs
- aide.rs
- service.rs
- super
- launch.rs
- LecteurAudio
- HoteMemoire
- LecteurFichier
- Partage
- queue.rs
- Requete
- ParamValue
- Rect
- operateurs/canaux_declencheur.rs
- Outils
- rendu3d.rs
- operateurs/texture_flou.rs
- operateurs/audio_lecteur.rs
- essai-gui.sh
- operateurs/texture_particules.rs
- src/outils.rs
- .mcp.json
- operateurs/texture_image.rs
- .show_input
- .niveau
- path
- projekt-video/src/lib.rs
- History
- Materiau
- geometrie.rs
- Emitter
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- ConfigRendu3d
- crate
- projekt-audio/src/lecteur.rs
- HoteMcp
- noeud.py
- operateurs/canaux_lissage.rs
- operateurs/geometrie_instances.rs
- Médias des exemples v3
- ecrans.rs
- projekt-mcp/src/lib.rs
- Masque
- operateur.rs
- noeuds/texture_glsl.rs
- noeuds/texture_incrustation_couleur.rs
- noeuds/sortie_ecran.rs
- ProjektLinkMaster
- EtatGpu
- decode_message
- catalogue.rs
- Outils
- ProjektLinkNotes
- Instantane
- .vec2
- master_ui.rs
- Demande
- Source
- operateurs/texture_composite.rs
- Lecteur audio (`audio.lecteur`)
- HoteSansAbleton
- SlotSnapshot
- Ui
- performance.rs
- AnalyseAudio
- .appliquer
- AudioIOLayout
- avec_apercu
- gpu.rs
- Commande
- operateurs/texture_retroaction.rs
- noeuds/canaux_lissage.rs
- construire
- ParamKind
- projekt-link-sim.rs
- Interface de Projekt (refonte UI/UX)
- liaison.rs
- Bruit
- Mix
- Retroaction
- headless.rs
- noeuds/texture_couleur.rs
- Seuil
- Flou
- Scène 3D : géométries, matériaux, lumières, caméra, rendu
- registry.rs
- Profil
- ouvrir
- noeuds/audio_analyse.rs
- DemandeCadrage
- ParamDef
- Image
- noeuds/ableton_macros.rs
- noeuds/ableton_presence.rs
- operateurs/canaux_horloge.rs
- Remplacement
- noeuds/ableton_transport.rs
- noeuds/ableton_niveau.rs
- noeuds/canaux_constante.rs
- noeuds/canaux_maths.rs
- noeuds/composant.rs
- noeuds/texture_contours.rs
- noeuds/texture_datamosh.rs
- noeuds/texture_decalage_chromatique.rs
- noeuds/texture_niveaux.rs
- noeuds/texture_recadrage.rs
- noeuds/texture_retroaction.rs
- noeuds/texture_transformation.rs
- noeuds/texture_video.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 310 edges
2. `moteur()` - 153 edges
3. `ajouter()` - 127 edges
4. `param()` - 127 edges
5. `App` - 113 edges
6. `Engine` - 100 edges
7. `NodeKindDef` - 88 edges
8. `Contexte` - 83 edges
9. `History` - 78 edges
10. `lier()` - 76 edges

## Surprising Connections (you probably didn't know these)
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `port_from_env()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/lib.rs
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`
- 3-file cycle: `crates/projekt-engine/src/etat_gpu.rs -> crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/rendu3d.rs -> crates/projekt-engine/src/etat_gpu.rs`

## Communities (200 total, 45 thin omitted)

### Community 0 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 1 - "LinkSnapshot"
Cohesion: 0.15
Nodes (5): decay(), frac(), LinkSnapshot, secs(), TransportSnapshot

### Community 2 - "app.rs"
Cohesion: 0.09
Nodes (26): ajouter_couleur(), AUTOSAVE, champs_numeriques(), choix_ecran(), choix_peripherique(), diagnostic(), DialogueComposant, est_chemin() (+18 more)

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.07
Nodes (45): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), arrange_nodes_range_sans_chevauchement_et_s_annule_en_un_pas(), Banc (+37 more)

### Community 5 - "Uniformes"
Cohesion: 0.04
Nodes (30): Composite, .ENTREES, .FRAGMENT, Contours, .ENTREES, .FRAGMENT, DecalageChromatique, .ENTREES (+22 more)

### Community 6 - "Operateur"
Cohesion: 0.04
Nodes (28): Operateur, Resultat, Canaux, Geometrie, Image, Inchange, Relais, Valeur (+20 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (26): audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control(), encode_event() (+18 more)

### Community 8 - "cli.rs"
Cohesion: 0.12
Nodes (25): AIDE, analyser(), BPM_SNAPSHOT, DELAI_PREMIERE_IMAGE, IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), l_exemple_retroaction_montre_des_trainees() (+17 more)

### Community 9 - "projet.rs"
Cohesion: 0.06
Nodes (31): la_periode_suit_la_cadence(), Limite, I120, I30, I60, Illimitee, Synchro, .TOUTES (+23 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.06
Nodes (46): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+38 more)

### Community 11 - "moteur"
Cohesion: 0.07
Nodes (75): sans_etat_ableton_absent(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), le_cube_a_24_sommets_et_12_triangles(), le_cylindre_a_des_bouchons_par_defaut(), la_fusion_additionne_les_sommets_des_entrees_reliees(), le_noeud_copie_la_geometrie_et_compose_avec_les_instances_d_entree() (+67 more)

### Community 12 - "emitter.rs"
Cohesion: 0.17
Nodes (19): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+11 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.11
Nodes (7): plein_ecran!, OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link (plugin VST3)"
Cohesion: 0.08
Nodes (23): Capture, Côté Projekt, Deux plugins dans le même binaire, Export hors ligne, Identification, Messages, Messages plugin vers Projekt, Messages Projekt vers plugin (+15 more)

### Community 15 - "NodeId"
Cohesion: 0.05
Nodes (26): apercus(), Engine, EngineError, Adaptateur, Graphe, Lecture, PasDeTexture, Peripherique (+18 more)

### Community 16 - "graph.rs"
Cohesion: 0.08
Nodes (16): Ableton, .SCENES_MAX, check_pos(), Commentaire, GenreCommentaire, Cadre, Note, Graph (+8 more)

### Community 17 - "resolution.rs"
Cohesion: 0.10
Nodes (14): MODEL_VERSION, COTE_MAX, ModeResolution, Fixee, Heritee, Projet, PARAM_FORMAT, PARAM_HAUTEUR (+6 more)

### Community 18 - "decoder.rs"
Cohesion: 0.13
Nodes (11): champ_mouvement(), choisir_format(), compacter(), empaqueter_natif(), init_ffmpeg(), matrice_de(), Natif, nv12_depuis_yuv420() (+3 more)

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (10): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, POLL, recv() (+2 more)

### Community 20 - "GraphError"
Cohesion: 0.04
Nodes (42): FichierComposant, remapper_references(), GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent (+34 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.19
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 23 - "VideoDecoder"
Cohesion: 0.13
Nodes (11): codec_supporte(), creer_peripherique(), DecoderOptions, err(), hw_params(), VideoDecoder, VideoError, AcceleraterInconnu (+3 more)

### Community 24 - "mesure_gpu.rs"
Cohesion: 0.09
Nodes (17): ANNEAU, fonctionnalites_mesure(), garder_plus_recente(), ImageMesuree, interpreter(), la_plus_recente_de_chaque_nature_l_emporte(), les_apercus_ont_un_seul_intervalle_sans_noeud(), les_durees_des_noeuds_sont_les_ecarts_entre_marqueurs() (+9 more)

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.11
Nodes (25): APPARIEMENT_ENTETE, banc_estimation_1080p(), Champ, COPIE, COUT, Datamosh, encoder_estimation(), FIN (+17 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.07
Nodes (19): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+11 more)

### Community 27 - "pulse.rs"
Cohesion: 0.13
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 28 - "HwBackend"
Cohesion: 0.16
Nodes (9): accelerateur(), nom_accelerateur(), ordre_auto(), HwBackend, Aucun, Auto, Cuda, D3d11va (+1 more)

### Community 29 - "CallToolResult"
Cohesion: 0.33
Nodes (4): inattendu(), json_erreur(), json_ok(), texte_erreur()

### Community 30 - "serveur.rs"
Cohesion: 0.09
Nodes (16): lancer(), lancer_avec_reveil(), Mcp, canal(), Message, Pont, demarrer(), demarrer_avec_reveil() (+8 more)

### Community 31 - ".cuire"
Cohesion: 0.14
Nodes (14): appliquer3(), cofacteurs(), colonne3(), determinant3(), echelle(), la_matrice_trs_applique_echelle_rotation_puis_position(), matrice_trs(), rotation_x() (+6 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.09
Nodes (21): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Cadences UHD mesurées, Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Formats pris en charge (+13 more)

### Community 33 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+3 more)

### Community 34 - "Geometrie"
Cohesion: 0.26
Nodes (4): fusionner(), Geometrie, Instance, la_fusion_additionne_les_sommets_et_decale_les_indices()

### Community 35 - "TextureNoeud"
Cohesion: 0.11
Nodes (13): FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TextureHistorique, creer_texture(), usages_noeud(), format_wgpu(), TextureNoeud, FORMAT_CHAMP (+5 more)

### Community 36 - "Video"
Cohesion: 0.17
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

### Community 37 - "state.rs"
Cohesion: 0.25
Nodes (13): beat_bar_pulse(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), LinkState, MACROS, macros_niveau_presence(), MAX_TRACKS (+5 more)

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "projekt-app/src/master.rs"
Cohesion: 0.09
Nodes (20): chemin_relatif_valide(), dossier(), Effet, PleinEcran, Scene, l_indicateur_montre_le_tempo_les_slots_et_les_notes(), la_scene_vient_de_la_table_relative_au_projet(), le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet() (+12 more)

### Community 40 - "2. L'opérateur (projekt-engine)"
Cohesion: 0.11
Nodes (17): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Annexe : le nœud Particules (`texture.particules`), Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Compute et 3D : passes avancées (+9 more)

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.09
Nodes (22): AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black, Capture, Export, ExportCancel (+14 more)

### Community 43 - "Act"
Cohesion: 0.06
Nodes (39): Act, Aide, AjouterCommentaire, AjouterNoeud, Annuler, ArborescenceAffichee, BasculerPause, BasculerSortie (+31 more)

### Community 44 - "App"
Cohesion: 0.09
Nodes (14): App, bouton_icone(), FilMenu, Icone, Debut, Fenetres, Lecture, Pause (+6 more)

### Community 46 - "analyse.rs"
Cohesion: 0.12
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "toasts.rs"
Cohesion: 0.12
Nodes (12): FONDU, la_pile_est_bornee_et_les_notifications_expirent(), le_meme_message_ne_s_empile_pas(), MAXIMUM, Niveau, Avertissement, Erreur, Info (+4 more)

### Community 48 - "vue.rs"
Cohesion: 0.12
Nodes (15): AnimationVue, borner(), des_crans_successifs_s_additionnent_et_le_zoom_reste_borne(), la_premiere_vue_est_acceptee_telle_quelle(), le_glisser_n_est_pas_retarde(), menu_ajout(), pos(), style_editeur() (+7 more)

### Community 49 - "theme.rs"
Cohesion: 0.06
Nodes (38): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+30 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.05
Nodes (20): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+12 more)

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "Graph"
Cohesion: 0.15
Nodes (5): est_kind_port(), Graph, un_composant_exporte_puis_importe_est_une_copie_independante(), Node, PortRef

### Community 54 - "time"
Cohesion: 0.10
Nodes (33): assert_proche(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres(), assert_proche() (+25 more)

### Community 55 - "Params"
Cohesion: 0.06
Nodes (21): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, avancer() (+13 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.08
Nodes (32): nom_type(), ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), exposer_et_masquer_un_parametre_s_annulent(), EXTENSION (+24 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.10
Nodes (30): appliquer_commandes(), CommandeMcp, AjouterNoeud, Degrouper, Delier, DelierModulation, DeplacerNoeud, ExposerParametre (+22 more)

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
Cohesion: 0.07
Nodes (48): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+40 more)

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
Cohesion: 0.07
Nodes (18): Contexte, entier_non_negatif(), Producteur, .ENTREES, Primitive, Primitive, Fusion, .ENTREES (+10 more)

### Community 70 - "modes_apercu.rs"
Cohesion: 0.11
Nodes (19): Besoins, Donnees, ensemble(), fige_ne_garde_que_les_sorties(), Horloge, id(), l_horloge_ne_compte_pas_la_pause(), ModeApercu (+11 more)

### Community 71 - "repondre"
Cohesion: 0.13
Nodes (17): DemandeTransport, Hote, repondre(), Reponse, Ableton, Appliquer, CadrageA, Canaux (+9 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.15
Nodes (23): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), dossier_mcp(), EXTENSION_PROJET, hote(), la_valeur_d_un_parametre_passe_par_history(), meme_fichier(), open_project_refuse_un_fichier_qui_n_est_pas_un_projekt() (+15 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "Lecteur"
Cohesion: 0.09
Nodes (19): StreamInfo, CAPACITE_FILE, Commande, Chercher, DEPART_DECALE, Envoi, Arret, Interrompu (+11 more)

### Community 78 - "lier"
Cohesion: 0.10
Nodes (34): bord_detecte_et_fond_ailleurs(), bord_vertical(), lignes_de_niveau_couvrent_une_partie_de_l_image(), avec_emission(), COMPOSITE_WGSL, deux_spheres_a_des_profondeurs_differentes_s_occultent(), EMISSION_OBJET, FLOU_WGSL (+26 more)

### Community 79 - "apercus.rs"
Cohesion: 0.10
Nodes (16): Apercus, ECHANTILLONS_MAX, encoder_pyramide(), etapes_reduction(), FORMAT_MINIATURE, hors_de_vue(), la_reduction_passe_par_des_demi_reductions(), LARGEUR_MIN (+8 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (37): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+29 more)

### Community 81 - "Piste"
Cohesion: 0.20
Nodes (6): Piste, construire(), echantillon(), nom_de(), ouvrir_flux(), sorties()

### Community 82 - "liaisons.rs"
Cohesion: 0.17
Nodes (8): disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture, TextureStockage, Uniforme

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 85 - "server.rs"
Cohesion: 0.14
Nodes (11): handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages(), reponse_status_au_master() (+3 more)

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.16
Nodes (24): ATTENTE_CALE, CONVERSION, dossier(), ecart_par_blocs(), ffmpeg_ok(), FRAGMENT, FRAGMENT_16, H264_8 (+16 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.21
Nodes (7): ajouter_parametres_camera(), definition(), definition(), definition(), definition(), LUMIERES_MAX, OBJETS_MAX

### Community 88 - "Etat"
Cohesion: 0.22
Nodes (3): Etat, normaliser(), remplir()

### Community 89 - "TypeLiaison"
Cohesion: 0.11
Nodes (11): PipelineCompute, un_compute_ecrit_une_texture_puis_un_autre_la_relit(), TypeLiaison, Echantillonneur, Stockage, Texture, TextureFiltrable, TextureStockage (+3 more)

### Community 90 - "operateurs/geometrie_import_gltf.rs"
Cohesion: 0.09
Nodes (23): Ajustement, Etirer, Remplir, ToutMontrer, resoudre_chemin(), WGSL_AJUSTEMENT, appliquer(), Charge (+15 more)

### Community 91 - "aide.rs"
Cohesion: 0.17
Nodes (12): ChoixVide, Bibliotheque, Exemple, ImporterComposant, Ouvrir, etat_vide(), exemples(), fenetre() (+4 more)

### Community 92 - "service.rs"
Cohesion: 0.16
Nodes (13): actualiser_peripheriques(), BLOCS_EN_ATTENTE, CACHE_PERIPHERIQUES, CachePeripheriques, composer_liste(), DELAI_PERIPHERIQUES, liste_commence_par_la_sortie_systeme_sans_doublon(), moniteurs() (+5 more)

### Community 93 - "super"
Cohesion: 0.05
Nodes (48): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), AUDIO (+40 more)

### Community 94 - "launch.rs"
Cohesion: 0.22
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 96 - "HoteMemoire"
Cohesion: 0.17
Nodes (5): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux(), HoteMemoire

### Community 97 - "LecteurFichier"
Cohesion: 0.15
Nodes (7): analyse_suit_le_son_et_retombe_en_pause(), attaques_aux_temps_d_une_piste_a_120_bpm(), clics(), horloge_interne_avance_boucle_et_s_arrete(), instants_attaques(), LecteurFichier, sortie_introuvable_garde_l_horloge_interne()

### Community 98 - "Partage"
Cohesion: 0.28
Nodes (4): EntreeAudio, executer(), Partage, peripherique_inconnu_signale_une_erreur_et_rend_zeros()

### Community 99 - "queue.rs"
Cohesion: 0.24
Nodes (7): channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T>, Ring

### Community 100 - "Requete"
Cohesion: 0.12
Nodes (16): Requete, Ableton, Annuler, Appliquer, CadrageA, Canaux, Enregistrer, Erreurs (+8 more)

### Community 101 - "ParamValue"
Cohesion: 0.14
Nodes (10): Graph, SortieTexture, ParamValue, Bool, Couleur, Float, Int, Texte (+2 more)

### Community 102 - "Rect"
Cohesion: 0.17
Nodes (10): Rect, ecrire_atomique(), ecrit_les_titres_sans_reecrire_un_contenu_identique(), Etat, le_depot_demande_est_lu_puis_supprime(), Positions, rect_json(), VARIABLE_ACTIVATION (+2 more)

### Community 103 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 104 - "Outils"
Cohesion: 0.09
Nodes (21): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Composants (`group_nodes`, `ungroup`, `expose_param`), Configuration de Claude Code, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`), Exemples (`list_examples`, `open_example`) (+13 more)

### Community 105 - "rendu3d.rs"
Cohesion: 0.16
Nodes (12): tampon(), Camera, Cible3d, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran(), normaliser(), PasseScene, produit_scalaire() (+4 more)

### Community 106 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 107 - "operateurs/audio_lecteur.rs"
Cohesion: 0.15
Nodes (9): CONTINUS, DELAI_NOUVEL_ESSAI, sans_peripherique_l_erreur_est_signalee_et_reessayee(), attendre(), CANAUX_TRANSPORT, DELAI_NOUVEL_ESSAI, fichier(), lecture_wav_et_mp3_canaux_coherents_sans_sortie_audio() (+1 more)

### Community 108 - "essai-gui.sh"
Cohesion: 0.41
Nodes (11): capturer(), cran(), echec(), echo_etape(), jouer(), journal(), localiser(), essai-gui.sh script (+3 more)

### Community 109 - "operateurs/texture_particules.rs"
Cohesion: 0.26
Nodes (12): COMMUN, emission_depuis_une_texture_blanche_remplit(), emission_depuis_une_texture_noire_n_emet_rien(), l_etat_persiste_d_une_image_a_l_autre(), l_explosion_emet_une_rafale(), lier_emission(), lumineux(), mesure_un_million_de_particules_en_1080p() (+4 more)

### Community 110 - "src/outils.rs"
Cohesion: 0.07
Nodes (26): ajouter(), ArrangeNodesParams, CameraScene, CanauxParams, construire_scene(), CreateShaderParams, DecrireParams, DELAI_REPONSE (+18 more)

### Community 112 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 114 - ".niveau"
Cohesion: 0.21
Nodes (4): choisir_apercus(), cible_aller_au_noeud(), cible_remonter(), g_ajout()

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.10
Nodes (13): bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), FrameFormat, Nv12, Rgba, Yuv16 (+5 more)

### Community 117 - "History"
Cohesion: 0.18
Nodes (14): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), image(), inverser_echange_la_selection() (+6 more)

### Community 118 - "Materiau"
Cohesion: 0.18
Nodes (6): GenreLumiere, Ambiante, Directionnelle, Ponctuelle, Lumiere, Materiau

### Community 119 - "geometrie.rs"
Cohesion: 0.18
Nodes (24): bien_orientee(), calculer_normales(), croix(), cube(), cuire_applique_les_instances_et_les_normales(), cylindre(), grille_indices(), indices_valides() (+16 more)

### Community 120 - "Emitter"
Cohesion: 0.17
Nodes (10): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, Emitter, setup_master(), to_i16() (+2 more)

### Community 121 - "Banc d'essai visuel de l'éditeur"
Cohesion: 0.10
Nodes (19): Aides d'essai de l'application, Aperçus, Apparence de l'éditeur (palette, catégories, ports), Banc d'essai visuel de l'éditeur, Captures, Coût GPU réel : total et par nœud, Format du scénario, Limites (+11 more)

### Community 122 - "Nœud Datamosh"
Cohesion: 0.25
Nodes (7): Nœud Datamosh, Paramètres (tous modulables), Performance de l'estimation, Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "ConfigRendu3d"
Cohesion: 0.11
Nodes (5): ConfigRendu3d, Dessin, DispositionSommets, PasseScene<'a>, PipelineRendu3d

### Community 124 - "crate"
Cohesion: 0.09
Nodes (9): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), CORPS, le_balayage_revele_les_points_selon_sa_position(), points(), CORPS, la_camera_pilotee_par_canal_remplace_les_parametres() (+1 more)

### Community 125 - "projekt-audio/src/lecteur.rs"
Cohesion: 0.17
Nodes (10): decoder(), CLICS_120, flac_et_ogg_generes_par_ffmpeg_sont_decodes(), generer(), mp3_genere_par_ffmpeg(), SR, transport(), transport_beats_phases_et_pulse() (+2 more)

### Community 126 - "HoteMcp"
Cohesion: 0.16
Nodes (8): dossier_exemples_par_defaut(), etat_ableton(), HoteMcp, annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, ResultatHistorique

### Community 128 - "operateurs/canaux_lissage.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), meme_rendu_a_30_60_et_144_images_par_seconde(), passe_bas_premier_ordre()

### Community 129 - "operateurs/geometrie_instances.rs"
Cohesion: 0.13
Nodes (22): cercle_et_sphere_respectent_le_rayon(), Disposition, Aleatoire, Cercle, Grille, Orbites, Sphere, emplacements() (+14 more)

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "ecrans.rs"
Cohesion: 0.21
Nodes (11): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+3 more)

### Community 132 - "projekt-mcp/src/lib.rs"
Cohesion: 0.14
Nodes (10): ActionTransport, AllerA, Lecture, Pause, DemandeApercu, ErreurNoeud, EtatApercu, RapportErreurs (+2 more)

### Community 133 - "Masque"
Cohesion: 0.40
Nodes (3): Masque, .ENTREES, .FRAGMENT

### Community 134 - "operateur.rs"
Cohesion: 0.12
Nodes (7): creer_par_defaut(), Entree, fabrique(), FabriqueOperateur, fabriques(), operateur!, Ressources

### Community 138 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 139 - "EtatGpu"
Cohesion: 0.20
Nodes (6): EtatGpu, TamponProfondeur, Apercu, NoeudGeometrie, nouveau(), SHADER

### Community 140 - "decode_message"
Cohesion: 0.31
Nodes (11): Arg, B, D, F, H, I, S, decode_message() (+3 more)

### Community 141 - "catalogue.rs"
Cohesion: 0.19
Nodes (9): Demande, Ajouter, description(), fantome(), GlisserNoeud, groupes(), la_recherche_trouve_par_nom_et_par_description(), les_groupes_suivent_l_ordre_des_categories_et_omettent_les_vides() (+1 more)

### Community 142 - "Outils"
Cohesion: 0.21
Nodes (3): collecter_exemples(), HistoriqueParams, Outils

### Community 143 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .VST3_SUBCATEGORIES, .VST3_SUBCATEGORIES, ProjektLinkNotes, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR (+3 more)

### Community 145 - ".vec2"
Cohesion: 0.22
Nodes (3): ajuster(), l_image_est_ajustee_sans_deformation(), Params<'a>

### Community 146 - "master_ui.rs"
Cohesion: 0.18
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 147 - "Demande"
Cohesion: 0.12
Nodes (17): Demande, BasculerSortie, Cadrer, Coller, Copier, Couper, Dupliquer, Epingler (+9 more)

### Community 148 - "Source"
Cohesion: 0.38
Nodes (7): est_moniteur(), Source, source_de(), Entree, EntreeDefaut, Moniteur, SortieSysteme

### Community 149 - "operateurs/texture_composite.rs"
Cohesion: 0.38
Nodes (6): chaque_mode_donne_la_couleur_attendue(), DESSOUS, DESSUS, l_opacite_melange_le_dessus(), octet(), reference()

### Community 150 - "Lecteur audio (`audio.lecteur`)"
Cohesion: 0.29
Nodes (6): Canaux, Commandes (interface, MCP), Lecteur audio (`audio.lecteur`), Paramètres, Sans carte son, Tests

### Community 152 - "SlotSnapshot"
Cohesion: 0.20
Nodes (4): Attack, HeldNote, SlotSnapshot, Track

### Community 153 - "Ui"
Cohesion: 0.20
Nodes (7): apercu_de_composant(), bandeau_erreur(), barre_lecteur(), cadre_apercu(), MINIATURE, pastille_modulation(), texte_fixe()

### Community 154 - "performance.rs"
Cohesion: 0.27
Nodes (8): BUDGET_MS, couleur_part(), LigneCout, lignes(), panneau(), part_budget(), rapport(), texte_ms()

### Community 156 - ".appliquer"
Cohesion: 0.22
Nodes (5): ApplyCommandsParams, DegrouperParams, ExposerParams, LienParams, port_de_texte()

### Community 157 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 158 - "avec_apercu"
Cohesion: 0.28
Nodes (14): avec_apercu(), entier(), flottant(), nouveau(), SORTIE, definition(), definition(), definition() (+6 more)

### Community 160 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

### Community 161 - "operateurs/texture_retroaction.rs"
Cohesion: 0.43
Nodes (7): couleur(), FRAGMENT, la_chaine_classique_produit_des_trainees(), la_persistance_donne_la_meme_trainee_a_30_et_60_images_par_seconde(), sans_cible_l_image_n_vaut_l_entree_de_n_moins_1(), trainee_apres_une_demi_seconde(), une_cible_inconnue_se_comporte_comme_sans_cible()

### Community 162 - "noeuds/canaux_lissage.rs"
Cohesion: 0.14
Nodes (4): definition(), definition(), definition(), definition()

### Community 164 - "ParamKind"
Cohesion: 0.25
Nodes (8): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 165 - "projekt-link-sim.rs"
Cohesion: 0.29
Nodes (3): BPM, main(), NOTES

### Community 166 - "Interface de Projekt (refonte UI/UX)"
Cohesion: 0.17
Nodes (11): Barre d'outils (sous le menu), Captures avant / après, Glisser-déposer de fichiers, Interface de Projekt (refonte UI/UX), Menus contextuels (clic droit), Mise en page mémorisée, Notifications (toasts), Nœuds 3D et Lecteur audio (+3 more)

### Community 167 - "liaison.rs"
Cohesion: 0.15
Nodes (9): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode, est_liable(), ligne(), resume(), source_canal(), sources() (+1 more)

### Community 169 - "Mix"
Cohesion: 0.40
Nodes (3): Mix, .ENTREES, .FRAGMENT

### Community 170 - "Retroaction"
Cohesion: 0.40
Nodes (3): attenuation(), l_attenuation_ne_depend_que_de_la_duree(), Retroaction

### Community 171 - "headless.rs"
Cohesion: 0.27
Nodes (5): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND

### Community 173 - "Seuil"
Cohesion: 0.40
Nodes (3): Seuil, .ENTREES, .FRAGMENT

### Community 175 - "Scène 3D : géométries, matériaux, lumières, caméra, rendu"
Cohesion: 0.20
Nodes (9): Cadence mesurée, Caméra, Limites, Lumière (`geometrie.lumiere`), Matériau (`geometrie.materiau`), Rendu 3D (`texture.rendu3d`), Scène 3D : géométries, matériaux, lumières, caméra, rendu, Shader WGSL de matériau (+1 more)

### Community 176 - "registry.rs"
Cohesion: 0.17
Nodes (5): definition(), CadrageEntree, EnregistrementNoeud, definir_noeud!, PortDef

### Community 178 - "ouvrir"
Cohesion: 0.46
Nodes (5): flux_cpal(), nom_du_peripherique(), ouvrir(), ouvrir_pulse(), ouvrir_sortie_systeme()

### Community 180 - "DemandeCadrage"
Cohesion: 0.25
Nodes (3): sortie_par_defaut(), DemandeCadrage, png_borne()

### Community 181 - "ParamDef"
Cohesion: 0.25
Nodes (4): parametre_type(), definition(), flottant(), ParamDef

### Community 182 - "Image"
Cohesion: 0.24
Nodes (4): Chargee, Dessin, empreinte(), Image

### Community 185 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 186 - "Remplacement"
Cohesion: 0.50
Nodes (4): Dialogue, Remplacement, Nouveau, Ouvrir

## Knowledge Gaps
- **699 isolated node(s):** `projekt-v3`, `RACCOURCIS`, `Bibliotheque`, `Ouvrir`, `ImporterComposant` (+694 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1156 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **45 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `operateurs/canaux_lissage.rs`, `operateurs/canaux_maths.rs`, `app.rs`, `cli.rs`, `projekt-graph/src/tests.rs`, `moteur`, `graph.rs`, `Demande`, `GraphError`, `Contexte<'a>`, `HoteSansAbleton`, `mesure_gpu.rs`, `Ui`, `performance.rs`, `CallToolResult`, `operateurs/texture_retroaction.rs`, `liaison.rs`, `Retroaction`, `Act`, `App`, `vue.rs`, `theme.rs`, `App`, `DemandeCadrage`, `Graph`, `time`, `src/composant.rs`, `operateurs/canaux_horloge.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `Contexte`, `modes_apercu.rs`, `repondre`, `lier`, `apercus.rs`, `Command`, `Vue`, `operateurs/texture_video.rs`, `super`, `HoteMemoire`, `Requete`, `ParamValue`, `Rect`, `operateurs/canaux_declencheur.rs`, `operateurs/texture_flou.rs`, `operateurs/audio_lecteur.rs`, `operateurs/texture_particules.rs`, `.show_input`, `.niveau`, `History`, `crate`, `HoteMcp`?**
  _High betweenness centrality (0.206) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `NodeId` (e.g. with `.describe_node()` and `.transport()`) actually correct?**
  _`NodeId` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `RACCOURCIS`, `Bibliotheque` to the rest of the system?**
  _699 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.09302325581395349 - nodes in this community are weakly interconnected._
- **Why does `App` connect `App` to `app.rs`, `ecrans.rs`, `projet.rs`, `projekt-graph/src/tests.rs`, `NodeId`, `liaison.rs`, `projekt-app/src/master.rs`, `Act`, `App`, `toasts.rs`, `vue.rs`, `theme.rs`, `Profil`, `Remplacement`, `sync.rs`, `modes_apercu.rs`, `apercus.rs`, `server.rs`, `super`, `Rect`, `.niveau`?**
  _High betweenness centrality (0.068) - this node is a cross-community bridge._
- **Are the 130 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 130 INFERRED edges - model-reasoned connections that need verification._
- **Should `tests/outils.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.0676056338028169 - nodes in this community are weakly interconnected._
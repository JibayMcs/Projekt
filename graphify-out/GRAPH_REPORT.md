# Graph Report - correction-relecture-carte-son-externe-e  (2026-11-29)

## Corpus Check
- 252 files · ~503,310 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 45 file(s) not represented in the graph (top: .essai 22, .projekt 13, (none) 4)

## Summary
- 4025 nodes · 9478 edges · 202 communities (161 shown, 41 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 637 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `4cffd4ed`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- operateurs/canaux_maths.rs
- state.rs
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
- Projekt Link - protocole Ableton (ou tout DAW) vers Projekt
- Engine
- graph.rs
- resolution.rs
- CallToolResult
- sender.rs
- GraphError
- plugin/src/lib.rs
- TextureNoeud
- decoder.rs
- mesure_gpu.rs
- operateurs/texture_datamosh.rs
- operateurs/texture_glsl.rs
- pulse.rs
- HwBackend
- Limite
- serveur.rs
- .cuire
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkFx
- courbes.rs
- EtatGpu
- Video
- afficher
- projekt-video-probe.rs
- projekt-app/src/master.rs
- 2. L'opérateur (projekt-engine)
- plugins/projekt-link/src/lib.rs
- Act
- .vec2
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
- Configuration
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
- deposer.rs
- TypeLiaison
- projekt-link/src/master.rs
- NodeId
- server.rs
- operateurs/texture_video.rs
- ajouter_parametres_camera
- Piste
- projekt-engine/src/lib.rs
- operateurs/geometrie_import_gltf.rs
- aide.rs
- service.rs
- rangement.rs
- launch.rs
- LecteurAudio
- NoeudCanaux
- LecteurFichier
- Partage
- queue.rs
- Requete
- Geometrie
- Rect
- operateurs/canaux_declencheur.rs
- Outils
- Outils
- operateurs/texture_flou.rs
- operateurs/audio_analyse.rs
- essai-gui.sh
- operateurs/texture_particules.rs
- src/outils.rs
- .mcp.json
- operateurs/texture_image.rs
- HoteMemoire
- .appliquer
- path
- projekt-video/src/lib.rs
- History
- Materiau
- geometrie.rs
- Emitter
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- rendu3d.rs
- crate
- projekt-audio/src/lecteur.rs
- HoteMcp
- noeud.py
- MiseEnPage
- operateurs/geometrie_instances.rs
- Médias des exemples v3
- .resoudre_sortie_texture
- projekt-mcp/src/lib.rs
- diagnostic_audio.rs
- operateur.rs
- noeuds/texture_glsl.rs
- noeuds/texture_incrustation_couleur.rs
- noeuds/sortie_ecran.rs
- ProjektLinkMaster
- super
- decode_message
- catalogue.rs
- Phase
- ProjektLinkNotes
- Piloter Projekt avec Claude Desktop (Windows)
- Params<'a>
- master_ui.rs
- Audio v3 : sources de `audio.analyse`
- source_de
- rendre_cadrage
- Lecteur audio (`audio.lecteur`)
- HoteSansAbleton
- soleil_rend_avec_la_video
- operateurs/canaux_lissage.rs
- performance.rs
- AnalyseAudio
- operateurs/texture_composite.rs
- AudioIOLayout
- avec_apercu
- gpu.rs
- Commande
- Disposition
- noeuds/canaux_lissage.rs
- ouvrir
- ParamKind
- operateurs/canaux_horloge.rs
- Interface de Projekt (refonte UI/UX)
- liaison.rs
- bibliotheque.rs
- Projekt par MCP
- Retroaction
- headless.rs
- Projekt Link (plugin VST3)
- operateurs/texture_incrustation_luminance.rs
- noeuds/ableton_niveau.rs
- Scène 3D : géométries, matériaux, lumières, caméra, rendu
- registry.rs
- Deus Ex Solaris - clip Projekt
- noeuds/canaux_maths.rs
- noeuds/audio_analyse.rs
- noeuds/composant.rs
- ParamDef
- Image
- noeuds/ableton_macros.rs
- noeuds/ableton_presence.rs
- Version 2 : pilotage, capture et export du clip
- Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »
- noeuds/ableton_transport.rs
- noeuds/texture_contours.rs
- noeuds/canaux_constante.rs
- appliquer
- noeuds/texture_couleur.rs
- Moment
- noeuds/texture_datamosh.rs
- noeuds/texture_decalage_chromatique.rs
- noeuds/texture_niveaux.rs
- noeuds/texture_recadrage.rs
- noeuds/texture_retroaction.rs
- noeuds/texture_transformation.rs
- noeuds/texture_video.rs
- paquet-windows.sh

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 320 edges
2. `moteur()` - 158 edges
3. `ajouter()` - 132 edges
4. `param()` - 131 edges
5. `App` - 116 edges
6. `Engine` - 103 edges
7. `NodeKindDef` - 88 edges
8. `Contexte` - 84 edges
9. `History` - 78 edges
10. `lier()` - 76 edges

## Surprising Connections (you probably didn't know these)
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `port_from_env()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/lib.rs
- `status_bytes()` --calls--> `encode_status()`  [INFERRED]
  crates/projekt-link/src/server.rs → plugins/projekt-link/src/osc.rs
- `receive()` --calls--> `decode_incoming()`  [INFERRED]
  crates/projekt-link/src/server.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`
- 3-file cycle: `crates/projekt-engine/src/etat_gpu.rs -> crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/rendu3d.rs -> crates/projekt-engine/src/etat_gpu.rs`

## Communities (202 total, 41 thin omitted)

### Community 0 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 1 - "state.rs"
Cohesion: 0.08
Nodes (22): Attack, beat_bar_pulse(), decay(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), frac(), HeldNote (+14 more)

### Community 2 - "app.rs"
Cohesion: 0.06
Nodes (38): AIDE_SOURCE_AUDIO, ajouter_couleur(), AUTOSAVE, choisir_apercus(), choix_source_audio(), ChoixAudio, Fichier, Peripherique (+30 more)

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.07
Nodes (45): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), arrange_nodes_range_sans_chevauchement_et_s_annule_en_un_pas(), Banc (+37 more)

### Community 5 - "Uniformes"
Cohesion: 0.04
Nodes (33): Composite, .ENTREES, .FRAGMENT, DecalageChromatique, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT (+25 more)

### Community 6 - "Operateur"
Cohesion: 0.04
Nodes (29): creer_par_defaut(), Operateur, Resultat, Canaux, Geometrie, Image, Inchange, Relais (+21 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (27): main(), audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control() (+19 more)

### Community 8 - "cli.rs"
Cohesion: 0.13
Nodes (14): AIDE, analyser(), BPM_SNAPSHOT, DELAI_PREMIERE_IMAGE, IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), la_demo_se_rend_sans_fenetre() (+6 more)

### Community 9 - "projet.rs"
Cohesion: 0.19
Nodes (17): annuler_jusqu_a_l_etat_enregistre_rend_non_modifie(), ctrl_s_et_save_project_ecrivent_le_fichier_ouvert(), DEMO, deux_chargements_de_scene_gardent_le_projet_principal(), dossier_temp(), enregistrer_document(), enregistrer_document_ecrit_le_chemin_donne_ou_celui_du_projet(), enregistrer_puis_ouvrir_redonne_le_meme_graphe() (+9 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.11
Nodes (28): add(), aller_retour(), c(), cadre(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses() (+20 more)

### Community 11 - "moteur"
Cohesion: 0.07
Nodes (76): ranger_les_mesures_met_a_jour_les_noeuds_et_l_image(), sans_etat_ableton_absent(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), le_cube_a_24_sommets_et_12_triangles(), le_cylindre_a_des_bouchons_par_defaut(), la_fusion_additionne_les_sommets_des_entrees_reliees() (+68 more)

### Community 12 - "emitter.rs"
Cohesion: 0.16
Nodes (16): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+8 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.11
Nodes (7): plein_ecran!, OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.05
Nodes (11): Engine, EngineError, Adaptateur, Graphe, Lecture, PasDeTexture, Peripherique, EvalReport (+3 more)

### Community 16 - "graph.rs"
Cohesion: 0.08
Nodes (17): Edition, Ableton, .SCENES_MAX, check_pos(), Commentaire, CommentId, GenreCommentaire, Cadre (+9 more)

### Community 17 - "resolution.rs"
Cohesion: 0.10
Nodes (14): MODEL_VERSION, COTE_MAX, ModeResolution, Fixee, Heritee, Projet, PARAM_FORMAT, PARAM_HAUTEUR (+6 more)

### Community 18 - "CallToolResult"
Cohesion: 0.33
Nodes (4): inattendu(), json_erreur(), json_ok(), texte_erreur()

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (11): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts, POLL (+3 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (41): remapper_references(), GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu (+33 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.19
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "TextureNoeud"
Cohesion: 0.10
Nodes (10): creer_texture(), usages_noeud(), Contexte<'a>, format_wgpu(), Ressources, TextureNoeud, Cibles, FormatTexture (+2 more)

### Community 23 - "decoder.rs"
Cohesion: 0.07
Nodes (25): choisir_format(), codec_supporte(), compacter(), creer_peripherique(), DecoderOptions, empaqueter_natif(), err(), hw_params() (+17 more)

### Community 24 - "mesure_gpu.rs"
Cohesion: 0.09
Nodes (17): ANNEAU, fonctionnalites_mesure(), garder_plus_recente(), ImageMesuree, interpreter(), la_plus_recente_de_chaque_nature_l_emporte(), les_apercus_ont_un_seul_intervalle_sans_noeud(), les_durees_des_noeuds_sont_les_ecarts_entre_marqueurs() (+9 more)

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.10
Nodes (30): APPARIEMENT_ENTETE, avec_figer_a_un_et_un_mouvement_constant_l_image_accumulee_se_deplace(), banc_estimation_1080p(), Champ, COPIE, COUT, Datamosh, encoder_estimation() (+22 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.07
Nodes (19): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+11 more)

### Community 27 - "pulse.rs"
Cohesion: 0.12
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 28 - "HwBackend"
Cohesion: 0.20
Nodes (8): accelerateur(), nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "Limite"
Cohesion: 0.11
Nodes (8): la_periode_suit_la_cadence(), Limite, I120, I30, I60, Illimitee, Synchro, .TOUTES

### Community 30 - "serveur.rs"
Cohesion: 0.10
Nodes (13): lancer(), lancer_avec_reveil(), Mcp, demarrer(), demarrer_avec_reveil(), HOTES_AUTORISES, les_hotes_et_origines_etrangers_sont_refuses(), ORIGINES_AUTORISEES (+5 more)

### Community 31 - ".cuire"
Cohesion: 0.13
Nodes (16): appliquer3(), cofacteurs(), colonne3(), determinant3(), echelle(), la_matrice_trs_applique_echelle_rotation_puis_position(), matrice_trs(), rotation_x() (+8 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.09
Nodes (21): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Cadences UHD mesurées, Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Formats pris en charge (+13 more)

### Community 33 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+3 more)

### Community 34 - "courbes.rs"
Cohesion: 0.17
Nodes (11): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+3 more)

### Community 35 - "EtatGpu"
Cohesion: 0.19
Nodes (5): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique

### Community 36 - "Video"
Cohesion: 0.15
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

### Community 37 - "afficher"
Cohesion: 0.16
Nodes (14): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+6 more)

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
Cohesion: 0.05
Nodes (47): Act, Aide, AjouterCommentaire, AjouterNoeud, Annuler, ArborescenceAffichee, BasculerPause, BasculerSortie (+39 more)

### Community 44 - ".vec2"
Cohesion: 0.07
Nodes (16): ajuster(), App, bouton_icone(), FilMenu, Icone, Debut, Fenetres, Lecture (+8 more)

### Community 46 - "analyse.rs"
Cohesion: 0.12
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "toasts.rs"
Cohesion: 0.12
Nodes (12): FONDU, la_pile_est_bornee_et_les_notifications_expirent(), le_meme_message_ne_s_empile_pas(), MAXIMUM, Niveau, Avertissement, Erreur, Info (+4 more)

### Community 48 - "vue.rs"
Cohesion: 0.06
Nodes (34): AnimationVue, borner(), Demande, BasculerSortie, Cadrer, Coller, Copier, Couper (+26 more)

### Community 49 - "theme.rs"
Cohesion: 0.11
Nodes (25): ACCENT, AVERTISSEMENT, BORD, BORD_NOEUD, CATEGORIES, couleur_categorie(), couleur_port(), ERREUR (+17 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.05
Nodes (20): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+12 more)

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "Graph"
Cohesion: 0.12
Nodes (10): contenu(), deconnecter(), est_kind_port(), exposer_et_masquer_un_parametre_s_annulent(), FichierComposant, Graph, grouper_puis_degrouper_rend_le_graphe_identique(), un_composant_exporte_puis_importe_est_une_copie_independante() (+2 more)

### Community 54 - "time"
Cohesion: 0.09
Nodes (36): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+28 more)

### Community 55 - "Params"
Cohesion: 0.05
Nodes (18): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, EtatCanal (+10 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.09
Nodes (28): nom_type(), ajout(), entier_du_type(), exemple(), EXTENSION, FORMAT_FICHIER, KIND_COMPOSANT, KIND_ENTREE (+20 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.10
Nodes (30): appliquer_commandes(), CommandeMcp, AjouterNoeud, Degrouper, Delier, DelierModulation, DeplacerNoeud, ExposerParametre (+22 more)

### Community 58 - "Projekt v3"
Cohesion: 0.15
Nodes (12): Compiler, Composants (sous-graphes), Dépendances système (Linux), Exemples, Organisation, Projekt v3, Serveur MCP, Sorties (+4 more)

### Community 59 - "Configuration"
Cohesion: 0.21
Nodes (6): Configuration, ecrire(), l_auto_enregistrement_ne_modifie_jamais_le_fichier_ouvert(), la_session_est_rechargee_et_la_demo_sert_au_premier_lancement(), un_chemin_inexistant_au_lancement_est_cree_une_fois_sans_ecriture_auto(), une_session_illisible_est_mise_de_cote_et_signalee()

### Community 60 - "formats.rs"
Cohesion: 0.36
Nodes (16): demarrage_decale_et_cadences_courantes(), dossier(), ecart_moyen(), echantillons(), ffmpeg(), hevc_10_bits_4k_avec_acceleration_materielle(), hevc_10_bits_4k_en_logiciel_est_identique_a_ffmpeg(), la_boucle_ne_demande_aucun_saut() (+8 more)

### Community 61 - "sync.rs"
Cohesion: 0.05
Nodes (64): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+56 more)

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
Cohesion: 0.06
Nodes (23): Contexte, Apercu, apercu_dessine(), entier_non_negatif(), NoeudGeometrie, nouveau(), Producteur, .ENTREES (+15 more)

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
Nodes (35): bord_detecte_et_fond_ailleurs(), bord_vertical(), lignes_de_niveau_couvrent_une_partie_de_l_image(), avec_emission(), COMPOSITE_WGSL, deux_spheres_a_des_profondeurs_differentes_s_occultent(), EMISSION_OBJET, FLOU_WGSL (+27 more)

### Community 79 - "apercus.rs"
Cohesion: 0.09
Nodes (20): AGE_MAX_POOL, Apercus, ECHANTILLONS_MAX, encoder_pyramide(), etapes_reduction(), FORMAT_MINIATURE, hors_de_vue(), Intermediaire (+12 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (37): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+29 more)

### Community 81 - "deposer.rs"
Cohesion: 0.16
Nodes (13): AUDIO, chaque_noeud_cree_existe_et_a_un_parametre_fichier(), classer(), Depot, Composant, Noeud, Projet, GLTF (+5 more)

### Community 82 - "TypeLiaison"
Cohesion: 0.07
Nodes (19): PipelineCompute, un_compute_ecrit_une_texture_puis_un_autre_la_relit(), disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture (+11 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.18
Nodes (9): bouclage_control_audio_et_status(), DEFAULT_EXPORT, frame(), Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master() (+1 more)

### Community 84 - "NodeId"
Cohesion: 0.10
Nodes (16): l_alerte_attend_le_delai_sans_son(), le_niveau_sous_le_seuil_seul_declenche_le_silence(), Silences, un_son_ou_une_entree_fermee_remet_le_compteur_a_zero(), apercu_de_composant(), bandeau_erreur(), barre_lecteur(), cadre_apercu() (+8 more)

### Community 85 - "server.rs"
Cohesion: 0.13
Nodes (11): handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages(), reponse_status_au_master() (+3 more)

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.16
Nodes (24): ATTENTE_CALE, CONVERSION, dossier(), ecart_par_blocs(), ffmpeg_ok(), FRAGMENT, FRAGMENT_16, H264_8 (+16 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.21
Nodes (7): ajouter_parametres_camera(), definition(), definition(), definition(), definition(), LUMIERES_MAX, OBJETS_MAX

### Community 88 - "Piste"
Cohesion: 0.11
Nodes (10): Piste, construire(), echantillon(), Etat, nom_de(), normaliser(), ouvrir_flux(), remplir() (+2 more)

### Community 89 - "projekt-engine/src/lib.rs"
Cohesion: 0.09
Nodes (16): apercus(), EtatNoeud, image(), l_image_additionne_noeuds_et_apercus(), TempsGpu, texture_de(), une_image_reutilisee_garde_la_valeur_mais_n_est_plus_courante(), MesuresImage (+8 more)

### Community 90 - "operateurs/geometrie_import_gltf.rs"
Cohesion: 0.14
Nodes (18): resoudre_chemin(), appliquer(), Charge, charger(), cofacteurs(), colonne(), croix(), determinant() (+10 more)

### Community 91 - "aide.rs"
Cohesion: 0.17
Nodes (12): ChoixVide, Bibliotheque, Exemple, ImporterComposant, Ouvrir, etat_vide(), exemples(), fenetre() (+4 more)

### Community 92 - "service.rs"
Cohesion: 0.11
Nodes (21): BLOCS_EN_ATTENTE, CACHE_PERIPHERIQUES, CachePeripheriques, composer_liste(), DELAI_PERIPHERIQUES, descriptions(), genre_de(), index_sortie() (+13 more)

### Community 93 - "rangement.rs"
Cohesion: 0.20
Nodes (20): ajoute(), APERCU, BALAYAGES, chaine_rangee_de_gauche_a_droite_sans_recouvrement(), commande_positions(), croisements(), disposition(), ECART_COLONNES (+12 more)

### Community 94 - "launch.rs"
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 96 - "NoeudCanaux"
Cohesion: 0.33
Nodes (4): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux()

### Community 97 - "LecteurFichier"
Cohesion: 0.15
Nodes (7): analyse_suit_le_son_et_retombe_en_pause(), attaques_aux_temps_d_une_piste_a_120_bpm(), clics(), horloge_interne_avance_boucle_et_s_arrete(), instants_attaques(), LecteurFichier, sortie_introuvable_garde_l_horloge_interne()

### Community 98 - "Partage"
Cohesion: 0.16
Nodes (8): EntreeAudio, executer(), Instantane, Partage, partage_publie_et_lit_sans_verrou(), peripherique_inconnu_signale_une_erreur_et_rend_zeros(), REGISTRE, sortie_absente_donne_une_erreur_lisible()

### Community 99 - "queue.rs"
Cohesion: 0.24
Nodes (7): channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T>, Ring

### Community 100 - "Requete"
Cohesion: 0.08
Nodes (19): sortie_par_defaut(), DemandeCadrage, png_borne(), Requete, Ableton, Annuler, Appliquer, CadrageA (+11 more)

### Community 101 - "Geometrie"
Cohesion: 0.26
Nodes (4): fusionner(), Geometrie, Instance, la_fusion_additionne_les_sommets_et_decale_les_indices()

### Community 102 - "Rect"
Cohesion: 0.09
Nodes (22): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+14 more)

### Community 103 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 104 - "Outils"
Cohesion: 0.09
Nodes (22): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Composants (`group_nodes`, `ungroup`, `expose_param`), Configuration de Claude Code, Configuration de Claude Desktop, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`) (+14 more)

### Community 105 - "Outils"
Cohesion: 0.21
Nodes (3): collecter_exemples(), HistoriqueParams, Outils

### Community 106 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 107 - "operateurs/audio_analyse.rs"
Cohesion: 0.11
Nodes (18): canal(), CONTINUS, DELAI_NOUVEL_ESSAI, fichier_absent_donne_une_erreur_sans_bloquer(), fichier_test(), INDICE_NIVEAU, NB_CANAUX, sans_peripherique_l_erreur_est_signalee_et_reessayee() (+10 more)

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

### Community 113 - "HoteMemoire"
Cohesion: 0.22
Nodes (3): DemandeApercu, EtatApercu, HoteMemoire

### Community 114 - ".appliquer"
Cohesion: 0.22
Nodes (5): ApplyCommandsParams, DegrouperParams, ExposerParams, LienParams, port_de_texte()

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.11
Nodes (11): champ_mouvement(), matrice_de(), bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), Matrice, Bt2020 (+3 more)

### Community 117 - "History"
Cohesion: 0.20
Nodes (10): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), couleur(), masque_noir_rend_transparent_et_blanc_opaque() (+2 more)

### Community 118 - "Materiau"
Cohesion: 0.18
Nodes (6): GenreLumiere, Ambiante, Directionnelle, Ponctuelle, Lumiere, Materiau

### Community 119 - "geometrie.rs"
Cohesion: 0.19
Nodes (24): bien_orientee(), calculer_normales(), croix(), cube(), cuire_applique_les_instances_et_les_normales(), cylindre(), grille_indices(), indices_valides() (+16 more)

### Community 120 - "Emitter"
Cohesion: 0.18
Nodes (11): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, Emitter, note_poussee(), setup() (+3 more)

### Community 121 - "Banc d'essai visuel de l'éditeur"
Cohesion: 0.10
Nodes (19): Aides d'essai de l'application, Aperçus, Apparence de l'éditeur (palette, catégories, ports), Banc d'essai visuel de l'éditeur, Captures, Coût GPU réel : total et par nœud, Format du scénario, Limites (+11 more)

### Community 122 - "Nœud Datamosh"
Cohesion: 0.25
Nodes (7): Nœud Datamosh, Paramètres (tous modulables), Performance de l'estimation, Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "rendu3d.rs"
Cohesion: 0.07
Nodes (17): tampon(), Camera, Cible3d, ConfigRendu3d, Dessin, DispositionSommets, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran() (+9 more)

### Community 124 - "crate"
Cohesion: 0.09
Nodes (9): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), CORPS, le_balayage_revele_les_points_selon_sa_position(), points(), CORPS, la_camera_pilotee_par_canal_remplace_les_parametres() (+1 more)

### Community 125 - "projekt-audio/src/lecteur.rs"
Cohesion: 0.17
Nodes (10): decoder(), CLICS_120, flac_et_ogg_generes_par_ffmpeg_sont_decodes(), generer(), mp3_genere_par_ffmpeg(), SR, transport(), transport_beats_phases_et_pulse() (+2 more)

### Community 126 - "HoteMcp"
Cohesion: 0.16
Nodes (8): dossier_exemples_par_defaut(), etat_ableton(), HoteMcp, annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, ResultatHistorique

### Community 128 - "MiseEnPage"
Cohesion: 0.17
Nodes (8): Gauche, Arborescence, Bibliotheque, LARGEUR_MAX, LARGEUR_MIN, MiseEnPage, un_ecart_d_un_pixel_n_est_pas_un_changement(), un_fichier_abime_donne_des_valeurs_raisonnables()

### Community 129 - "operateurs/geometrie_instances.rs"
Cohesion: 0.17
Nodes (17): cercle_et_sphere_respectent_le_rayon(), emplacements(), hasard(), Instances, .ENTREES, l_aleatoire_est_borne_et_reproductible(), l_inclinaison_sort_les_orbites_du_plan(), la_couleur_va_de_la_premiere_a_la_derniere_copie() (+9 more)

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 132 - "projekt-mcp/src/lib.rs"
Cohesion: 0.13
Nodes (11): ActionTransport, AllerA, Lecture, Pause, canal(), ErreurNoeud, Message, Pont (+3 more)

### Community 133 - "diagnostic_audio.rs"
Cohesion: 0.18
Nodes (6): DELAI_ALERTE, mode_fichier(), SEUIL_SILENCE, SOURCE_FICHIER, SOURCE_PERIPHERIQUE, vumetre()

### Community 134 - "operateur.rs"
Cohesion: 0.19
Nodes (6): Entree, fabrique(), FabriqueOperateur, fabriques(), operateur!, NoeudLumiere

### Community 138 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 139 - "super"
Cohesion: 0.17
Nodes (5): Ajustement, Etirer, Remplir, ToutMontrer, WGSL_AJUSTEMENT

### Community 140 - "decode_message"
Cohesion: 0.31
Nodes (11): Arg, B, D, F, H, I, S, decode_message() (+3 more)

### Community 141 - "catalogue.rs"
Cohesion: 0.19
Nodes (9): Demande, Ajouter, description(), fantome(), GlisserNoeud, groupes(), la_recherche_trouve_par_nom_et_par_description(), les_groupes_suivent_l_ordre_des_categories_et_omettent_les_vides() (+1 more)

### Community 142 - "Phase"
Cohesion: 0.22
Nodes (9): avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien, Relache (+1 more)

### Community 143 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .VST3_SUBCATEGORIES, .VST3_SUBCATEGORIES, ProjektLinkNotes, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR (+3 more)

### Community 144 - "Piloter Projekt avec Claude Desktop (Windows)"
Cohesion: 0.18
Nodes (10): 1. Prérequis, 2. Déclarer Projekt dans Claude Desktop, 3. La skill Projekt, 4. Le projet Deus Ex Solaris, 5. Essai rapide, Dépannage, Ensuite, Méthode automatique (+2 more)

### Community 146 - "master_ui.rs"
Cohesion: 0.18
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 147 - "Audio v3 : sources de `audio.analyse`"
Cohesion: 0.25
Nodes (7): Audio v3 : sources de `audio.analyse`, Carte son externe sous Windows, Différences avec `audio.lecteur`, Paramètres, Source Fichier, Source Périphérique, Tests

### Community 148 - "source_de"
Cohesion: 0.22
Nodes (10): est_moniteur(), Entree, SortieLoopback, Source, source_de(), Entree, EntreeDefaut, Moniteur (+2 more)

### Community 149 - "rendre_cadrage"
Cohesion: 0.49
Nodes (8): l_exemple_retroaction_montre_des_trainees(), rendre(), rendre_a_position(), rendre_cadrage(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis()

### Community 150 - "Lecteur audio (`audio.lecteur`)"
Cohesion: 0.29
Nodes (6): Canaux, Commandes (interface, MCP), Lecteur audio (`audio.lecteur`), Paramètres, Sans carte son, Tests

### Community 152 - "soleil_rend_avec_la_video"
Cohesion: 0.33
Nodes (8): dossier_soleil(), erreurs_soleil(), luminance_moyenne(), mesure_de_cadence_soleil_1080p(), rendre_soleil(), soleil_genere(), soleil_rend_avec_la_video(), soleil_sans_video_rend_le_repli()

### Community 153 - "operateurs/canaux_lissage.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), meme_rendu_a_30_60_et_144_images_par_seconde(), passe_bas_premier_ordre()

### Community 154 - "performance.rs"
Cohesion: 0.27
Nodes (8): BUDGET_MS, couleur_part(), LigneCout, lignes(), panneau(), part_budget(), rapport(), texte_ms()

### Community 155 - "AnalyseAudio"
Cohesion: 0.22
Nodes (3): AnalyseAudio, FichierAnalyse, nouvel_essai_du()

### Community 156 - "operateurs/texture_composite.rs"
Cohesion: 0.38
Nodes (6): chaque_mode_donne_la_couleur_attendue(), DESSOUS, DESSUS, l_opacite_melange_le_dessus(), octet(), reference()

### Community 157 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 158 - "avec_apercu"
Cohesion: 0.28
Nodes (14): avec_apercu(), entier(), flottant(), nouveau(), SORTIE, definition(), definition(), definition() (+6 more)

### Community 160 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

### Community 161 - "Disposition"
Cohesion: 0.33
Nodes (6): Disposition, Aleatoire, Cercle, Grille, Orbites, Sphere

### Community 162 - "noeuds/canaux_lissage.rs"
Cohesion: 0.14
Nodes (4): definition(), definition(), definition(), definition()

### Community 163 - "ouvrir"
Cohesion: 0.25
Nodes (9): actualiser_peripheriques(), construire(), flux_cpal(), nom_du_peripherique(), ouvrir(), ouvrir_pulse(), ouvrir_sortie(), ouvrir_sortie_systeme() (+1 more)

### Community 164 - "ParamKind"
Cohesion: 0.25
Nodes (8): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 165 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 166 - "Interface de Projekt (refonte UI/UX)"
Cohesion: 0.17
Nodes (11): Barre d'outils (sous le menu), Captures avant / après, Glisser-déposer de fichiers, Interface de Projekt (refonte UI/UX), Menus contextuels (clic droit), Mise en page mémorisée, Notifications (toasts), Nœuds 3D et Lecteur audio (+3 more)

### Community 167 - "liaison.rs"
Cohesion: 0.14
Nodes (10): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode, nom_source(), est_liable(), ligne(), resume(), source_canal() (+2 more)

### Community 168 - "bibliotheque.rs"
Cohesion: 0.44
Nodes (7): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte()

### Community 169 - "Projekt par MCP"
Cohesion: 0.20
Nodes (9): `audio.analyse` : source et périphérique, Canaux (sources de modulation), Commandes de `apply_commands`, Méthode, Performance, Projekt par MCP, Rétroaction (traînées, échos), Shaders WGSL (`texture.shader`) (+1 more)

### Community 170 - "Retroaction"
Cohesion: 0.40
Nodes (3): attenuation(), l_attenuation_ne_depend_que_de_la_duree(), Retroaction

### Community 171 - "headless.rs"
Cohesion: 0.24
Nodes (5): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND

### Community 172 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 173 - "operateurs/texture_incrustation_luminance.rs"
Cohesion: 0.70
Nodes (4): image(), inverser_echange_la_selection(), luminance_entre_les_bornes_reste_opaque(), noir_sous_le_bas_et_blanc_au_dessus_du_haut_sont_transparents()

### Community 175 - "Scène 3D : géométries, matériaux, lumières, caméra, rendu"
Cohesion: 0.20
Nodes (9): Cadence mesurée, Caméra, Limites, Lumière (`geometrie.lumiere`), Matériau (`geometrie.materiau`), Rendu 3D (`texture.rendu3d`), Scène 3D : géométries, matériaux, lumières, caméra, rendu, Shader WGSL de matériau (+1 more)

### Community 176 - "registry.rs"
Cohesion: 0.17
Nodes (5): definition(), CadrageEntree, EnregistrementNoeud, definir_noeud!, PortDef

### Community 177 - "Deus Ex Solaris - clip Projekt"
Cohesion: 0.25
Nodes (7): Deus Ex Solaris - clip Projekt, Fichiers, Le graphe (ids), Lecture, Paramètres du shader (nœud 47), Règles, Structure du morceau (analyse du mp3)

### Community 181 - "ParamDef"
Cohesion: 0.25
Nodes (4): parametre_type(), definition(), flottant(), ParamDef

### Community 182 - "Image"
Cohesion: 0.24
Nodes (4): Chargee, Dessin, empreinte(), Image

### Community 185 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

### Community 186 - "Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »"
Cohesion: 0.25
Nodes (7): Carte son externe, Claude Desktop, Contenu, Essai du clip, Installation, Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris », Source Fichier

### Community 192 - "Moment"
Cohesion: 0.67
Nodes (3): Moment, Position, Temps

## Knowledge Gaps
- **749 isolated node(s):** `projekt-v3`, `RACCOURCIS`, `Bibliotheque`, `Ouvrir`, `ImporterComposant` (+744 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1225 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **41 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `operateurs/canaux_maths.rs`, `app.rs`, `.resoudre_sortie_texture`, `projekt-graph/src/tests.rs`, `moteur`, `Engine`, `graph.rs`, `CallToolResult`, `GraphError`, `rendre_cadrage`, `TextureNoeud`, `HoteSansAbleton`, `mesure_gpu.rs`, `operateurs/canaux_lissage.rs`, `performance.rs`, `operateurs/texture_datamosh.rs`, `courbes.rs`, `afficher`, `operateurs/canaux_horloge.rs`, `liaison.rs`, `bibliotheque.rs`, `Retroaction`, `Act`, `.vec2`, `operateurs/texture_incrustation_luminance.rs`, `vue.rs`, `App`, `Graph`, `time`, `src/composant.rs`, `CommandeMcp`, `sync.rs`, `Contexte`, `modes_apercu.rs`, `repondre`, `lier`, `apercus.rs`, `Command`, `operateurs/texture_video.rs`, `projekt-engine/src/lib.rs`, `operateurs/geometrie_import_gltf.rs`, `rangement.rs`, `NoeudCanaux`, `Requete`, `Rect`, `operateurs/canaux_declencheur.rs`, `operateurs/texture_flou.rs`, `operateurs/audio_analyse.rs`, `operateurs/texture_particules.rs`, `HoteMemoire`, `History`, `crate`, `HoteMcp`?**
  _High betweenness centrality (0.195) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `NodeId` (e.g. with `.describe_node()` and `.transport()`) actually correct?**
  _`NodeId` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `RACCOURCIS`, `Bibliotheque` to the rest of the system?**
  _749 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `state.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.08144796380090498 - nodes in this community are weakly interconnected._
- **Why does `Engine` connect `Engine` to `operateurs/canaux_maths.rs`, `state.rs`, `app.rs`, `tests/outils.rs`, `moteur`, `TextureNoeud`, `mesure_gpu.rs`, `operateurs/canaux_lissage.rs`, `performance.rs`, `operateurs/texture_datamosh.rs`, `soleil_rend_avec_la_video`, `operateurs/canaux_horloge.rs`, `liaison.rs`, `headless.rs`, `vue.rs`, `App`, `time`, `Contexte`, `src/mcp.rs`, `lier`, `apercus.rs`, `NodeId`, `operateurs/texture_video.rs`, `projekt-engine/src/lib.rs`, `operateurs/geometrie_import_gltf.rs`, `operateurs/canaux_declencheur.rs`, `operateurs/audio_analyse.rs`, `operateurs/texture_particules.rs`, `HoteMemoire`, `crate`, `HoteMcp`?**
  _High betweenness centrality (0.057) - this node is a cross-community bridge._
- **Are the 133 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 133 INFERRED edges - model-reasoned connections that need verification._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.06464646464646465 - nodes in this community are weakly interconnected._
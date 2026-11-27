# Graph Report - correction-relecture-performance-gpu  (2026-11-27)

## Corpus Check
- 243 files · ~490,475 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 41 file(s) not represented in the graph (top: .essai 21, .projekt 11, (none) 4)

## Summary
- 3856 nodes · 9130 edges · 172 communities (144 shown, 28 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 615 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `42fe5018`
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
- PipelinePleinEcran
- Projekt Link - protocole Ableton (ou tout DAW) vers Projekt
- Engine
- graph.rs
- ModeResolution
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
- courbes.rs
- projekt-mcp/src/lib.rs
- .cuire
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkMaster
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
- add
- vue.rs
- theme.rs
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
- Projekt Link (plugin VST3)
- operateurs/geometrie_import_gltf.rs
- aide.rs
- service.rs
- super
- launch.rs
- LecteurAudio
- NoeudCanaux
- LecteurFichier
- Partage
- queue.rs
- Requete
- ParamValue
- Rect
- operateurs/canaux_declencheur.rs
- Outils
- recherche.rs
- operateurs/texture_flou.rs
- operateurs/audio_lecteur.rs
- essai-gui.sh
- operateurs/texture_particules.rs
- src/outils.rs
- .mcp.json
- time
- .show_input
- .niveau
- path
- projekt-video/src/lib.rs
- History
- Materiau
- geometrie.rs
- Registry
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- rendu3d.rs
- crate
- projekt-audio/src/lecteur.rs
- HoteSansAbleton
- noeud.py
- operateurs/canaux_lissage.rs
- operateurs/geometrie_instances.rs
- Médias des exemples v3
- liaison.rs
- Contours
- Masque
- operateur.rs
- noeuds/texture_glsl.rs
- noeuds/texture_incrustation_couleur.rs
- noeuds/sortie_ecran.rs
- afficher
- decode_message
- catalogue.rs
- rendre_cadrage
- soleil_rend_avec_la_video
- Instantane
- Demande
- Source
- operateurs/texture_composite.rs
- Lecteur audio (`audio.lecteur`)
- Version 2 : pilotage, capture et export du clip
- Ui
- performance.rs
- AnalyseAudio
- avec_apercu
- gpu.rs
- Commande
- construire
- Interface de Projekt (refonte UI/UX)
- TamponCode
- headless.rs
- noeuds/texture_couleur.rs
- Scène 3D : géométries, matériaux, lumières, caméra, rendu
- registry.rs
- ouvrir
- HoteMemoire
- ParamDef
- Image
- Disposition
- operateurs/canaux_horloge.rs
- Remplacement
- Moment
- noeuds/ableton_niveau.rs
- noeuds/texture_incrustation_luminance.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 306 edges
2. `moteur()` - 149 edges
3. `param()` - 125 edges
4. `ajouter()` - 124 edges
5. `App` - 113 edges
6. `Engine` - 93 edges
7. `NodeKindDef` - 88 edges
8. `Contexte` - 83 edges
9. `History` - 78 edges
10. `lier()` - 74 edges

## Surprising Connections (you probably didn't know these)
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `port_from_env()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/lib.rs
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `status_bytes()` --calls--> `encode_status()`  [INFERRED]
  crates/projekt-link/src/server.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`
- 3-file cycle: `crates/projekt-engine/src/etat_gpu.rs -> crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/rendu3d.rs -> crates/projekt-engine/src/etat_gpu.rs`

## Communities (172 total, 28 thin omitted)

### Community 0 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 1 - "LinkSnapshot"
Cohesion: 0.16
Nodes (5): decay(), frac(), LinkSnapshot, secs(), TransportSnapshot

### Community 2 - "app.rs"
Cohesion: 0.10
Nodes (26): ajouter_couleur(), ajuster(), AUTOSAVE, champs_numeriques(), choix_ecran(), choix_peripherique(), diagnostic(), DialogueComposant (+18 more)

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.07
Nodes (45): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), arrange_nodes_range_sans_chevauchement_et_s_annule_en_un_pas(), Banc (+37 more)

### Community 5 - "Uniformes"
Cohesion: 0.04
Nodes (30): Composite, .ENTREES, .FRAGMENT, DecalageChromatique, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT (+22 more)

### Community 6 - "Operateur"
Cohesion: 0.04
Nodes (29): Operateur, Resultat, Canaux, Geometrie, Image, Inchange, Relais, Valeur (+21 more)

### Community 7 - "osc.rs"
Cohesion: 0.14
Nodes (23): audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control(), encode_event() (+15 more)

### Community 8 - "cli.rs"
Cohesion: 0.13
Nodes (14): AIDE, analyser(), BPM_SNAPSHOT, DELAI_PREMIERE_IMAGE, IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), la_demo_se_rend_sans_fenetre() (+6 more)

### Community 9 - "projet.rs"
Cohesion: 0.07
Nodes (31): la_periode_suit_la_cadence(), Limite, I120, I30, I60, Illimitee, Synchro, .TOUTES (+23 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.13
Nodes (15): c(), cadre(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses(), commentaires_serialises_et_anciens_fichiers_lisibles(), connect(), ordre_topologique() (+7 more)

### Community 11 - "moteur"
Cohesion: 0.08
Nodes (71): sans_etat_ableton_absent(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), le_cube_a_24_sommets_et_12_triangles(), le_cylindre_a_des_bouchons_par_defaut(), la_fusion_additionne_les_sommets_des_entrees_reliees(), le_noeud_copie_la_geometrie_et_compose_avec_les_instances_d_entree() (+63 more)

### Community 12 - "emitter.rs"
Cohesion: 0.10
Nodes (30): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, controls(), drain(), Emitter (+22 more)

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.05
Nodes (14): Engine, EngineError, Adaptateur, Graphe, Lecture, PasDeTexture, Peripherique, EtatNoeud (+6 more)

### Community 16 - "graph.rs"
Cohesion: 0.05
Nodes (26): Edition, EtatCommentaires, Ableton, .SCENES_MAX, check_pos(), Commentaire, CommentId, GenreCommentaire (+18 more)

### Community 17 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

### Community 18 - "decoder.rs"
Cohesion: 0.13
Nodes (10): champ_mouvement(), choisir_format(), compacter(), empaqueter_natif(), init_ffmpeg(), Natif, nv12_depuis_yuv420(), rotation_depuis_matrice() (+2 more)

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (12): Consumer, bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts (+4 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.10
Nodes (10): Link, LinkParams, macro_param(), MasterParams, capture_label(), editor(), EXPORT_FORMATS, HEIGHT (+2 more)

### Community 22 - "Contexte<'a>"
Cohesion: 0.13
Nodes (3): Contexte<'a>, format_wgpu(), Ressources

### Community 23 - "VideoDecoder"
Cohesion: 0.14
Nodes (11): codec_supporte(), creer_peripherique(), DecoderOptions, err(), hw_params(), VideoDecoder, VideoError, AcceleraterInconnu (+3 more)

### Community 24 - "mesure_gpu.rs"
Cohesion: 0.12
Nodes (9): ANNEAU, fonctionnalites_mesure(), ImageMesuree, MARQUEURS_MAX, MesureGpu, MesuresImage, MODE_ENCODEUR, MODE_PASSE (+1 more)

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.08
Nodes (34): PipelineCompute, TypeLiaison, Echantillonneur, Stockage, Texture, TextureFiltrable, TextureStockage, Uniforme (+26 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.07
Nodes (19): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+11 more)

### Community 27 - "pulse.rs"
Cohesion: 0.13
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 28 - "HwBackend"
Cohesion: 0.16
Nodes (9): accelerateur(), nom_accelerateur(), ordre_auto(), HwBackend, Aucun, Auto, Cuda, D3d11va (+1 more)

### Community 29 - "courbes.rs"
Cohesion: 0.19
Nodes (11): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+3 more)

### Community 30 - "projekt-mcp/src/lib.rs"
Cohesion: 0.09
Nodes (18): lancer(), lancer_avec_reveil(), Mcp, canal(), Message, Pont, TAILLE_SNAPSHOT_DEFAUT, TAILLE_SNAPSHOT_MAX (+10 more)

### Community 31 - ".cuire"
Cohesion: 0.19
Nodes (12): appliquer3(), cofacteurs(), colonne3(), determinant3(), echelle(), la_matrice_trs_applique_echelle_rotation_puis_position(), matrice_trs(), rotation_x() (+4 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.09
Nodes (21): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Cadences UHD mesurées, Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Formats pris en charge (+13 more)

### Community 33 - "ProjektLinkMaster"
Cohesion: 0.05
Nodes (33): ProjektLinkFx, .AUDIO_IO_LAYOUTS, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR (+25 more)

### Community 34 - "Geometrie"
Cohesion: 0.21
Nodes (5): fusionner(), Geometrie, Instance, la_fusion_additionne_les_sommets_et_decale_les_indices(), translation()

### Community 35 - "TextureNoeud"
Cohesion: 0.08
Nodes (18): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique, creer_texture(), usages_noeud(), TextureNoeud (+10 more)

### Community 36 - "Video"
Cohesion: 0.17
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

### Community 37 - "state.rs"
Cohesion: 0.14
Nodes (17): Attack, beat_bar_pulse(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), HeldNote, LinkState, MACROS (+9 more)

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "projekt-app/src/master.rs"
Cohesion: 0.10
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
Cohesion: 0.08
Nodes (14): App, bouton_icone(), FilMenu, Icone, Debut, Fenetres, Lecture, Pause (+6 more)

### Community 46 - "analyse.rs"
Cohesion: 0.12
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "add"
Cohesion: 0.22
Nodes (13): add(), aller_retour(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), liaison_commandes_et_inverses(), liaison_cycle_refuse_et_ordre_d_evaluation(), liaison_json_aller_retour_et_anciens_fichiers(), liaison_suppression_de_la_source_et_inverse(), liaison_validations() (+5 more)

### Community 48 - "vue.rs"
Cohesion: 0.13
Nodes (15): AnimationVue, borner(), des_crans_successifs_s_additionnent_et_le_zoom_reste_borne(), la_premiere_vue_est_acceptee_telle_quelle(), le_glisser_n_est_pas_retarde(), pos(), style_editeur(), un_cadrage_impose_est_anime_vers_la_cible_bornee() (+7 more)

### Community 49 - "theme.rs"
Cohesion: 0.05
Nodes (39): ACCENT, appliquer(), AVERTISSEMENT, BORD, BORD_NOEUD, CATEGORIES, couleur_categorie(), couleur_port() (+31 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.03
Nodes (37): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+29 more)

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.13
Nodes (12): est_kind_port(), exposer_et_masquer_un_parametre_s_annulent(), Graph, grouper_puis_degrouper_rend_le_graphe_identique(), renommer_un_port_renomme_ses_liens_et_changer_son_type_est_verifie(), un_composant_exporte_puis_importe_est_une_copie_independante(), Link, NodeId (+4 more)

### Community 54 - "Incoming"
Cohesion: 0.16
Nodes (25): assert_proche(), canal(), enveloppe_monte_tient_et_redescend(), filtre_de_note_et_de_slot(), frappe_decroit_meme_si_la_note_est_tenue(), montage(), sans_etat_ableton_valeurs_neutres(), presence_expire_apres_cinq_secondes() (+17 more)

### Community 55 - "Params"
Cohesion: 0.05
Nodes (24): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, avancer() (+16 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.07
Nodes (30): nom_type(), ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), EXTENSION, FichierComposant (+22 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.09
Nodes (31): appliquer_commandes(), CommandeMcp, AjouterNoeud, Degrouper, Delier, DelierModulation, DeplacerNoeud, ExposerParametre (+23 more)

### Community 58 - "Projekt v3"
Cohesion: 0.15
Nodes (12): Compiler, Composants (sous-graphes), Dépendances système (Linux), Exemples, Organisation, Projekt v3, Serveur MCP, Sorties (+4 more)

### Community 59 - "presse_papiers.rs"
Cohesion: 0.19
Nodes (18): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+10 more)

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
Cohesion: 0.06
Nodes (21): Contexte, entier_non_negatif(), Producteur, .ENTREES, Primitive, Primitive, Fusion, .ENTREES (+13 more)

### Community 70 - "modes_apercu.rs"
Cohesion: 0.11
Nodes (19): Besoins, Donnees, ensemble(), fige_ne_garde_que_les_sorties(), Horloge, id(), l_horloge_ne_compte_pas_la_pause(), ModeApercu (+11 more)

### Community 71 - "repondre"
Cohesion: 0.10
Nodes (19): ErreurNoeud, EtatGraphe, Hote, RapportErreurs, repondre(), Reponse, Ableton, Appliquer (+11 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.11
Nodes (27): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), dossier_exemples_par_defaut(), dossier_mcp(), etat_ableton(), EXTENSION_PROJET, hote(), HoteMcp (+19 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "Lecteur"
Cohesion: 0.09
Nodes (19): StreamInfo, CAPACITE_FILE, Commande, Chercher, DEPART_DECALE, Envoi, Arret, Interrompu (+11 more)

### Community 78 - "lier"
Cohesion: 0.11
Nodes (32): avec_emission(), COMPOSITE_WGSL, deux_spheres_a_des_profondeurs_differentes_s_occultent(), EMISSION_OBJET, FLOU_WGSL, FOND_WGSL, l_emission_est_visible_sans_aucune_lumiere(), l_environnement_et_le_brouillard_colorent_le_fond_et_les_objets() (+24 more)

### Community 79 - "apercus.rs"
Cohesion: 0.10
Nodes (16): Apercus, ECHANTILLONS_MAX, encoder_pyramide(), etapes_reduction(), FORMAT_MINIATURE, hors_de_vue(), la_reduction_passe_par_des_demi_reductions(), LARGEUR_MIN (+8 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (38): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+30 more)

### Community 81 - "Piste"
Cohesion: 0.20
Nodes (6): Piste, construire(), echantillon(), nom_de(), ouvrir_flux(), sorties()

### Community 82 - "liaisons.rs"
Cohesion: 0.11
Nodes (10): un_compute_ecrit_une_texture_puis_un_autre_la_relit(), disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture, TextureStockage (+2 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.14
Nodes (9): MasterHandle, bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master() (+1 more)

### Community 85 - "server.rs"
Cohesion: 0.10
Nodes (17): BPM, main(), NOTES, handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master() (+9 more)

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.16
Nodes (24): ATTENTE_CALE, CONVERSION, dossier(), ecart_par_blocs(), ffmpeg_ok(), FRAGMENT, FRAGMENT_16, H264_8 (+16 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.21
Nodes (7): ajouter_parametres_camera(), definition(), definition(), definition(), definition(), LUMIERES_MAX, OBJETS_MAX

### Community 88 - "Etat"
Cohesion: 0.22
Nodes (3): Etat, normaliser(), remplir()

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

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
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 96 - "NoeudCanaux"
Cohesion: 0.33
Nodes (4): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux()

### Community 97 - "LecteurFichier"
Cohesion: 0.15
Nodes (7): analyse_suit_le_son_et_retombe_en_pause(), attaques_aux_temps_d_une_piste_a_120_bpm(), clics(), horloge_interne_avance_boucle_et_s_arrete(), instants_attaques(), LecteurFichier, sortie_introuvable_garde_l_horloge_interne()

### Community 98 - "Partage"
Cohesion: 0.28
Nodes (4): EntreeAudio, executer(), Partage, peripherique_inconnu_signale_une_erreur_et_rend_zeros()

### Community 99 - "queue.rs"
Cohesion: 0.22
Nodes (4): Consumer<T>, entre_threads(), Producer<T>, Ring

### Community 100 - "Requete"
Cohesion: 0.08
Nodes (21): ActionTransport, AllerA, Lecture, Pause, DemandeTransport, Requete, Ableton, Annuler (+13 more)

### Community 101 - "ParamValue"
Cohesion: 0.11
Nodes (9): Params<'a>, ParamValue, Bool, Couleur, Float, Int, Texte, Vec2 (+1 more)

### Community 102 - "Rect"
Cohesion: 0.09
Nodes (22): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+14 more)

### Community 103 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 104 - "Outils"
Cohesion: 0.09
Nodes (21): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Composants (`group_nodes`, `ungroup`, `expose_param`), Configuration de Claude Code, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`), Exemples (`list_examples`, `open_example`) (+13 more)

### Community 105 - "recherche.rs"
Cohesion: 0.17
Nodes (15): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+7 more)

### Community 106 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 107 - "operateurs/audio_lecteur.rs"
Cohesion: 0.17
Nodes (10): CONTINUS, DELAI_NOUVEL_ESSAI, sans_peripherique_l_erreur_est_signalee_et_reessayee(), attendre(), canal(), CANAUX_TRANSPORT, DELAI_NOUVEL_ESSAI, fichier() (+2 more)

### Community 108 - "essai-gui.sh"
Cohesion: 0.41
Nodes (11): capturer(), cran(), echec(), echo_etape(), jouer(), journal(), localiser(), essai-gui.sh script (+3 more)

### Community 109 - "operateurs/texture_particules.rs"
Cohesion: 0.26
Nodes (12): COMMUN, emission_depuis_une_texture_blanche_remplit(), emission_depuis_une_texture_noire_n_emet_rien(), l_etat_persiste_d_une_image_a_l_autre(), l_explosion_emet_une_rafale(), lier_emission(), lumineux(), mesure_un_million_de_particules_en_1080p() (+4 more)

### Community 110 - "src/outils.rs"
Cohesion: 0.08
Nodes (37): ajouter(), ArrangeNodesParams, CameraScene, CanauxParams, collecter_exemples(), construire_scene(), CreateShaderParams, DecrireParams (+29 more)

### Community 112 - "time"
Cohesion: 0.13
Nodes (17): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+9 more)

### Community 114 - ".niveau"
Cohesion: 0.19
Nodes (4): choisir_apercus(), cible_aller_au_noeud(), cible_remonter(), g_ajout()

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.10
Nodes (14): matrice_de(), bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), FrameFormat, Nv12, Rgba (+6 more)

### Community 117 - "History"
Cohesion: 0.15
Nodes (15): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), couleur(), masque_noir_rend_transparent_et_blanc_opaque() (+7 more)

### Community 118 - "Materiau"
Cohesion: 0.18
Nodes (6): GenreLumiere, Ambiante, Directionnelle, Ponctuelle, Lumiere, Materiau

### Community 119 - "geometrie.rs"
Cohesion: 0.18
Nodes (24): bien_orientee(), calculer_normales(), croix(), cube(), cuire_applique_les_instances_et_les_normales(), cylindre(), grille_indices(), indices_valides() (+16 more)

### Community 121 - "Banc d'essai visuel de l'éditeur"
Cohesion: 0.10
Nodes (19): Aides d'essai de l'application, Aperçus, Apparence de l'éditeur (palette, catégories, ports), Banc d'essai visuel de l'éditeur, Captures, Coût GPU réel : total et par nœud, Format du scénario, Limites (+11 more)

### Community 122 - "Nœud Datamosh"
Cohesion: 0.25
Nodes (7): Nœud Datamosh, Paramètres (tous modulables), Performance de l'estimation, Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "rendu3d.rs"
Cohesion: 0.07
Nodes (18): tampon(), Camera, Cible3d, ConfigRendu3d, Dessin, DispositionSommets, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran() (+10 more)

### Community 124 - "crate"
Cohesion: 0.09
Nodes (9): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), CORPS, le_balayage_revele_les_points_selon_sa_position(), points(), CORPS, la_camera_pilotee_par_canal_remplace_les_parametres() (+1 more)

### Community 125 - "projekt-audio/src/lecteur.rs"
Cohesion: 0.17
Nodes (10): decoder(), CLICS_120, flac_et_ogg_generes_par_ffmpeg_sont_decodes(), generer(), mp3_genere_par_ffmpeg(), SR, transport(), transport_beats_phases_et_pulse() (+2 more)

### Community 126 - "HoteSansAbleton"
Cohesion: 0.14
Nodes (6): annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, ResultatHistorique, HoteSansAbleton

### Community 128 - "operateurs/canaux_lissage.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), meme_rendu_a_30_60_et_144_images_par_seconde(), passe_bas_premier_ordre()

### Community 129 - "operateurs/geometrie_instances.rs"
Cohesion: 0.17
Nodes (17): cercle_et_sphere_respectent_le_rayon(), emplacements(), hasard(), Instances, .ENTREES, l_aleatoire_est_borne_et_reproductible(), l_inclinaison_sort_les_orbites_du_plan(), la_couleur_va_de_la_premiere_a_la_derniere_copie() (+9 more)

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "liaison.rs"
Cohesion: 0.31
Nodes (6): est_liable(), ligne(), resume(), source_canal(), sources(), texte_valeur()

### Community 132 - "Contours"
Cohesion: 0.33
Nodes (3): Contours, .ENTREES, .FRAGMENT

### Community 133 - "Masque"
Cohesion: 0.40
Nodes (3): Masque, .ENTREES, .FRAGMENT

### Community 134 - "operateur.rs"
Cohesion: 0.08
Nodes (12): creer_par_defaut(), Entree, fabrique(), FabriqueOperateur, fabriques(), operateur!, NoeudLumiere, plein_ecran! (+4 more)

### Community 138 - "afficher"
Cohesion: 0.16
Nodes (13): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+5 more)

### Community 140 - "decode_message"
Cohesion: 0.31
Nodes (11): Arg, B, D, F, H, I, S, decode_message() (+3 more)

### Community 141 - "catalogue.rs"
Cohesion: 0.21
Nodes (9): Demande, Ajouter, description(), fantome(), GlisserNoeud, groupes(), la_recherche_trouve_par_nom_et_par_description(), les_groupes_suivent_l_ordre_des_categories_et_omettent_les_vides() (+1 more)

### Community 142 - "rendre_cadrage"
Cohesion: 0.49
Nodes (8): l_exemple_retroaction_montre_des_trainees(), rendre(), rendre_a_position(), rendre_cadrage(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis()

### Community 143 - "soleil_rend_avec_la_video"
Cohesion: 0.33
Nodes (8): dossier_soleil(), erreurs_soleil(), luminance_moyenne(), mesure_de_cadence_soleil_1080p(), rendre_soleil(), soleil_genere(), soleil_rend_avec_la_video(), soleil_sans_video_rend_le_repli()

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

### Community 151 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

### Community 153 - "Ui"
Cohesion: 0.17
Nodes (8): apercu_de_composant(), bandeau_erreur(), barre_lecteur(), cadre_apercu(), menu_ajout(), MINIATURE, pastille_modulation(), texte_fixe()

### Community 154 - "performance.rs"
Cohesion: 0.27
Nodes (8): BUDGET_MS, couleur_part(), LigneCout, lignes(), panneau(), part_budget(), rapport(), texte_ms()

### Community 158 - "avec_apercu"
Cohesion: 0.28
Nodes (14): avec_apercu(), entier(), flottant(), nouveau(), SORTIE, definition(), definition(), definition() (+6 more)

### Community 160 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

### Community 166 - "Interface de Projekt (refonte UI/UX)"
Cohesion: 0.17
Nodes (11): Barre d'outils (sous le menu), Captures avant / après, Glisser-déposer de fichiers, Interface de Projekt (refonte UI/UX), Menus contextuels (clic droit), Mise en page mémorisée, Notifications (toasts), Nœuds 3D et Lecteur audio (+3 more)

### Community 167 - "TamponCode"
Cohesion: 0.31
Nodes (3): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode

### Community 171 - "headless.rs"
Cohesion: 0.24
Nodes (5): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND

### Community 175 - "Scène 3D : géométries, matériaux, lumières, caméra, rendu"
Cohesion: 0.20
Nodes (9): Cadence mesurée, Caméra, Limites, Lumière (`geometrie.lumiere`), Matériau (`geometrie.materiau`), Rendu 3D (`texture.rendu3d`), Scène 3D : géométries, matériaux, lumières, caméra, rendu, Shader WGSL de matériau (+1 more)

### Community 176 - "registry.rs"
Cohesion: 0.17
Nodes (5): definition(), CadrageEntree, EnregistrementNoeud, definir_noeud!, PortDef

### Community 178 - "ouvrir"
Cohesion: 0.46
Nodes (5): flux_cpal(), nom_du_peripherique(), ouvrir(), ouvrir_pulse(), ouvrir_sortie_systeme()

### Community 180 - "HoteMemoire"
Cohesion: 0.15
Nodes (5): DemandeApercu, DemandeCadrage, EtatApercu, png_borne(), HoteMemoire

### Community 181 - "ParamDef"
Cohesion: 0.11
Nodes (14): est_chemin(), groupe_de(), parametre_type(), definition(), flottant(), ParamDef, ParamKind, Bool (+6 more)

### Community 182 - "Image"
Cohesion: 0.24
Nodes (4): Chargee, Dessin, empreinte(), Image

### Community 183 - "Disposition"
Cohesion: 0.33
Nodes (6): Disposition, Aleatoire, Cercle, Grille, Orbites, Sphere

### Community 185 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 186 - "Remplacement"
Cohesion: 0.50
Nodes (4): Dialogue, Remplacement, Nouveau, Ouvrir

### Community 187 - "Moment"
Cohesion: 0.67
Nodes (3): Moment, Position, Temps

## Knowledge Gaps
- **698 isolated node(s):** `projekt-v3`, `RACCOURCIS`, `Bibliotheque`, `Ouvrir`, `ImporterComposant` (+693 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1151 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **28 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `operateurs/canaux_lissage.rs`, `operateurs/canaux_maths.rs`, `app.rs`, `liaison.rs`, `Operateur`, `afficher`, `moteur`, `projekt-graph/src/tests.rs`, `rendre_cadrage`, `Engine`, `graph.rs`, `Demande`, `GraphError`, `Contexte<'a>`, `mesure_gpu.rs`, `Ui`, `performance.rs`, `operateurs/texture_datamosh.rs`, `courbes.rs`, `TextureNoeud`, `TamponCode`, `Act`, `App`, `add`, `vue.rs`, `App`, `HoteMemoire`, `Incoming`, `src/composant.rs`, `operateurs/canaux_horloge.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `Contexte`, `modes_apercu.rs`, `repondre`, `src/mcp.rs`, `lier`, `apercus.rs`, `Command`, `Vue`, `operateurs/texture_video.rs`, `operateurs/geometrie_import_gltf.rs`, `super`, `NoeudCanaux`, `Requete`, `ParamValue`, `Rect`, `operateurs/canaux_declencheur.rs`, `recherche.rs`, `operateurs/texture_flou.rs`, `operateurs/audio_lecteur.rs`, `operateurs/texture_particules.rs`, `src/outils.rs`, `time`, `.show_input`, `.niveau`, `History`, `crate`, `HoteSansAbleton`?**
  _High betweenness centrality (0.209) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `NodeId` (e.g. with `.describe_node()` and `.transport()`) actually correct?**
  _`NodeId` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `RACCOURCIS`, `Bibliotheque` to the rest of the system?**
  _698 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.09523809523809523 - nodes in this community are weakly interconnected._
- **Why does `App` connect `App` to `app.rs`, `projet.rs`, `Engine`, `graph.rs`, `courbes.rs`, `TamponCode`, `projekt-app/src/master.rs`, `Act`, `App`, `vue.rs`, `theme.rs`, `NodeId`, `Remplacement`, `sync.rs`, `modes_apercu.rs`, `apercus.rs`, `server.rs`, `super`, `Rect`, `.niveau`?**
  _High betweenness centrality (0.060) - this node is a cross-community bridge._
- **Are the 126 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 126 INFERRED edges - model-reasoned connections that need verification._
- **Should `tests/outils.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.0676056338028169 - nodes in this community are weakly interconnected._
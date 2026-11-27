# Graph Report - clip-soleil-projet-d-exemple-avec-les-no  (2026-11-27)

## Corpus Check
- 192 files · ~146,706 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 12 file(s) not represented in the graph (top: .projekt 5, (none) 4, .toml 2)

## Summary
- 2770 nodes · 6462 edges · 159 communities (118 shown, 41 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 410 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `4b41f48e`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- ajouter
- Vue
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
- Video
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- decoder.rs
- ParamDef
- operateurs/texture_datamosh.rs
- operateurs/texture_glsl.rs
- operateurs/audio_analyse.rs
- HwBackend
- ProjektLinkMaster
- serveur.rs
- src/outils.rs
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkNotes
- ProjektLinkFx
- EtatGpu
- operateur.rs
- state.rs
- projekt-video-probe.rs
- courbes.rs
- 2. L'opérateur (projekt-engine)
- plugins/projekt-link/src/lib.rs
- Act
- liaisons.rs
- master_ui.rs
- analyse.rs
- AudioIOLayout
- headless.rs
- projekt-app/src/master.rs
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
- path
- projekt-mcp/src/lib.rs
- src/mcp.rs
- projekt-link-core
- check-rust.sh
- test-plugin.sh
- Lecteur
- Ring<T>
- server.rs
- PipelineRendu3d
- Command
- rendu3d.rs
- TypeLiaison
- projekt-link/src/master.rs
- Params<'a>
- NoeudCanaux
- operateurs/texture_video.rs
- ajouter_parametres_camera
- AnalyseAudio
- Projekt Link (plugin VST3)
- projekt-engine/src/lib.rs
- service.rs
- param
- launch.rs
- Image
- operateurs/canaux_declencheur.rs
- operateurs/canaux_lissage.rs
- Partage
- Version 2 : pilotage, capture et export du clip
- ParamValue
- afficher
- History
- Serveur MCP de Projekt (v3)
- decode_message
- pulse.rs
- super
- rendre
- operateurs/texture_particules.rs
- Registry
- .mcp.json
- operateurs/texture_image.rs
- ConfigRendu3d
- gpu.rs
- Commande
- projekt-video/src/lib.rs
- registry.rs
- Flou
- TextureNoeud
- Source
- projekt-link-sim.rs
- Nœud Datamosh
- ParamKind
- Bruit
- operateurs/canaux_horloge.rs
- HoteMemoire
- Niveaux
- crate
- DecalageChromatique
- Médias des exemples v3
- Masque
- ModeResolution
- noeuds/canaux_declencheur.rs
- Particules
- Onglet
- noeuds/audio_analyse.rs
- noeuds/sortie_ecran.rs
- noeuds/ableton_macros.rs
- noeuds/composant.rs
- noeuds/texture_bruit.rs
- noeuds/ableton_presence.rs
- noeuds/ableton_transport.rs
- noeuds/canaux_bruit.rs
- noeuds/canaux_constante.rs
- noeuds/texture_couleur.rs
- noeuds/texture_datamosh.rs
- noeuds/texture_decalage_chromatique.rs
- noeuds/texture_flou.rs
- composant_sortie.rs
- noeuds/texture_incrustation_luminance.rs
- noeuds/texture_contours.rs
- noeuds/texture_image.rs
- noeuds/texture_incrustation_couleur.rs
- noeuds/texture_masque.rs
- noeuds/texture_retroaction.rs
- noeuds/texture_seuil.rs
- noeuds/texture_shader.rs
- noeuds/texture_video.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 235 edges
2. `moteur()` - 116 edges
3. `param()` - 98 edges
4. `ajouter()` - 96 edges
5. `App` - 83 edges
6. `Engine` - 72 edges
7. `GraphError` - 72 edges
8. `History` - 71 edges
9. `NodeKindDef` - 70 edges
10. `Command` - 67 edges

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

## Communities (159 total, 41 thin omitted)

### Community 0 - "ajouter"
Cohesion: 0.10
Nodes (33): sans_peripherique_l_erreur_est_signalee_et_reessayee(), bord_detecte_et_fond_ailleurs(), bord_vertical(), lignes_de_niveau_couvrent_une_partie_de_l_image(), degrade(), directionnel_separe_rouge_et_bleu(), radial_laisse_une_couleur_uniforme_inchangee(), ECHANTILLONS (+25 more)

### Community 1 - "Vue"
Cohesion: 0.09
Nodes (6): Apercus, couleur_port(), menu_ajout(), MINIATURE, Recherche, Vue

### Community 2 - "app.rs"
Cohesion: 0.17
Nodes (11): AUTOSAVE, choix_ecran(), choix_peripherique(), DialogueComposant, FenetreSortie, lancer(), menu_recherche(), RACCOURCIS (+3 more)

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.08
Nodes (30): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), Banc, banc_avec() (+22 more)

### Community 5 - "Uniformes"
Cohesion: 0.05
Nodes (23): Bruit, .FRAGMENT, Composite, .ENTREES, .FRAGMENT, Contours, .ENTREES, .FRAGMENT (+15 more)

### Community 6 - "Operateur"
Cohesion: 0.05
Nodes (22): creer_par_defaut(), Operateur, Resultat, Canaux, Image, Inchange, Relais, Valeur (+14 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (26): audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control(), encode_event() (+18 more)

### Community 8 - "cli.rs"
Cohesion: 0.18
Nodes (11): AIDE, analyser(), IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), lancer(), position_analysee(), rendre_a_position() (+3 more)

### Community 9 - "projet.rs"
Cohesion: 0.13
Nodes (21): annuler_jusqu_a_l_etat_enregistre_rend_non_modifie(), Configuration, DEMO, deux_chargements_de_scene_gardent_le_projet_principal(), dossier_temp(), ecrire(), enregistrer_document(), enregistrer_document_ecrit_le_chemin_donne_ou_celui_du_projet() (+13 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.11
Nodes (28): add(), aller_retour(), c(), cadre(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses() (+20 more)

### Community 11 - "moteur"
Cohesion: 0.12
Nodes (30): bruit_dont_l_echelle_est_liee_a_un_lfo(), bruit_varie_dans_l_image(), canal_absent_valeur_de_base_et_avertissement(), couleur_constante_au_pixel_pres(), deux_instances_d_un_composant_ont_chacune_leur_etat(), dossier_soleil(), entier(), entree_obligatoire_non_reliee_signalee_a_l_evaluation() (+22 more)

### Community 12 - "emitter.rs"
Cohesion: 0.11
Nodes (27): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, controls(), drain(), Emitter (+19 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.12
Nodes (7): plein_ecran!, OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.09
Nodes (3): Engine, canal(), rouge()

### Community 16 - "graph.rs"
Cohesion: 0.07
Nodes (18): Ableton, .SCENES_MAX, check_pos(), Commentaire, CommentId, GenreCommentaire, Cadre, Note (+10 more)

### Community 17 - "resolution.rs"
Cohesion: 0.13
Nodes (10): MODEL_VERSION, COTE_MAX, PARAM_FORMAT, PARAM_HAUTEUR, PARAM_LARGEUR, PARAM_RESOLUTION, parametres_communs(), PREFIXE_COMMUN (+2 more)

### Community 18 - "Video"
Cohesion: 0.17
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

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
Cohesion: 0.13
Nodes (3): Contexte<'a>, format_wgpu(), Ressources

### Community 23 - "decoder.rs"
Cohesion: 0.08
Nodes (20): champ_mouvement(), choisir_format(), codec_supporte(), compacter(), creer_peripherique(), DecoderOptions, empaqueter_natif(), err() (+12 more)

### Community 24 - "ParamDef"
Cohesion: 0.17
Nodes (8): est_liable(), ligne(), sources(), texte_valeur(), parametre_type(), definition(), flottant(), ParamDef

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.13
Nodes (20): avec_figer_a_un_et_un_mouvement_constant_l_image_accumulee_se_deplace(), avec_figer_a_zero_la_sortie_est_l_entree(), Champ, COPIE, Datamosh, encoder_estimation(), ESTIMATION, l_estimation_gpu_retrouve_une_translation_connue() (+12 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.07
Nodes (19): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+11 more)

### Community 27 - "operateurs/audio_analyse.rs"
Cohesion: 0.15
Nodes (9): CONTINUS, DELAI_NOUVEL_ESSAI, channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T> (+1 more)

### Community 28 - "HwBackend"
Cohesion: 0.18
Nodes (8): accelerateur(), nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "serveur.rs"
Cohesion: 0.13
Nodes (9): demarrer(), HOTES_AUTORISES, les_hotes_et_origines_etrangers_sont_refuses(), ORIGINES_AUTORISEES, PORT_DEFAUT, port_depuis(), port_par_defaut(), ServeurMcp (+1 more)

### Community 31 - "src/outils.rs"
Cohesion: 0.09
Nodes (26): Requete, Ableton, Annuler, Appliquer, Canaux, Enregistrer, Erreurs, Graphe (+18 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.10
Nodes (20): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Cadences UHD mesurées, Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Formats pris en charge (+12 more)

### Community 33 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .VST3_SUBCATEGORIES, .VST3_SUBCATEGORIES, ProjektLinkNotes, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR (+3 more)

### Community 34 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+3 more)

### Community 35 - "EtatGpu"
Cohesion: 0.21
Nodes (5): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique

### Community 36 - "operateur.rs"
Cohesion: 0.28
Nodes (5): Entree, fabrique(), FabriqueOperateur, fabriques(), operateur!

### Community 37 - "state.rs"
Cohesion: 0.08
Nodes (22): Attack, beat_bar_pulse(), decay(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), frac(), HeldNote (+14 more)

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "courbes.rs"
Cohesion: 0.20
Nodes (10): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+2 more)

### Community 40 - "2. L'opérateur (projekt-engine)"
Cohesion: 0.12
Nodes (15): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Annexe : le nœud Particules (`texture.particules`), Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Compute et 3D : passes avancées (+7 more)

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.09
Nodes (22): AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black, Capture, Export, ExportCancel (+14 more)

### Community 43 - "Act"
Cohesion: 0.08
Nodes (31): Act, Aide, AjouterCommentaire, Annuler, BasculerSortie, Cadrer, ChoisirEcran, Coller (+23 more)

### Community 44 - "liaisons.rs"
Cohesion: 0.16
Nodes (8): disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture, TextureStockage, Uniforme

### Community 45 - "master_ui.rs"
Cohesion: 0.18
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 46 - "analyse.rs"
Cohesion: 0.11
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 48 - "headless.rs"
Cohesion: 0.27
Nodes (5): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND

### Community 49 - "projekt-app/src/master.rs"
Cohesion: 0.09
Nodes (21): resume(), chemin_relatif_valide(), dossier(), Effet, PleinEcran, Scene, l_indicateur_montre_le_tempo_les_slots_et_les_notes(), la_scene_vient_de_la_table_relative_au_projet() (+13 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.06
Nodes (18): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+10 more)

### Community 51 - "App"
Cohesion: 0.14
Nodes (6): App, Dialogue, g_ajout(), Remplacement, Nouveau, Ouvrir

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.14
Nodes (9): est_kind_port(), exposer_et_masquer_un_parametre_s_annulent(), Graph, grouper_puis_degrouper_rend_le_graphe_identique(), renommer_un_port_renomme_ses_liens_et_changer_son_type_est_verifie(), un_composant_exporte_puis_importe_est_une_copie_independante(), NodeId, PortRef (+1 more)

### Community 54 - "time"
Cohesion: 0.10
Nodes (35): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+27 more)

### Community 55 - "Params"
Cohesion: 0.08
Nodes (19): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, avancer() (+11 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.07
Nodes (31): ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), EXTENSION, FichierComposant, FORMAT_FICHIER (+23 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.12
Nodes (25): appliquer_commandes(), CommandeMcp, AjouterNoeud, Delier, DelierModulation, DeplacerNoeud, LierModulation, ReglerParametre (+17 more)

### Community 58 - "Projekt v3"
Cohesion: 0.17
Nodes (11): Compiler, Composants (sous-graphes), Exemples, Organisation, Projekt v3, Serveur MCP, Sorties, Tests (+3 more)

### Community 59 - "presse_papiers.rs"
Cohesion: 0.21
Nodes (16): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+8 more)

### Community 60 - "formats.rs"
Cohesion: 0.36
Nodes (16): demarrage_decale_et_cadences_courantes(), dossier(), ecart_moyen(), echantillons(), ffmpeg(), hevc_10_bits_4k_avec_acceleration_materielle(), hevc_10_bits_4k_en_logiciel_est_identique_a_ffmpeg(), la_boucle_ne_demande_aucun_saut() (+8 more)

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

### Community 69 - "Contexte"
Cohesion: 0.09
Nodes (14): Contexte, camera(), CHAMPS, EN_TETE, grille(), IncrustationLuminance, .ENTREES, .FRAGMENT (+6 more)

### Community 70 - "path"
Cohesion: 0.11
Nodes (12): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), Ajustement (+4 more)

### Community 71 - "projekt-mcp/src/lib.rs"
Cohesion: 0.09
Nodes (19): canal(), ErreurNoeud, EtatGraphe, Hote, Message, Pont, RapportErreurs, repondre() (+11 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.13
Nodes (16): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), etat_ableton(), hote(), HoteMcp, la_valeur_d_un_parametre_passe_par_history(), lancer(), Mcp (+8 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "Lecteur"
Cohesion: 0.09
Nodes (19): StreamInfo, CAPACITE_FILE, Commande, Chercher, DEPART_DECALE, Envoi, Arret, Interrompu (+11 more)

### Community 78 - "server.rs"
Cohesion: 0.14
Nodes (11): handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages(), reponse_status_au_master() (+3 more)

### Community 79 - "PipelineRendu3d"
Cohesion: 0.14
Nodes (5): tampon(), Cible3d, Dessin, PipelineRendu3d, un_triangle_est_rendu_avec_profondeur_et_camera_perspective()

### Community 80 - "Command"
Cohesion: 0.07
Nodes (32): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+24 more)

### Community 81 - "rendu3d.rs"
Cohesion: 0.22
Nodes (9): Camera, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran(), multiplier(), normaliser(), produit_scalaire(), produit_vectoriel(), SHADER (+1 more)

### Community 82 - "TypeLiaison"
Cohesion: 0.11
Nodes (11): PipelineCompute, un_compute_ecrit_une_texture_puis_un_autre_la_relit(), TypeLiaison, Echantillonneur, Stockage, Texture, TextureFiltrable, TextureStockage (+3 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 84 - "Params<'a>"
Cohesion: 0.22
Nodes (3): ajuster(), l_image_est_ajustee_sans_deformation(), Params<'a>

### Community 85 - "NoeudCanaux"
Cohesion: 0.33
Nodes (4): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux()

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.16
Nodes (24): ATTENTE_CALE, CONVERSION, dossier(), ecart_par_blocs(), ffmpeg_ok(), FRAGMENT, FRAGMENT_16, H264_8 (+16 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.32
Nodes (4): ajouter_parametres_camera(), definition(), definition(), definition()

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 90 - "projekt-engine/src/lib.rs"
Cohesion: 0.19
Nodes (9): EngineError, Adaptateur, Graphe, Lecture, PasDeTexture, Peripherique, EvalReport, f16_vers_f32() (+1 more)

### Community 92 - "service.rs"
Cohesion: 0.11
Nodes (11): NOMS_CANAUX, BLOCS_EN_ATTENTE, composer_liste(), construire(), liste_commence_par_la_sortie_systeme_sans_doublon(), moniteurs(), NB_VALEURS, nom_du_peripherique() (+3 more)

### Community 93 - "param"
Cohesion: 0.33
Nodes (14): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero() (+6 more)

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

### Community 98 - "Partage"
Cohesion: 0.16
Nodes (10): EntreeAudio, executer(), flux_cpal(), Instantane, ouvrir(), ouvrir_pulse(), ouvrir_sortie_systeme(), Partage (+2 more)

### Community 99 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

### Community 101 - "ParamValue"
Cohesion: 0.19
Nodes (8): ParamValue, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 102 - "afficher"
Cohesion: 0.09
Nodes (27): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+19 more)

### Community 103 - "History"
Cohesion: 0.14
Nodes (10): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), History, Origin (+2 more)

### Community 104 - "Serveur MCP de Projekt (v3)"
Cohesion: 0.13
Nodes (14): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Configuration de Claude Code, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`), Lancement, Modifications et annulation (+6 more)

### Community 105 - "decode_message"
Cohesion: 0.31
Nodes (11): Arg, B, D, F, H, I, S, decode_message() (+3 more)

### Community 106 - "pulse.rs"
Cohesion: 0.12
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 107 - "super"
Cohesion: 0.27
Nodes (3): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode

### Community 108 - "rendre"
Cohesion: 0.47
Nodes (7): l_exemple_retroaction_montre_des_trainees(), la_demo_se_rend_sans_fenetre(), rendre(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis()

### Community 109 - "operateurs/texture_particules.rs"
Cohesion: 0.26
Nodes (12): COMMUN, emission_depuis_une_texture_blanche_remplit(), emission_depuis_une_texture_noire_n_emet_rien(), l_etat_persiste_d_une_image_a_l_autre(), l_explosion_emet_une_rafale(), lier_emission(), lumineux(), mesure_un_million_de_particules_en_1080p() (+4 more)

### Community 112 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 115 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.10
Nodes (13): bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), FrameFormat, Nv12, Rgba, Yuv16 (+5 more)

### Community 117 - "registry.rs"
Cohesion: 0.33
Nodes (3): CadrageEntree, EnregistrementNoeud, definir_noeud!

### Community 119 - "TextureNoeud"
Cohesion: 0.21
Nodes (9): creer_texture(), EtatNoeud, texture_de(), TextureNoeud, FORMAT_CHAMP, FormatTexture, Rgba16Float, Rgba8 (+1 more)

### Community 120 - "Source"
Cohesion: 0.38
Nodes (7): est_moniteur(), Source, source_de(), Entree, EntreeDefaut, Moniteur, SortieSysteme

### Community 121 - "projekt-link-sim.rs"
Cohesion: 0.29
Nodes (3): BPM, main(), NOTES

### Community 122 - "Nœud Datamosh"
Cohesion: 0.29
Nodes (6): Nœud Datamosh, Paramètres (tous modulables), Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "ParamKind"
Cohesion: 0.25
Nodes (8): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 124 - "Bruit"
Cohesion: 0.40
Nodes (3): Bruit, valeur_au_point(), bruit()

### Community 125 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 126 - "HoteMemoire"
Cohesion: 0.11
Nodes (8): annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, png_borne(), ResultatHistorique, HoteMemoire, HoteSansAbleton

### Community 127 - "Niveaux"
Cohesion: 0.40
Nodes (3): Niveaux, .ENTREES, .FRAGMENT

### Community 128 - "crate"
Cohesion: 0.09
Nodes (22): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), chaque_mode_donne_la_couleur_attendue(), DESSOUS (+14 more)

### Community 129 - "DecalageChromatique"
Cohesion: 0.40
Nodes (3): DecalageChromatique, .ENTREES, .FRAGMENT

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "Masque"
Cohesion: 0.40
Nodes (3): Masque, .ENTREES, .FRAGMENT

### Community 132 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

### Community 135 - "Onglet"
Cohesion: 0.67
Nodes (3): Onglet, Editeur, Visionneuse

## Knowledge Gaps
- **506 isolated node(s):** `projekt-v3`, `AUTOSAVE`, `Editeur`, `Visionneuse`, `Nouveau` (+501 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 836 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **41 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `crate`, `Vue`, `app.rs`, `ajouter`, `Operateur`, `projekt-graph/src/tests.rs`, `moteur`, `Engine`, `graph.rs`, `GraphError`, `Contexte<'a>`, `ParamDef`, `operateurs/texture_datamosh.rs`, `src/outils.rs`, `courbes.rs`, `Act`, `App`, `time`, `src/composant.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `Contexte`, `path`, `projekt-mcp/src/lib.rs`, `src/mcp.rs`, `Command`, `NoeudCanaux`, `operateurs/texture_video.rs`, `projekt-engine/src/lib.rs`, `.signaler`, `param`, `operateurs/canaux_declencheur.rs`, `operateurs/canaux_lissage.rs`, `ParamValue`, `afficher`, `History`, `super`, `operateurs/texture_particules.rs`, `TextureNoeud`, `operateurs/canaux_horloge.rs`, `HoteMemoire`?**
  _High betweenness centrality (0.215) - this node is a cross-community bridge._
- **Are the 95 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 95 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `AUTOSAVE`, `Editeur` to the rest of the system?**
  _506 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `ajouter` be split into smaller, more focused modules?**
  _Cohesion score 0.10452961672473868 - nodes in this community are weakly interconnected._
- **Why does `Contexte` connect `Contexte` to `DecalageChromatique`, `Masque`, `Uniformes`, `Operateur`, `Particules`, `Video`, `Contexte<'a>`, `operateurs/texture_datamosh.rs`, `operateurs/texture_glsl.rs`, `operateur.rs`, `state.rs`, `NodeId`, `Params`, `AnalyseAudio`, `Image`, `Flou`, `TextureNoeud`, `Bruit`, `Niveaux`?**
  _High betweenness centrality (0.064) - this node is a cross-community bridge._
- **Are the 80 inferred relationships involving `param()` (e.g. with `filtre_de_note_et_de_slot()` and `montage()`) actually correct?**
  _`param()` has 80 INFERRED edges - model-reasoned connections that need verification._
- **Should `Vue` be split into smaller, more focused modules?**
  _Cohesion score 0.09142857142857143 - nodes in this community are weakly interconnected._
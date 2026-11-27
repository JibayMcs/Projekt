# Graph Report - rangement-automatique-et-mise-en-page-de  (2026-11-27)

## Corpus Check
- 198 files · ~247,171 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 25 file(s) not represented in the graph (top: .essai 12, .projekt 6, (none) 4)

## Summary
- 2966 nodes · 6913 edges · 175 communities (122 shown, 53 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 426 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `328f848c`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- param
- NodeId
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
- decoder.rs
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- VideoDecoder
- noeuds/texture_particules.rs
- operateurs/texture_datamosh.rs
- operateurs/texture_glsl.rs
- queue.rs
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
- EngineError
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
- registry.rs
- projekt-mcp/src/lib.rs
- src/mcp.rs
- projekt-link-core
- check-rust.sh
- test-plugin.sh
- Lecteur
- Ring<T>
- server.rs
- apercus.rs
- Command
- rendu3d.rs
- TypeLiaison
- projekt-link/src/master.rs
- vue.rs
- Vue
- operateurs/texture_video.rs
- ajouter_parametres_camera
- AnalyseAudio
- Projekt Link (plugin VST3)
- operateurs/texture_shader.rs
- liaison.rs
- service.rs
- rangement.rs
- launch.rs
- Image
- recherche.rs
- operateurs/canaux_lissage.rs
- Partage
- Version 2 : pilotage, capture et export du clip
- Requete
- ParamValue
- ecrans.rs
- History
- Serveur MCP de Projekt (v3)
- decode_message
- super
- essai-gui.sh
- operateurs/texture_particules.rs
- .enregistrer
- .mcp.json
- operateurs/texture_image.rs
- projekt-engine/src/lib.rs
- Registry
- .resoudre_sortie_texture
- projekt-video/src/lib.rs
- HoteMcp
- Flou
- construire
- Bruit
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- Contours
- crate
- operateurs/canaux_horloge.rs
- HoteMemoire
- noeud.py
- ajouter
- Composite
- Médias des exemples v3
- groupe
- PortType
- HoteSansAbleton
- noeuds/ableton_notes.rs
- PipelineRendu3d
- noeuds/audio_analyse.rs
- noeuds/sortie_ecran.rs
- noeuds/ableton_transport.rs
- rendre
- composant_sortie.rs
- noeuds/ableton_presence.rs
- noeuds/ableton_niveau.rs
- noeuds/canaux_bruit.rs
- noeuds/canaux_constante.rs
- noeuds/texture_image.rs
- noeuds/texture_datamosh.rs
- noeuds/texture_incrustation_couleur.rs
- noeuds/canaux_lissage.rs
- ConfigRendu3d
- noeuds/texture_incrustation_luminance.rs
- noeuds/texture_carte_couleurs.rs
- noeuds/texture_transformation.rs
- noeuds/texture_degrade.rs
- operateurs/ableton_notes.rs
- noeuds/texture_glsl.rs
- noeuds/texture_mix.rs
- noeuds/texture_masque.rs
- noeuds/texture_niveaux.rs
- gpu.rs
- Commande
- Bruit
- noeuds/texture_seuil.rs
- noeuds/texture_shader.rs
- Niveaux
- Seuil
- Particules
- noeuds/canaux_declencheur.rs
- noeuds/composant.rs
- noeuds/texture_bruit.rs
- noeuds/texture_composite.rs
- noeuds/texture_contours.rs
- noeuds/texture_couleur.rs
- noeuds/texture_flou.rs
- noeuds/texture_retroaction.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 254 edges
2. `moteur()` - 117 edges
3. `param()` - 98 edges
4. `ajouter()` - 96 edges
5. `App` - 89 edges
6. `Engine` - 73 edges
7. `GraphError` - 72 edges
8. `Command` - 71 edges
9. `History` - 71 edges
10. `NodeKindDef` - 70 edges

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

## Communities (175 total, 53 thin omitted)

### Community 0 - "param"
Cohesion: 0.18
Nodes (21): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero() (+13 more)

### Community 1 - "NodeId"
Cohesion: 0.13
Nodes (13): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+5 more)

### Community 2 - "app.rs"
Cohesion: 0.12
Nodes (18): AUTOSAVE, champs_numeriques(), choix_ecran(), choix_peripherique(), diagnostic(), DialogueComposant, FenetreSortie, g_ajout() (+10 more)

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.05
Nodes (38): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire() (+30 more)

### Community 5 - "Uniformes"
Cohesion: 0.04
Nodes (27): DecalageChromatique, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT, Deplacement, .ENTREES, .FRAGMENT (+19 more)

### Community 6 - "Operateur"
Cohesion: 0.05
Nodes (25): creer_par_defaut(), fabrique(), FabriqueOperateur, fabriques(), operateur!, Operateur, Resultat, Canaux (+17 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (27): main(), audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control() (+19 more)

### Community 8 - "cli.rs"
Cohesion: 0.18
Nodes (11): AIDE, analyser(), IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), lancer(), position_analysee(), rendre_a_position() (+3 more)

### Community 9 - "projet.rs"
Cohesion: 0.07
Nodes (35): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), annuler_jusqu_a_l_etat_enregistre_rend_non_modifie() (+27 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.12
Nodes (25): add(), aller_retour(), c(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), connect(), liaison_commandes_et_inverses(), liaison_cycle_refuse_et_ordre_d_evaluation() (+17 more)

### Community 11 - "moteur"
Cohesion: 0.10
Nodes (37): avec_figer_a_zero_la_sortie_est_l_entree(), montage(), reinitialiser_reinjecte_l_image_cle(), sans_entree_mouvement_le_noeud_estime_le_mouvement_et_fonctionne(), bruit_dont_l_echelle_est_liee_a_un_lfo(), bruit_varie_dans_l_image(), canal_absent_valeur_de_base_et_avertissement(), chaque_format_de_noeud_a_les_usages_que_wgpu_accepte() (+29 more)

### Community 12 - "emitter.rs"
Cohesion: 0.16
Nodes (17): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+9 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.15
Nodes (4): plein_ecran!, OperateurPleinEcran, passe(), PipelinePleinEcran

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.09
Nodes (3): Engine, canal(), rouge()

### Community 16 - "graph.rs"
Cohesion: 0.08
Nodes (21): Ableton, .SCENES_MAX, check_pos(), Commentaire, CommentId, GenreCommentaire, Cadre, Note (+13 more)

### Community 17 - "resolution.rs"
Cohesion: 0.10
Nodes (14): MODEL_VERSION, COTE_MAX, ModeResolution, Fixee, Heritee, Projet, PARAM_FORMAT, PARAM_HAUTEUR (+6 more)

### Community 18 - "decoder.rs"
Cohesion: 0.13
Nodes (11): champ_mouvement(), choisir_format(), compacter(), empaqueter_natif(), init_ffmpeg(), matrice_de(), Natif, nv12_depuis_yuv420() (+3 more)

### Community 19 - "sender.rs"
Cohesion: 0.12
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
Cohesion: 0.13
Nodes (11): codec_supporte(), creer_peripherique(), DecoderOptions, err(), hw_params(), VideoDecoder, VideoError, AcceleraterInconnu (+3 more)

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.15
Nodes (16): avec_figer_a_un_et_un_mouvement_constant_l_image_accumulee_se_deplace(), Champ, COPIE, Datamosh, encoder_estimation(), ESTIMATION, l_estimation_gpu_retrouve_une_translation_connue(), lire_rgba16f() (+8 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.13
Nodes (11): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+3 more)

### Community 27 - "queue.rs"
Cohesion: 0.18
Nodes (8): note_poussee(), setup(), channel(), Consumer, Consumer<T>, entre_threads(), Producer<T>, Ring

### Community 28 - "HwBackend"
Cohesion: 0.16
Nodes (9): accelerateur(), nom_accelerateur(), ordre_auto(), HwBackend, Aucun, Auto, Cuda, D3d11va (+1 more)

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "serveur.rs"
Cohesion: 0.13
Nodes (9): demarrer(), HOTES_AUTORISES, les_hotes_et_origines_etrangers_sont_refuses(), ORIGINES_AUTORISEES, PORT_DEFAUT, port_depuis(), port_par_defaut(), ServeurMcp (+1 more)

### Community 31 - "src/outils.rs"
Cohesion: 0.13
Nodes (16): ArrangeNodesParams, CanauxParams, CreateShaderParams, DELAI_REPONSE, EnregistrerParams, HistoriqueParams, inattendu(), json_erreur() (+8 more)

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
Cohesion: 0.11
Nodes (12): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique, creer_texture(), usages_noeud(), TextureNoeud (+4 more)

### Community 36 - "Video"
Cohesion: 0.18
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

### Community 37 - "state.rs"
Cohesion: 0.08
Nodes (22): Attack, beat_bar_pulse(), decay(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), frac(), HeldNote (+14 more)

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "projekt-app/src/master.rs"
Cohesion: 0.10
Nodes (19): chemin_relatif_valide(), dossier(), Effet, PleinEcran, Scene, l_indicateur_montre_le_tempo_les_slots_et_les_notes(), la_scene_vient_de_la_table_relative_au_projet(), le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet() (+11 more)

### Community 40 - "2. L'opérateur (projekt-engine)"
Cohesion: 0.12
Nodes (15): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Annexe : le nœud Particules (`texture.particules`), Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Compute et 3D : passes avancées (+7 more)

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.09
Nodes (22): AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black, Capture, Export, ExportCancel (+14 more)

### Community 43 - "Act"
Cohesion: 0.07
Nodes (32): Act, Aide, AjouterCommentaire, Annuler, BasculerSortie, Cadrer, ChoisirEcran, Coller (+24 more)

### Community 44 - "Emitter"
Cohesion: 0.21
Nodes (10): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, Emitter, setup_master(), to_i16() (+2 more)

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
Cohesion: 0.13
Nodes (12): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND, EngineError, Adaptateur, Graphe (+4 more)

### Community 49 - "theme.rs"
Cohesion: 0.06
Nodes (41): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+33 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.10
Nodes (10): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+2 more)

### Community 51 - "App"
Cohesion: 0.12
Nodes (6): ajuster(), App, l_image_est_ajustee_sans_deformation(), Onglet, Editeur, Visionneuse

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "Graph"
Cohesion: 0.14
Nodes (5): est_kind_port(), Graph, un_composant_exporte_puis_importe_est_une_copie_independante(), Node, PortRef

### Community 54 - "time"
Cohesion: 0.10
Nodes (28): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+20 more)

### Community 55 - "Params"
Cohesion: 0.08
Nodes (19): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, avancer() (+11 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.10
Nodes (24): ajout(), contenu(), deconnecter(), exemple(), exposer_et_masquer_un_parametre_s_annulent(), EXTENSION, FichierComposant, FORMAT_FICHIER (+16 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.09
Nodes (34): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3 (+26 more)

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
Cohesion: 0.11
Nodes (11): Contexte, Entree, camera(), CHAMPS, EN_TETE, grille(), LIAISONS, Couleur (+3 more)

### Community 70 - "registry.rs"
Cohesion: 0.22
Nodes (4): CadrageEntree, EnregistrementNoeud, definir_noeud!, PortDef

### Community 71 - "projekt-mcp/src/lib.rs"
Cohesion: 0.11
Nodes (18): canal(), ErreurNoeud, Hote, Message, Pont, RapportErreurs, repondre(), Reponse (+10 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.22
Nodes (13): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), hote(), la_valeur_d_un_parametre_passe_par_history(), lancer(), Mcp, projet_vide(), SANS_GPU (+5 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "Lecteur"
Cohesion: 0.09
Nodes (19): StreamInfo, CAPACITE_FILE, Commande, Chercher, DEPART_DECALE, Envoi, Arret, Interrompu (+11 more)

### Community 78 - "server.rs"
Cohesion: 0.13
Nodes (11): handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages(), reponse_status_au_master() (+3 more)

### Community 79 - "apercus.rs"
Cohesion: 0.11
Nodes (9): Apercus, ECHANTILLONS_MAX, FORMAT_MINIATURE, LARGEUR_MIN, largeur_miniature(), Miniature, Reducteur, Reduction (+1 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (34): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+26 more)

### Community 81 - "rendu3d.rs"
Cohesion: 0.16
Nodes (11): tampon(), Camera, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran(), multiplier(), normaliser(), produit_scalaire(), produit_vectoriel() (+3 more)

### Community 82 - "TypeLiaison"
Cohesion: 0.11
Nodes (10): PipelineCompute, un_compute_ecrit_une_texture_puis_un_autre_la_relit(), TypeLiaison, Echantillonneur, Stockage, Texture, TextureFiltrable, TextureStockage (+2 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 84 - "vue.rs"
Cohesion: 0.11
Nodes (21): AnimationVue, bandeau_erreur(), borner(), cadre_apercu(), des_crans_successifs_s_additionnent_et_le_zoom_reste_borne(), la_premiere_vue_est_acceptee_telle_quelle(), le_glisser_n_est_pas_retarde(), menu_ajout() (+13 more)

### Community 85 - "Vue"
Cohesion: 0.18
Nodes (4): cle_survol(), etiquette_port(), info_port(), Vue

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.17
Nodes (23): ATTENTE_CALE, CONVERSION, dossier(), ecart_par_blocs(), ffmpeg_ok(), FRAGMENT, FRAGMENT_16, H264_8 (+15 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.32
Nodes (4): ajouter_parametres_camera(), definition(), definition(), definition()

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 90 - "operateurs/texture_shader.rs"
Cohesion: 0.12
Nodes (8): ADAPTATEUR_EFFET, ENTREES, PREAMBULE_SHADER, Shader, source_shader(), utilise_le_temps(), entete(), OperateurPleinEcran<T>

### Community 91 - "liaison.rs"
Cohesion: 0.24
Nodes (7): est_liable(), ligne(), resume(), source_canal(), sources(), texte_valeur(), sans_slot_ni_transport_l_indicateur_attend()

### Community 92 - "service.rs"
Cohesion: 0.10
Nodes (21): NOMS_CANAUX, actualiser_peripheriques(), BLOCS_EN_ATTENTE, CACHE_PERIPHERIQUES, CachePeripheriques, composer_liste(), DELAI_PERIPHERIQUES, est_moniteur() (+13 more)

### Community 93 - "rangement.rs"
Cohesion: 0.20
Nodes (19): ajoute(), APERCU, BALAYAGES, chaine_rangee_de_gauche_a_droite_sans_recouvrement(), commande_positions(), croisements(), disposition(), ECART_COLONNES (+11 more)

### Community 94 - "launch.rs"
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 95 - "Image"
Cohesion: 0.22
Nodes (5): resoudre_chemin(), Chargee, Dessin, empreinte(), Image

### Community 96 - "recherche.rs"
Cohesion: 0.17
Nodes (15): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+7 more)

### Community 97 - "operateurs/canaux_lissage.rs"
Cohesion: 0.57
Nodes (5): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), passe_bas_premier_ordre()

### Community 98 - "Partage"
Cohesion: 0.17
Nodes (10): EntreeAudio, executer(), flux_cpal(), Instantane, ouvrir(), ouvrir_pulse(), ouvrir_sortie_systeme(), Partage (+2 more)

### Community 99 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

### Community 100 - "Requete"
Cohesion: 0.18
Nodes (11): Requete, Ableton, Annuler, Appliquer, Canaux, Enregistrer, Erreurs, Graphe (+3 more)

### Community 101 - "ParamValue"
Cohesion: 0.08
Nodes (13): valeur_liee(), Params<'a>, parametre_type(), parametres_communs(), ParamDef, ParamValue, Bool, Couleur (+5 more)

### Community 102 - "ecrans.rs"
Cohesion: 0.09
Nodes (20): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+12 more)

### Community 103 - "History"
Cohesion: 0.17
Nodes (13): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie(), decalage_anime_change_l_image(), deux_couleurs() (+5 more)

### Community 104 - "Serveur MCP de Projekt (v3)"
Cohesion: 0.13
Nodes (14): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Configuration de Claude Code, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`), Lancement, Modifications et annulation (+6 more)

### Community 105 - "decode_message"
Cohesion: 0.31
Nodes (11): Arg, B, D, F, H, I, S, decode_message() (+3 more)

### Community 107 - "super"
Cohesion: 0.17
Nodes (5): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode, CONTINUS, DELAI_NOUVEL_ESSAI

### Community 108 - "essai-gui.sh"
Cohesion: 0.41
Nodes (11): capturer(), cran(), echec(), echo_etape(), jouer(), journal(), localiser(), essai-gui.sh script (+3 more)

### Community 109 - "operateurs/texture_particules.rs"
Cohesion: 0.26
Nodes (12): COMMUN, emission_depuis_une_texture_blanche_remplit(), emission_depuis_une_texture_noire_n_emet_rien(), l_etat_persiste_d_une_image_a_l_autre(), l_explosion_emet_une_rafale(), lier_emission(), lumineux(), mesure_un_million_de_particules_en_1080p() (+4 more)

### Community 110 - ".enregistrer"
Cohesion: 0.33
Nodes (4): Dialogue, Remplacement, Nouveau, Ouvrir

### Community 112 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 113 - "projekt-engine/src/lib.rs"
Cohesion: 0.33
Nodes (3): EtatNoeud, EvalReport, texture_de()

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.10
Nodes (13): bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), FrameFormat, Nv12, Rgba, Yuv16 (+5 more)

### Community 117 - "HoteMcp"
Cohesion: 0.17
Nodes (7): etat_ableton(), HoteMcp, annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, ResultatHistorique

### Community 121 - "Banc d'essai visuel de l'éditeur"
Cohesion: 0.12
Nodes (15): Aides d'essai de l'application, Aperçus, Apparence de l'éditeur (palette, catégories, ports), Banc d'essai visuel de l'éditeur, Format du scénario, Limites, Mesures, Prérequis (+7 more)

### Community 122 - "Nœud Datamosh"
Cohesion: 0.29
Nodes (6): Nœud Datamosh, Paramètres (tous modulables), Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "Contours"
Cohesion: 0.33
Nodes (3): Contours, .ENTREES, .FRAGMENT

### Community 124 - "crate"
Cohesion: 0.09
Nodes (22): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), chaque_mode_donne_la_couleur_attendue(), DESSOUS (+14 more)

### Community 125 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 126 - "HoteMemoire"
Cohesion: 0.13
Nodes (7): sortie_par_defaut(), CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux(), png_borne(), HoteMemoire

### Community 128 - "ajouter"
Cohesion: 0.13
Nodes (27): sans_peripherique_l_erreur_est_signalee_et_reessayee(), bord_detecte_et_fond_ailleurs(), bord_vertical(), lignes_de_niveau_couvrent_une_partie_de_l_image(), degrade(), directionnel_separe_rouge_et_bleu(), radial_laisse_une_couleur_uniforme_inchangee(), glsl_invalide_garde_la_derniere_image_valide() (+19 more)

### Community 129 - "Composite"
Cohesion: 0.40
Nodes (3): Composite, .ENTREES, .FRAGMENT

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "groupe"
Cohesion: 0.17
Nodes (8): disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture, TextureStockage, Uniforme

### Community 132 - "PortType"
Cohesion: 0.17
Nodes (10): nom_type(), entier_du_type(), noeud_structurel(), type_depuis_entier(), TYPES, PortType, Canaux, Geometrie (+2 more)

### Community 135 - "PipelineRendu3d"
Cohesion: 0.18
Nodes (3): Cible3d, Dessin, PipelineRendu3d

### Community 139 - "rendre"
Cohesion: 0.47
Nodes (7): l_exemple_retroaction_montre_des_trainees(), la_demo_se_rend_sans_fenetre(), rendre(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis()

### Community 154 - "operateurs/ableton_notes.rs"
Cohesion: 0.56
Nodes (7): assert_proche(), canal(), enveloppe_monte_tient_et_redescend(), filtre_de_note_et_de_slot(), frappe_decroit_meme_si_la_note_est_tenue(), montage(), sans_etat_ableton_valeurs_neutres()

### Community 160 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

### Community 161 - "Bruit"
Cohesion: 0.40
Nodes (3): Bruit, valeur_au_point(), bruit()

### Community 164 - "Niveaux"
Cohesion: 0.40
Nodes (3): Niveaux, .ENTREES, .FRAGMENT

### Community 165 - "Seuil"
Cohesion: 0.40
Nodes (3): Seuil, .ENTREES, .FRAGMENT

## Knowledge Gaps
- **541 isolated node(s):** `projekt-v3`, `LARGEUR_MIN`, `ECHANTILLONS_MAX`, `SHADER`, `Reduction` (+536 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 897 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **53 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `param`, `ajouter`, `app.rs`, `PortType`, `HoteSansAbleton`, `Operateur`, `projet.rs`, `projekt-graph/src/tests.rs`, `moteur`, `Engine`, `graph.rs`, `GraphError`, `Contexte<'a>`, `operateurs/texture_datamosh.rs`, `operateurs/ableton_notes.rs`, `Act`, `EngineError`, `theme.rs`, `App`, `Graph`, `time`, `src/composant.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `Contexte`, `projekt-mcp/src/lib.rs`, `apercus.rs`, `Command`, `vue.rs`, `Vue`, `operateurs/texture_video.rs`, `liaison.rs`, `rangement.rs`, `recherche.rs`, `operateurs/canaux_lissage.rs`, `Requete`, `ParamValue`, `ecrans.rs`, `History`, `.signaler`, `super`, `operateurs/texture_particules.rs`, `projekt-engine/src/lib.rs`, `.resoudre_sortie_texture`, `HoteMcp`, `crate`, `operateurs/canaux_horloge.rs`, `HoteMemoire`?**
  _High betweenness centrality (0.183) - this node is a cross-community bridge._
- **Are the 95 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 95 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `LARGEUR_MIN`, `ECHANTILLONS_MAX` to the rest of the system?**
  _541 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `NodeId` be split into smaller, more focused modules?**
  _Cohesion score 0.12561576354679804 - nodes in this community are weakly interconnected._
- **Why does `App` connect `App` to `NodeId`, `app.rs`, `ecrans.rs`, `projekt-app/src/master.rs`, `projet.rs`, `.signaler`, `Act`, `super`, `.enregistrer`, `apercus.rs`, `Engine`, `theme.rs`, `server.rs`, `vue.rs`, `sync.rs`?**
  _High betweenness centrality (0.060) - this node is a cross-community bridge._
- **Are the 80 inferred relationships involving `param()` (e.g. with `filtre_de_note_et_de_slot()` and `montage()`) actually correct?**
  _`param()` has 80 INFERRED edges - model-reasoned connections that need verification._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.125 - nodes in this community are weakly interconnected._
# Graph Report - correctifs-couture-du-relief-video-en-sn  (2026-11-27)

## Corpus Check
- 198 files · ~249,692 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 27 file(s) not represented in the graph (top: .essai 12, .projekt 7, (none) 4)

## Summary
- 2998 nodes · 7001 edges · 171 communities (119 shown, 52 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 427 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `ba020dfe`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- operateurs/canaux_maths.rs
- courbes.rs
- .new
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
- LinkSnapshot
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
- operateurs/ableton_notes.rs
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
- tests/mcp.rs
- apercus.rs
- Command
- super
- TypeLiaison
- projekt-link/src/master.rs
- Vue
- time
- operateurs/texture_video.rs
- ajouter_parametres_camera
- Phase
- Projekt Link (plugin VST3)
- operateurs/texture_shader.rs
- afficher
- service.rs
- rangement.rs
- launch.rs
- Image
- NoeudCanaux
- operateurs/canaux_lissage.rs
- Partage
- queue.rs
- Requete
- ParamValue
- ecrans.rs
- operateurs/canaux_declencheur.rs
- Serveur MCP de Projekt (v3)
- .traiter
- operateurs/texture_flou.rs
- operateurs/audio_analyse.rs
- essai-gui.sh
- param
- .mcp.json
- operateurs/texture_image.rs
- Ui
- Registry
- .links
- projekt-video/src/lib.rs
- History
- Flou
- construire
- state.rs
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- TamponCode
- crate
- SlotSnapshot
- HoteMemoire
- noeud.py
- lier
- Banc
- Médias des exemples v3
- liaison.rs
- app.rs
- Params<'a>
- ParamKind
- .show_input
- noeuds/audio_analyse.rs
- noeuds/sortie_ecran.rs
- noeuds/ableton_transport.rs
- Bruit
- .snapshot
- .show_graph_menu
- noeuds/ableton_niveau.rs
- operateurs/canaux_horloge.rs
- noeuds/canaux_constante.rs
- Deplacement
- Niveaux
- AnalyseAudio
- operateurs/texture_masque.rs
- noeuds/ableton_macros.rs
- noeuds/texture_incrustation_luminance.rs
- noeuds/texture_carte_couleurs.rs
- noeuds/texture_transformation.rs
- noeuds/texture_degrade.rs
- noeuds/canaux_horloge.rs
- noeuds/texture_glsl.rs
- composant_entree.rs
- noeuds/texture_masque.rs
- noeuds/texture_niveaux.rs
- gpu.rs
- Commande
- noeuds/texture_decalage_chromatique.rs
- noeuds/texture_seuil.rs
- noeuds/texture_shader.rs
- noeuds/texture_recadrage.rs
- noeuds/texture_video.rs
- Particules
- noeuds/canaux_declencheur.rs
- noeuds/composant.rs
- noeuds/texture_bruit.rs
- noeuds/texture_couleur.rs

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 257 edges
2. `moteur()` - 117 edges
3. `param()` - 98 edges
4. `ajouter()` - 96 edges
5. `App` - 90 edges
6. `Engine` - 74 edges
7. `GraphError` - 72 edges
8. `History` - 72 edges
9. `Command` - 71 edges
10. `NodeKindDef` - 70 edges

## Surprising Connections (you probably didn't know these)
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `ableton_simule()` --references--> `Incoming`  [EXTRACTED]
  crates/projekt-engine/src/tests.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`

## Communities (171 total, 52 thin omitted)

### Community 0 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 1 - "courbes.rs"
Cohesion: 0.19
Nodes (11): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+3 more)

### Community 2 - ".new"
Cohesion: 0.28
Nodes (7): champs_numeriques(), choix_ecran(), choix_peripherique(), diagnostic(), libelle_param(), selecteur_noeud(), widget_param()

### Community 3 - "StatusShared"
Cohesion: 0.19
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.17
Nodes (24): appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), create_shader_glsl(), create_shader_wgsl_valide_et_invalide(), describe_capabilities_vient_du_registre(), est_erreur(), get_ableton_disponible_ou_non() (+16 more)

### Community 5 - "Uniformes"
Cohesion: 0.05
Nodes (24): DecalageChromatique, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT, IncrustationCouleur, .ENTREES, .FRAGMENT (+16 more)

### Community 6 - "Operateur"
Cohesion: 0.05
Nodes (24): creer_par_defaut(), fabrique(), FabriqueOperateur, fabriques(), operateur!, Operateur, Resultat, Canaux (+16 more)

### Community 7 - "osc.rs"
Cohesion: 0.06
Nodes (53): msg_niveau(), handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages() (+45 more)

### Community 8 - "cli.rs"
Cohesion: 0.15
Nodes (21): AIDE, analyser(), BPM_SNAPSHOT, DELAI_PREMIERE_IMAGE, IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), l_exemple_retroaction_montre_des_trainees() (+13 more)

### Community 9 - "projet.rs"
Cohesion: 0.07
Nodes (35): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte(), annuler_jusqu_a_l_etat_enregistre_rend_non_modifie() (+27 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.11
Nodes (27): add(), aller_retour(), cadre(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses(), commentaires_serialises_et_anciens_fichiers_lisibles() (+19 more)

### Community 11 - "moteur"
Cohesion: 0.11
Nodes (37): presence_expire_apres_cinq_secondes(), avec_figer_a_zero_la_sortie_est_l_entree(), montage(), reinitialiser_reinjecte_l_image_cle(), sans_entree_mouvement_le_noeud_estime_le_mouvement_et_fonctionne(), glsl_invalide_garde_la_derniere_image_valide(), ajouter(), bruit_dont_l_echelle_est_liee_a_un_lfo() (+29 more)

### Community 12 - "emitter.rs"
Cohesion: 0.16
Nodes (19): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+11 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.11
Nodes (8): Entree, plein_ecran!, OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.14
Nodes (14): Capture, Côté Projekt, Deux plugins dans le même binaire, Export hors ligne, Identification, Messages, Messages plugin vers Projekt, Messages Projekt vers plugin (+6 more)

### Community 15 - "Engine"
Cohesion: 0.05
Nodes (19): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND, Engine, EngineError, Adaptateur (+11 more)

### Community 16 - "graph.rs"
Cohesion: 0.07
Nodes (19): Edition, EtatCommentaires, Ableton, .SCENES_MAX, check_pos(), Commentaire, CommentId, GenreCommentaire (+11 more)

### Community 17 - "resolution.rs"
Cohesion: 0.10
Nodes (14): MODEL_VERSION, COTE_MAX, ModeResolution, Fixee, Heritee, Projet, PARAM_FORMAT, PARAM_HAUTEUR (+6 more)

### Community 18 - "decoder.rs"
Cohesion: 0.13
Nodes (11): compacter(), empaqueter_natif(), matrice_de(), Natif, nv12_depuis_yuv420(), yuv420_4k(), yuv420_8_bits_4k_se_reconstitue_en_nv12_sans_changer_les_valeurs(), Matrice (+3 more)

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (10): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, POLL, recv() (+2 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.19
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 23 - "VideoDecoder"
Cohesion: 0.09
Nodes (16): choisir_format(), codec_supporte(), creer_peripherique(), DecoderOptions, err(), hw_params(), init_ffmpeg(), ordre_auto() (+8 more)

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.13
Nodes (18): avec_figer_a_un_et_un_mouvement_constant_l_image_accumulee_se_deplace(), bruit(), Champ, COPIE, Datamosh, encoder_estimation(), ESTIMATION, FORMAT_CHAMP (+10 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.13
Nodes (11): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+3 more)

### Community 27 - "pulse.rs"
Cohesion: 0.12
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 28 - "HwBackend"
Cohesion: 0.18
Nodes (8): accelerateur(), nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "serveur.rs"
Cohesion: 0.11
Nodes (13): lancer(), lancer_avec_reveil(), Mcp, demarrer(), demarrer_avec_reveil(), HOTES_AUTORISES, les_hotes_et_origines_etrangers_sont_refuses(), ORIGINES_AUTORISEES (+5 more)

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
Nodes (14): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique, creer_texture(), usages_noeud(), format_wgpu() (+6 more)

### Community 36 - "Video"
Cohesion: 0.16
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

### Community 37 - "LinkSnapshot"
Cohesion: 0.15
Nodes (5): decay(), frac(), LinkSnapshot, secs(), TransportSnapshot

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "projekt-app/src/master.rs"
Cohesion: 0.13
Nodes (11): chemin_relatif_valide(), dossier(), l_indicateur_montre_le_tempo_les_slots_et_les_notes(), lire_scene(), MESSAGE_CAPTURE, message_erreur_liaison(), Resume, SlotActif (+3 more)

### Community 40 - "2. L'opérateur (projekt-engine)"
Cohesion: 0.12
Nodes (15): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Annexe : le nœud Particules (`texture.particules`), Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Compute et 3D : passes avancées (+7 more)

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.07
Nodes (25): BPM, main(), NOTES, AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black (+17 more)

### Community 43 - "Act"
Cohesion: 0.07
Nodes (32): Act, Aide, AjouterCommentaire, Annuler, BasculerSortie, Cadrer, ChoisirEcran, Coller (+24 more)

### Community 44 - "Emitter"
Cohesion: 0.18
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

### Community 48 - "vue.rs"
Cohesion: 0.15
Nodes (13): AnimationVue, borner(), des_crans_successifs_s_additionnent_et_le_zoom_reste_borne(), la_premiere_vue_est_acceptee_telle_quelle(), le_glisser_n_est_pas_retarde(), style_editeur(), un_cadrage_impose_est_anime_vers_la_cible_bornee(), un_zoom_a_la_molette_est_anime_et_garde_le_point_sous_le_curseur() (+5 more)

### Community 49 - "theme.rs"
Cohesion: 0.10
Nodes (26): ACCENT, appliquer(), AVERTISSEMENT, BORD, BORD_NOEUD, CATEGORIES, couleur_categorie(), couleur_port() (+18 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.06
Nodes (18): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+10 more)

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.12
Nodes (15): contenu(), deconnecter(), est_kind_port(), exposer_et_masquer_un_parametre_s_annulent(), FichierComposant, Graph, grouper_puis_degrouper_rend_le_graphe_identique(), remapper_references() (+7 more)

### Community 54 - "operateurs/ableton_notes.rs"
Cohesion: 0.22
Nodes (19): assert_proche(), canal(), enveloppe_monte_tient_et_redescend(), filtre_de_note_et_de_slot(), frappe_decroit_meme_si_la_note_est_tenue(), montage(), sans_etat_ableton_valeurs_neutres(), assert_proche() (+11 more)

### Community 55 - "Params"
Cohesion: 0.07
Nodes (15): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, Camera3d (+7 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.09
Nodes (28): nom_type(), ajout(), entier_du_type(), exemple(), EXTENSION, FORMAT_FICHIER, KIND_COMPOSANT, KIND_ENTREE (+20 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.12
Nodes (26): appliquer_commandes(), CommandeMcp, AjouterNoeud, Delier, DelierModulation, DeplacerNoeud, LierModulation, RangerNoeuds (+18 more)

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
Cohesion: 0.09
Nodes (13): Contexte, Constante, parser_canaux(), camera(), CHAMPS, EN_TETE, grille(), Composite (+5 more)

### Community 70 - "registry.rs"
Cohesion: 0.33
Nodes (3): CadrageEntree, EnregistrementNoeud, definir_noeud!

### Community 71 - "projekt-mcp/src/lib.rs"
Cohesion: 0.11
Nodes (18): canal(), ErreurNoeud, Hote, Message, Pont, RapportErreurs, repondre(), Reponse (+10 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.17
Nodes (22): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), dossier_mcp(), EXTENSION_PROJET, hote(), la_valeur_d_un_parametre_passe_par_history(), meme_fichier(), open_project_refuse_un_fichier_qui_n_est_pas_un_projekt() (+14 more)

### Community 73 - "projekt-link-core"
Cohesion: 0.67
Nodes (3): projekt-link, projekt-link-core, projekt_link

### Community 76 - "Lecteur"
Cohesion: 0.09
Nodes (18): CAPACITE_FILE, Commande, Chercher, DEPART_DECALE, Envoi, Arret, Interrompu, Ok (+10 more)

### Community 78 - "tests/mcp.rs"
Cohesion: 0.15
Nodes (3): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario()

### Community 79 - "apercus.rs"
Cohesion: 0.10
Nodes (11): Apercus, ECHANTILLONS_MAX, FORMAT_MINIATURE, hors_de_vue(), LARGEUR_MIN, largeur_miniature(), les_miniatures_hors_de_vue_sont_a_liberer(), Miniature (+3 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (36): Applied, Command, AddComment, AddNode, BindParam, Connect, Disconnect, ExposeParam (+28 more)

### Community 81 - "super"
Cohesion: 0.07
Nodes (16): tampon(), Camera, Cible3d, ConfigRendu3d, Dessin, DispositionSommets, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran() (+8 more)

### Community 82 - "TypeLiaison"
Cohesion: 0.08
Nodes (19): PipelineCompute, un_compute_ecrit_une_texture_puis_un_autre_la_relit(), disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture (+11 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 85 - "time"
Cohesion: 0.19
Nodes (10): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+2 more)

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.17
Nodes (23): ATTENTE_CALE, CONVERSION, dossier(), ecart_par_blocs(), ffmpeg_ok(), FRAGMENT, FRAGMENT_16, H264_8 (+15 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.32
Nodes (4): ajouter_parametres_camera(), definition(), definition(), definition()

### Community 88 - "Phase"
Cohesion: 0.22
Nodes (9): avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien, Relache (+1 more)

### Community 89 - "Projekt Link (plugin VST3)"
Cohesion: 0.18
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 90 - "operateurs/texture_shader.rs"
Cohesion: 0.12
Nodes (8): ADAPTATEUR_EFFET, ENTREES, PREAMBULE_SHADER, Shader, source_shader(), utilise_le_temps(), entete(), OperateurPleinEcran<T>

### Community 91 - "afficher"
Cohesion: 0.16
Nodes (13): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+5 more)

### Community 92 - "service.rs"
Cohesion: 0.10
Nodes (21): NOMS_CANAUX, actualiser_peripheriques(), BLOCS_EN_ATTENTE, CACHE_PERIPHERIQUES, CachePeripheriques, composer_liste(), DELAI_PERIPHERIQUES, est_moniteur() (+13 more)

### Community 93 - "rangement.rs"
Cohesion: 0.20
Nodes (20): ajoute(), APERCU, BALAYAGES, chaine_rangee_de_gauche_a_droite_sans_recouvrement(), commande_positions(), croisements(), disposition(), ECART_COLONNES (+12 more)

### Community 94 - "launch.rs"
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 95 - "Image"
Cohesion: 0.22
Nodes (5): resoudre_chemin(), Chargee, Dessin, empreinte(), Image

### Community 96 - "NoeudCanaux"
Cohesion: 0.39
Nodes (4): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux()

### Community 97 - "operateurs/canaux_lissage.rs"
Cohesion: 0.57
Nodes (5): assert_proche(), canal(), lag_de_descente_distinct_de_la_montee(), lag_de_montee_suit_la_constante_de_temps(), passe_bas_premier_ordre()

### Community 98 - "Partage"
Cohesion: 0.17
Nodes (10): EntreeAudio, executer(), flux_cpal(), Instantane, ouvrir(), ouvrir_pulse(), ouvrir_sortie_systeme(), Partage (+2 more)

### Community 99 - "queue.rs"
Cohesion: 0.24
Nodes (7): channel(), Consumer, Consumer<T>, entre_threads(), Producer, Producer<T>, Ring

### Community 100 - "Requete"
Cohesion: 0.18
Nodes (11): Requete, Ableton, Annuler, Appliquer, Canaux, Enregistrer, Erreurs, Graphe (+3 more)

### Community 101 - "ParamValue"
Cohesion: 0.11
Nodes (11): est_liable(), parametre_type(), ParamDef, ParamValue, Bool, Couleur, Float, Int (+3 more)

### Community 102 - "ecrans.rs"
Cohesion: 0.09
Nodes (20): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+12 more)

### Community 103 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 104 - "Serveur MCP de Projekt (v3)"
Cohesion: 0.13
Nodes (14): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Configuration de Claude Code, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`), Lancement, Modifications et annulation (+6 more)

### Community 105 - ".traiter"
Cohesion: 0.22
Nodes (8): Effet, PleinEcran, Scene, la_scene_vient_de_la_table_relative_au_projet(), le_fondu_au_noir_est_borne_et_ne_touche_pas_le_projet(), le_statut_renvoie_scene_capture_export_et_message(), Pilotage, table()

### Community 106 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 108 - "essai-gui.sh"
Cohesion: 0.41
Nodes (11): capturer(), cran(), echec(), echo_etape(), jouer(), journal(), localiser(), essai-gui.sh script (+3 more)

### Community 109 - "param"
Cohesion: 0.13
Nodes (24): sans_peripherique_l_erreur_est_signalee_et_reessayee(), degrade(), directionnel_separe_rouge_et_bleu(), radial_laisse_une_couleur_uniforme_inchangee(), glsl_valide_rend_une_image(), COMMUN, emission_depuis_une_texture_blanche_remplit(), emission_depuis_une_texture_noire_n_emet_rien() (+16 more)

### Community 112 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 113 - "Ui"
Cohesion: 0.21
Nodes (6): apercu_de_composant(), bandeau_erreur(), cadre_apercu(), MINIATURE, pastille_modulation(), texte_fixe()

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.12
Nodes (10): champ_mouvement(), bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), FrameFormat, Nv12, Rgba (+2 more)

### Community 117 - "History"
Cohesion: 0.29
Nodes (7): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), History

### Community 120 - "state.rs"
Cohesion: 0.22
Nodes (13): beat_bar_pulse(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), LinkState, MACROS, macros_niveau_presence(), MAX_TRACKS (+5 more)

### Community 121 - "Banc d'essai visuel de l'éditeur"
Cohesion: 0.12
Nodes (15): Aides d'essai de l'application, Aperçus, Apparence de l'éditeur (palette, catégories, ports), Banc d'essai visuel de l'éditeur, Format du scénario, Limites, Mesures, Prérequis (+7 more)

### Community 122 - "Nœud Datamosh"
Cohesion: 0.29
Nodes (6): Nœud Datamosh, Paramètres (tous modulables), Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "TamponCode"
Cohesion: 0.31
Nodes (3): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode

### Community 124 - "crate"
Cohesion: 0.09
Nodes (22): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), chaque_mode_donne_la_couleur_attendue(), DESSOUS (+14 more)

### Community 125 - "SlotSnapshot"
Cohesion: 0.20
Nodes (4): Attack, HeldNote, SlotSnapshot, Track

### Community 126 - "HoteMemoire"
Cohesion: 0.09
Nodes (10): etat_ableton(), HoteMcp, annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, EtatGraphe, ResultatHistorique (+2 more)

### Community 128 - "lier"
Cohesion: 0.17
Nodes (16): bord_detecte_et_fond_ailleurs(), bord_vertical(), lignes_de_niveau_couvrent_une_partie_de_l_image(), autre_couleur_reste_opaque_et_inchangee(), inverser_et_masque(), pixel_cle_devient_transparent(), source(), suppression_du_debordement() (+8 more)

### Community 129 - "Banc"
Cohesion: 0.18
Nodes (4): Banc, banc_avec(), le_reveil_est_appele_et_get_graph_dit_projet_et_processus(), undo_refuse_un_geste_de_l_utilisateur_sans_force()

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "liaison.rs"
Cohesion: 0.31
Nodes (6): ligne(), resume(), source_canal(), sources(), texte_valeur(), sans_slot_ni_transport_l_indicateur_attend()

### Community 132 - "app.rs"
Cohesion: 0.09
Nodes (21): ajuster(), AUTOSAVE, Dialogue, DialogueComposant, FenetreSortie, g_ajout(), groupe_de(), GROUPES (+13 more)

### Community 134 - "ParamKind"
Cohesion: 0.25
Nodes (8): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 143 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 145 - "Deplacement"
Cohesion: 0.40
Nodes (3): Deplacement, .ENTREES, .FRAGMENT

### Community 146 - "Niveaux"
Cohesion: 0.40
Nodes (3): Niveaux, .ENTREES, .FRAGMENT

### Community 148 - "operateurs/texture_masque.rs"
Cohesion: 0.83
Nodes (3): couleur(), masque_noir_rend_transparent_et_blanc_opaque(), multiplication_et_inversion()

### Community 160 - "Commande"
Cohesion: 0.33
Nodes (6): Commande, Aide, Info, Interface, Snapshot, Version

## Knowledge Gaps
- **546 isolated node(s):** `projekt-v3`, `LARGEUR_MIN`, `ECHANTILLONS_MAX`, `SHADER`, `Reduction` (+541 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 906 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **52 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `operateurs/canaux_maths.rs`, `courbes.rs`, `.new`, `liaison.rs`, `app.rs`, `lier`, `Operateur`, `.show_input`, `projet.rs`, `projekt-graph/src/tests.rs`, `moteur`, `.snapshot`, `.show_graph_menu`, `Engine`, `graph.rs`, `operateurs/canaux_horloge.rs`, `operateurs/texture_masque.rs`, `GraphError`, `Contexte<'a>`, `operateurs/texture_datamosh.rs`, `Act`, `vue.rs`, `App`, `operateurs/ableton_notes.rs`, `src/composant.rs`, `CommandeMcp`, `presse_papiers.rs`, `sync.rs`, `Contexte`, `projekt-mcp/src/lib.rs`, `apercus.rs`, `Command`, `Vue`, `time`, `operateurs/texture_video.rs`, `afficher`, `rangement.rs`, `NoeudCanaux`, `operateurs/canaux_lissage.rs`, `Requete`, `ParamValue`, `ecrans.rs`, `operateurs/canaux_declencheur.rs`, `operateurs/texture_flou.rs`, `param`, `.ui`, `Ui`, `.links`, `History`, `TamponCode`, `crate`, `HoteMemoire`?**
  _High betweenness centrality (0.172) - this node is a cross-community bridge._
- **Are the 95 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 95 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `LARGEUR_MIN`, `ECHANTILLONS_MAX` to the rest of the system?**
  _546 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `Uniformes` be split into smaller, more focused modules?**
  _Cohesion score 0.05 - nodes in this community are weakly interconnected._
- **Why does `Engine` connect `Engine` to `operateurs/canaux_maths.rs`, `liaison.rs`, `app.rs`, `tests/outils.rs`, `moteur`, `operateurs/canaux_horloge.rs`, `Contexte<'a>`, `operateurs/texture_datamosh.rs`, `TextureNoeud`, `LinkSnapshot`, `vue.rs`, `App`, `NodeId`, `operateurs/ableton_notes.rs`, `src/mcp.rs`, `apercus.rs`, `Vue`, `time`, `operateurs/texture_video.rs`, `operateurs/canaux_lissage.rs`, `ParamValue`, `operateurs/canaux_declencheur.rs`, `param`, `crate`, `HoteMemoire`?**
  _High betweenness centrality (0.065) - this node is a cross-community bridge._
- **Are the 80 inferred relationships involving `param()` (e.g. with `filtre_de_note_et_de_slot()` and `montage()`) actually correct?**
  _`param()` has 80 INFERRED edges - model-reasoned connections that need verification._
- **Should `Operateur` be split into smaller, more focused modules?**
  _Cohesion score 0.050072568940493466 - nodes in this community are weakly interconnected._
# Graph Report - interface-choisir-clairement-ce-qu-on-ec  (2026-11-29)

## Corpus Check
- 251 files · ~500,148 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 44 file(s) not represented in the graph (top: .essai 22, .projekt 12, (none) 4)

## Summary
- 3995 nodes · 9424 edges · 211 communities (164 shown, 47 thin omitted)
- Extraction: 93% EXTRACTED · 7% INFERRED · 0% AMBIGUOUS · INFERRED: 637 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `8f5568bf`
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
- FrameFormat
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- decoder.rs
- mesure_gpu.rs
- operateurs/texture_datamosh.rs
- operateurs/texture_glsl.rs
- pulse.rs
- HwBackend
- recherche.rs
- serveur.rs
- .cuire
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkFx
- courbes.rs
- FormatTexture
- Video
- afficher
- projekt-video-probe.rs
- projekt-app/src/master.rs
- 2. L'opérateur (projekt-engine)
- plugins/projekt-link/src/lib.rs
- Act
- .ui
- .tampon_instances
- analyse.rs
- toasts.rs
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
- operateurs/texture_rendu3d.rs
- apercus.rs
- Command
- deposer.rs
- liaisons.rs
- projekt-link/src/master.rs
- Vue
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
- operateurs/audio_analyse.rs
- essai-gui.sh
- operateurs/texture_particules.rs
- src/outils.rs
- .mcp.json
- operateurs/texture_image.rs
- interface.rs
- .niveau
- projekt-video/src/lib.rs
- History
- Geometrie
- geometrie.rs
- Emitter
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- ConfigRendu3d
- crate
- projekt-audio/src/lecteur.rs
- HoteMcp
- noeud.py
- MiseEnPage
- operateurs/geometrie_instances.rs
- Médias des exemples v3
- commandes.rs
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
- Demande
- Genre
- rendre_cadrage
- Lecteur audio (`audio.lecteur`)
- HoteSansAbleton
- soleil_rend_avec_la_video
- Ui
- performance.rs
- AnalyseAudio
- Registry
- AudioIOLayout
- avec_apercu
- gpu.rs
- Commande
- operateurs/texture_retroaction.rs
- composant_sortie.rs
- .new
- ParamKind
- projekt-link-sim.rs
- Interface de Projekt (refonte UI/UX)
- liaison.rs
- bibliotheque.rs
- Projekt par MCP
- Retroaction
- EngineError
- Projekt Link (plugin VST3)
- TamponCode
- appliquer_commandes
- Scène 3D : géométries, matériaux, lumières, caméra, rendu
- registry.rs
- Deus Ex Solaris - clip Projekt
- ouvrir
- noeuds/audio_analyse.rs
- DemandeCadrage
- ParamDef
- Image
- noeuds/ableton_macros.rs
- noeuds/ableton_presence.rs
- Version 2 : pilotage, capture et export du clip
- Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »
- noeuds/ableton_transport.rs
- IncrustationLuminance
- noeuds/canaux_constante.rs
- appliquer
- Onglet
- Moment
- noeuds/canaux_bruit.rs
- noeuds/canaux_declencheur.rs
- noeuds/canaux_horloge.rs
- noeuds/texture_recadrage.rs
- noeuds/texture_bruit.rs
- noeuds/texture_transformation.rs
- noeuds/texture_video.rs
- noeuds/texture_carte_couleurs.rs
- noeuds/texture_composite.rs
- noeuds/texture_degrade.rs
- noeuds/texture_deplacement.rs
- noeuds/texture_image.rs
- noeuds/texture_incrustation_luminance.rs
- noeuds/texture_masque.rs
- noeuds/texture_mix.rs
- noeuds/valeur_lfo.rs
- paquet-windows.sh

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 318 edges
2. `moteur()` - 158 edges
3. `ajouter()` - 132 edges
4. `param()` - 131 edges
5. `App` - 116 edges
6. `Engine` - 102 edges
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
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`
- 3-file cycle: `crates/projekt-engine/src/etat_gpu.rs -> crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/rendu3d.rs -> crates/projekt-engine/src/etat_gpu.rs`

## Communities (211 total, 47 thin omitted)

### Community 0 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 1 - "state.rs"
Cohesion: 0.08
Nodes (22): Attack, beat_bar_pulse(), decay(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), frac(), HeldNote (+14 more)

### Community 2 - "app.rs"
Cohesion: 0.09
Nodes (27): AIDE_SOURCE_AUDIO, ajouter_couleur(), ajuster(), AUTOSAVE, champs_numeriques(), choix_ecran(), choix_source_audio(), ChoixAudio (+19 more)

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
Nodes (30): creer_par_defaut(), Operateur, Resultat, Canaux, Geometrie, Image, Inchange, Relais (+22 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (26): audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control(), encode_event() (+18 more)

### Community 8 - "cli.rs"
Cohesion: 0.13
Nodes (14): AIDE, analyser(), BPM_SNAPSHOT, DELAI_PREMIERE_IMAGE, IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle(), la_demo_se_rend_sans_fenetre() (+6 more)

### Community 9 - "projet.rs"
Cohesion: 0.06
Nodes (31): la_periode_suit_la_cadence(), Limite, I120, I30, I60, Illimitee, Synchro, .TOUTES (+23 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.11
Nodes (29): add(), aller_retour(), c(), cadre(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses() (+21 more)

### Community 11 - "moteur"
Cohesion: 0.08
Nodes (85): ranger_les_mesures_met_a_jour_les_noeuds_et_l_image(), sans_etat_ableton_absent(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), assert_proche(), canal(), lag_de_descente_distinct_de_la_montee() (+77 more)

### Community 12 - "emitter.rs"
Cohesion: 0.17
Nodes (19): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+11 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.10
Nodes (8): plein_ecran!, OperateurPleinEcran, OperateurPleinEcran<T>, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.22
Nodes (7): Côté Projekt, Deux plugins dans le même binaire, Identification, Messages, Projekt Link - protocole Ableton (ou tout DAW) vers Projekt, Transport réseau, Version 3 : côté Projekt (crate `projekt-link`)

### Community 15 - "Engine"
Cohesion: 0.06
Nodes (8): creer_texture(), Engine, EtatNoeud, EvalReport, texture_de(), valeur_liee(), TextureNoeud, canal()

### Community 16 - "graph.rs"
Cohesion: 0.07
Nodes (18): Edition, EtatCommentaires, Ableton, .SCENES_MAX, check_pos(), Commentaire, CommentId, GenreCommentaire (+10 more)

### Community 17 - "resolution.rs"
Cohesion: 0.10
Nodes (14): MODEL_VERSION, COTE_MAX, ModeResolution, Fixee, Heritee, Projet, PARAM_FORMAT, PARAM_HAUTEUR (+6 more)

### Community 18 - "FrameFormat"
Cohesion: 0.33
Nodes (5): compacter(), FrameFormat, Nv12, Rgba, Yuv16

### Community 19 - "sender.rs"
Cohesion: 0.13
Nodes (11): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts, POLL (+3 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.18
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "Contexte<'a>"
Cohesion: 0.12
Nodes (3): Contexte<'a>, format_wgpu(), Ressources

### Community 23 - "decoder.rs"
Cohesion: 0.08
Nodes (21): champ_mouvement(), choisir_format(), codec_supporte(), creer_peripherique(), DecoderOptions, empaqueter_natif(), err(), hw_params() (+13 more)

### Community 24 - "mesure_gpu.rs"
Cohesion: 0.09
Nodes (17): ANNEAU, fonctionnalites_mesure(), garder_plus_recente(), ImageMesuree, interpreter(), la_plus_recente_de_chaque_nature_l_emporte(), les_apercus_ont_un_seul_intervalle_sans_noeud(), les_durees_des_noeuds_sont_les_ecarts_entre_marqueurs() (+9 more)

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.07
Nodes (37): PipelineCompute, TypeLiaison, Echantillonneur, Stockage, Texture, TextureFiltrable, TextureStockage, Uniforme (+29 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.07
Nodes (18): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+10 more)

### Community 27 - "pulse.rs"
Cohesion: 0.12
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 28 - "HwBackend"
Cohesion: 0.18
Nodes (8): accelerateur(), nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "recherche.rs"
Cohesion: 0.17
Nodes (15): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+7 more)

### Community 30 - "serveur.rs"
Cohesion: 0.09
Nodes (16): lancer(), lancer_avec_reveil(), Mcp, canal(), Message, Pont, demarrer(), demarrer_avec_reveil() (+8 more)

### Community 31 - ".cuire"
Cohesion: 0.14
Nodes (15): appliquer3(), cofacteurs(), colonne3(), determinant3(), echelle(), la_matrice_trs_applique_echelle_rotation_puis_position(), matrice_trs(), rotation_x() (+7 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.09
Nodes (21): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Cadences UHD mesurées, Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Formats pris en charge (+13 more)

### Community 33 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION, .VST3_CLASS_ID (+3 more)

### Community 34 - "courbes.rs"
Cohesion: 0.17
Nodes (11): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+3 more)

### Community 35 - "FormatTexture"
Cohesion: 0.13
Nodes (9): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique, FORMAT_CHAMP, FormatTexture, Rgba16Float (+1 more)

### Community 36 - "Video"
Cohesion: 0.17
Nodes (7): Cadence, Dessin, Disposition, Nv12, Yuv16, Planes, Video

### Community 37 - "afficher"
Cohesion: 0.16
Nodes (13): Action, Debut, Deplacer, Editer, Fin, Redimensionner, Supprimer, afficher() (+5 more)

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

### Community 44 - ".ui"
Cohesion: 0.15
Nodes (3): App, bouton_icone(), separateur()

### Community 46 - "analyse.rs"
Cohesion: 0.12
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "toasts.rs"
Cohesion: 0.12
Nodes (12): FONDU, la_pile_est_bornee_et_les_notifications_expirent(), le_meme_message_ne_s_empile_pas(), MAXIMUM, Niveau, Avertissement, Erreur, Info (+4 more)

### Community 48 - "vue.rs"
Cohesion: 0.13
Nodes (17): AnimationVue, borner(), des_crans_successifs_s_additionnent_et_le_zoom_reste_borne(), la_premiere_vue_est_acceptee_telle_quelle(), le_glisser_n_est_pas_retarde(), menu_ajout(), pos(), Recherche (+9 more)

### Community 49 - "theme.rs"
Cohesion: 0.11
Nodes (25): ACCENT, AVERTISSEMENT, BORD, BORD_NOEUD, CATEGORIES, couleur_categorie(), couleur_port(), ERREUR (+17 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.06
Nodes (18): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+10 more)

### Community 51 - "App"
Cohesion: 0.09
Nodes (5): App, Dialogue, Remplacement, Nouveau, Ouvrir

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.11
Nodes (12): l_alerte_attend_le_delai_sans_son(), Silences, un_son_ou_une_entree_fermee_remet_le_compteur_a_zero(), est_kind_port(), exposer_et_masquer_un_parametre_s_annulent(), Graph, un_composant_exporte_puis_importe_est_une_copie_independante(), Node (+4 more)

### Community 54 - "time"
Cohesion: 0.09
Nodes (36): DELAI, assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot() (+28 more)

### Community 55 - "Params"
Cohesion: 0.06
Nodes (15): slot(), Params, Macros, Niveau, dominante(), Notes, Presence, EtatCanal (+7 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.07
Nodes (33): nom_type(), ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), EXTENSION, FichierComposant (+25 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.12
Nodes (16): CommandeMcp, AjouterNoeud, Degrouper, Delier, DelierModulation, DeplacerNoeud, ExposerParametre, Grouper (+8 more)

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
Cohesion: 0.07
Nodes (21): Contexte, Apercu, apercu_dessine(), entier_non_negatif(), NoeudGeometrie, nouveau(), Producteur, .ENTREES (+13 more)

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

### Community 78 - "operateurs/texture_rendu3d.rs"
Cohesion: 0.09
Nodes (32): avec_emission(), Cibles, COMPOSITE_WGSL, deux_spheres_a_des_profondeurs_differentes_s_occultent(), EMISSION_OBJET, FLOU_WGSL, FOND_WGSL, l_emission_est_visible_sans_aucune_lumiere() (+24 more)

### Community 79 - "apercus.rs"
Cohesion: 0.10
Nodes (20): AGE_MAX_POOL, Apercus, ECHANTILLONS_MAX, encoder_pyramide(), etapes_reduction(), FORMAT_MINIATURE, hors_de_vue(), Intermediaire (+12 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (37): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+29 more)

### Community 81 - "deposer.rs"
Cohesion: 0.16
Nodes (13): AUDIO, chaque_noeud_cree_existe_et_a_un_parametre_fichier(), classer(), Depot, Composant, Noeud, Projet, GLTF (+5 more)

### Community 82 - "liaisons.rs"
Cohesion: 0.11
Nodes (10): un_compute_ecrit_une_texture_puis_un_autre_la_relit(), disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture, TextureStockage (+2 more)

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

### Community 88 - "Piste"
Cohesion: 0.11
Nodes (10): Piste, construire(), echantillon(), Etat, nom_de(), normaliser(), ouvrir_flux(), remplir() (+2 more)

### Community 89 - "projekt-engine/src/lib.rs"
Cohesion: 0.18
Nodes (7): apercus(), image(), l_image_additionne_noeuds_et_apercus(), TempsGpu, une_image_reutilisee_garde_la_valeur_mais_n_est_plus_courante(), usages_noeud(), MesuresImage

### Community 90 - "operateurs/geometrie_import_gltf.rs"
Cohesion: 0.15
Nodes (18): resoudre_chemin(), appliquer(), Charge, charger(), cofacteurs(), colonne(), croix(), determinant() (+10 more)

### Community 91 - "aide.rs"
Cohesion: 0.17
Nodes (12): ChoixVide, Bibliotheque, Exemple, ImporterComposant, Ouvrir, etat_vide(), exemples(), fenetre() (+4 more)

### Community 92 - "service.rs"
Cohesion: 0.13
Nodes (14): BLOCS_EN_ATTENTE, CACHE_PERIPHERIQUES, CachePeripheriques, composer_liste(), DELAI_PERIPHERIQUES, liste_commence_par_la_sortie_systeme_sans_doublon(), NB_VALEURS, nom_de_sortie() (+6 more)

### Community 93 - "rangement.rs"
Cohesion: 0.20
Nodes (20): ajoute(), APERCU, BALAYAGES, chaine_rangee_de_gauche_a_droite_sans_recouvrement(), commande_positions(), croisements(), disposition(), ECART_COLONNES (+12 more)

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
Cohesion: 0.18
Nodes (6): EntreeAudio, executer(), Instantane, Partage, partage_publie_et_lit_sans_verrou(), REGISTRE

### Community 99 - "queue.rs"
Cohesion: 0.23
Nodes (6): channel(), Consumer, Consumer<T>, entre_threads(), Producer<T>, Ring

### Community 100 - "Requete"
Cohesion: 0.12
Nodes (16): Requete, Ableton, Annuler, Appliquer, CadrageA, Canaux, Enregistrer, Erreurs (+8 more)

### Community 101 - "ParamValue"
Cohesion: 0.19
Nodes (8): ParamValue, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 102 - "Rect"
Cohesion: 0.09
Nodes (22): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+14 more)

### Community 103 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 104 - "Outils"
Cohesion: 0.09
Nodes (22): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Composants (`group_nodes`, `ungroup`, `expose_param`), Configuration de Claude Code, Configuration de Claude Desktop, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`) (+14 more)

### Community 105 - "rendu3d.rs"
Cohesion: 0.14
Nodes (12): tampon(), Camera, Cible3d, identite(), la_camera_projette_le_centre_au_milieu_de_l_ecran(), normaliser(), PasseScene, produit_scalaire() (+4 more)

### Community 106 - "operateurs/texture_flou.rs"
Cohesion: 0.31
Nodes (7): ECHANTILLONS, FRAGMENT, le_flou_directionnel_suit_l_angle(), point(), rouge(), un_point_s_etale_dans_les_deux_directions(), un_rayon_nul_ne_change_rien()

### Community 107 - "operateurs/audio_analyse.rs"
Cohesion: 0.12
Nodes (17): canal(), CONTINUS, DELAI_NOUVEL_ESSAI, fichier_absent_donne_une_erreur_sans_bloquer(), fichier_test(), NB_CANAUX, sans_peripherique_l_erreur_est_signalee_et_reessayee(), SOURCE_FICHIER (+9 more)

### Community 108 - "essai-gui.sh"
Cohesion: 0.41
Nodes (11): capturer(), cran(), echec(), echo_etape(), jouer(), journal(), localiser(), essai-gui.sh script (+3 more)

### Community 109 - "operateurs/texture_particules.rs"
Cohesion: 0.26
Nodes (12): COMMUN, emission_depuis_une_texture_blanche_remplit(), emission_depuis_une_texture_noire_n_emet_rien(), l_etat_persiste_d_une_image_a_l_autre(), l_explosion_emet_une_rafale(), lier_emission(), lumineux(), mesure_un_million_de_particules_en_1080p() (+4 more)

### Community 110 - "src/outils.rs"
Cohesion: 0.08
Nodes (37): ajouter(), ArrangeNodesParams, CameraScene, CanauxParams, collecter_exemples(), construire_scene(), CreateShaderParams, DecrireParams (+29 more)

### Community 112 - "operateurs/texture_image.rs"
Cohesion: 0.33
Nodes (8): ajustements_de_l_image(), chemin_relatif_au_projet_et_formats(), CONTROLE, dossier(), FRAGMENT, motif(), png_lu_au_pixel_pres(), rechargement_a_chaud()

### Community 113 - "interface.rs"
Cohesion: 0.13
Nodes (10): FilMenu, Icone, Debut, Fenetres, Lecture, Pause, PleinEcran, SourceTransport (+2 more)

### Community 114 - ".niveau"
Cohesion: 0.21
Nodes (3): choisir_apercus(), cible_aller_au_noeud(), cible_remonter()

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.10
Nodes (11): NOMS_CANAUX, matrice_de(), bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), Matrice, Bt2020 (+3 more)

### Community 117 - "History"
Cohesion: 0.20
Nodes (10): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), couleur(), masque_noir_rend_transparent_et_blanc_opaque() (+2 more)

### Community 118 - "Geometrie"
Cohesion: 0.11
Nodes (7): Geometrie, GenreLumiere, Ambiante, Directionnelle, Ponctuelle, Lumiere, Materiau

### Community 119 - "geometrie.rs"
Cohesion: 0.14
Nodes (27): bien_orientee(), calculer_normales(), croix(), cube(), cuire_applique_les_instances_et_les_normales(), cylindre(), fusionner(), grille_indices() (+19 more)

### Community 120 - "Emitter"
Cohesion: 0.19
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
Cohesion: 0.07
Nodes (17): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4(), chaque_mode_donne_la_couleur_attendue() (+9 more)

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
Cohesion: 0.11
Nodes (25): Instance, translation(), cercle_et_sphere_respectent_le_rayon(), Disposition, Aleatoire, Cercle, Grille, Orbites (+17 more)

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "commandes.rs"
Cohesion: 0.26
Nodes (10): genre_param(), NoeudMcp, Id, Ref, nombres(), PortMcp, resoudre(), traduire() (+2 more)

### Community 132 - "projekt-mcp/src/lib.rs"
Cohesion: 0.14
Nodes (10): ActionTransport, AllerA, Lecture, Pause, DemandeApercu, ErreurNoeud, EtatApercu, RapportErreurs (+2 more)

### Community 133 - "diagnostic_audio.rs"
Cohesion: 0.17
Nodes (7): DELAI_ALERTE, mode_fichier(), nom_source(), SEUIL_SILENCE, SOURCE_FICHIER, SOURCE_PERIPHERIQUE, vumetre()

### Community 134 - "operateur.rs"
Cohesion: 0.18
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
Cohesion: 0.18
Nodes (10): Catalogue, Demande, Ajouter, description(), fantome(), GlisserNoeud, groupes(), la_recherche_trouve_par_nom_et_par_description() (+2 more)

### Community 142 - "Phase"
Cohesion: 0.22
Nodes (9): avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien, Relache (+1 more)

### Community 143 - "ProjektLinkNotes"
Cohesion: 0.14
Nodes (11): .MIDI_INPUT, .MIDI_INPUT, ProjektLinkNotes, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL (+3 more)

### Community 144 - "Piloter Projekt avec Claude Desktop (Windows)"
Cohesion: 0.18
Nodes (10): 1. Prérequis, 2. Déclarer Projekt dans Claude Desktop, 3. La skill Projekt, 4. Le projet Deus Ex Solaris, 5. Essai rapide, Dépannage, Ensuite, Méthode automatique (+2 more)

### Community 146 - "master_ui.rs"
Cohesion: 0.20
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 147 - "Demande"
Cohesion: 0.12
Nodes (17): Demande, BasculerSortie, Cadrer, Coller, Copier, Couper, Dupliquer, Epingler (+9 more)

### Community 148 - "Genre"
Cohesion: 0.19
Nodes (14): est_moniteur(), Genre, genre_de(), Entree, SortieLoopback, SortieSysteme, peripheriques_par_genre(), Source (+6 more)

### Community 149 - "rendre_cadrage"
Cohesion: 0.49
Nodes (8): l_exemple_retroaction_montre_des_trainees(), rendre(), rendre_a_position(), rendre_cadrage(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis()

### Community 150 - "Lecteur audio (`audio.lecteur`)"
Cohesion: 0.29
Nodes (6): Canaux, Commandes (interface, MCP), Lecteur audio (`audio.lecteur`), Paramètres, Sans carte son, Tests

### Community 152 - "soleil_rend_avec_la_video"
Cohesion: 0.33
Nodes (8): dossier_soleil(), erreurs_soleil(), luminance_moyenne(), mesure_de_cadence_soleil_1080p(), rendre_soleil(), soleil_genere(), soleil_rend_avec_la_video(), soleil_sans_video_rend_le_repli()

### Community 153 - "Ui"
Cohesion: 0.15
Nodes (9): apercu_de_composant(), bandeau_erreur(), barre_lecteur(), cadre_apercu(), etiquette_port(), info_port(), MINIATURE, pastille_modulation() (+1 more)

### Community 154 - "performance.rs"
Cohesion: 0.27
Nodes (8): BUDGET_MS, couleur_part(), LigneCout, lignes(), panneau(), part_budget(), rapport(), texte_ms()

### Community 155 - "AnalyseAudio"
Cohesion: 0.24
Nodes (3): AnalyseAudio, FichierAnalyse, nouvel_essai_du()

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
Cohesion: 0.39
Nodes (8): couleur(), FRAGMENT, la_chaine_classique_produit_des_trainees(), la_persistance_donne_la_meme_trainee_a_30_et_60_images_par_seconde(), rouge(), sans_cible_l_image_n_vaut_l_entree_de_n_moins_1(), trainee_apres_une_demi_seconde(), une_cible_inconnue_se_comporte_comme_sans_cible()

### Community 163 - ".new"
Cohesion: 0.28
Nodes (4): actualiser_peripheriques(), construire(), nom_du_peripherique(), sorties()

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
Cohesion: 0.27
Nodes (6): est_liable(), ligne(), resume(), source_canal(), sources(), texte_valeur()

### Community 168 - "bibliotheque.rs"
Cohesion: 0.44
Nodes (7): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte()

### Community 169 - "Projekt par MCP"
Cohesion: 0.22
Nodes (8): Canaux (sources de modulation), Commandes de `apply_commands`, Méthode, Performance, Projekt par MCP, Rétroaction (traînées, échos), Shaders WGSL (`texture.shader`), Style de travail

### Community 170 - "Retroaction"
Cohesion: 0.40
Nodes (3): attenuation(), l_attenuation_ne_depend_que_de_la_duree(), Retroaction

### Community 171 - "EngineError"
Cohesion: 0.15
Nodes (12): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND, EngineError, Adaptateur, Graphe (+4 more)

### Community 172 - "Projekt Link (plugin VST3)"
Cohesion: 0.22
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 174 - "appliquer_commandes"
Cohesion: 0.43
Nodes (5): appliquer_commandes(), err(), ErreurCommande, IdCree, ResultatLot

### Community 175 - "Scène 3D : géométries, matériaux, lumières, caméra, rendu"
Cohesion: 0.20
Nodes (9): Cadence mesurée, Caméra, Limites, Lumière (`geometrie.lumiere`), Matériau (`geometrie.materiau`), Rendu 3D (`texture.rendu3d`), Scène 3D : géométries, matériaux, lumières, caméra, rendu, Shader WGSL de matériau (+1 more)

### Community 176 - "registry.rs"
Cohesion: 0.17
Nodes (5): definition(), CadrageEntree, EnregistrementNoeud, definir_noeud!, PortDef

### Community 177 - "Deus Ex Solaris - clip Projekt"
Cohesion: 0.25
Nodes (7): Deus Ex Solaris - clip Projekt, Fichiers, Le graphe (ids), Lecture, Paramètres du shader (nœud 47), Règles, Structure du morceau (analyse du mp3)

### Community 178 - "ouvrir"
Cohesion: 0.54
Nodes (6): flux_cpal(), ouvrir(), ouvrir_pulse(), ouvrir_sortie(), ouvrir_sortie_systeme(), resoudre_moniteur()

### Community 180 - "DemandeCadrage"
Cohesion: 0.25
Nodes (3): sortie_par_defaut(), DemandeCadrage, png_borne()

### Community 181 - "ParamDef"
Cohesion: 0.20
Nodes (6): est_chemin(), groupe_de(), parametre_type(), definition(), flottant(), ParamDef

### Community 182 - "Image"
Cohesion: 0.24
Nodes (4): Chargee, Dessin, empreinte(), Image

### Community 185 - "Version 2 : pilotage, capture et export du clip"
Cohesion: 0.29
Nodes (7): Capture, Export hors ligne, Messages plugin vers Projekt, Messages Projekt vers plugin, Nouveaux types OSC, Troisième plugin : Projekt Link Master, Version 2 : pilotage, capture et export du clip

### Community 186 - "Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »"
Cohesion: 0.33
Nodes (5): Claude Desktop, Contenu, Essai du clip, Installation, Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »

### Community 188 - "IncrustationLuminance"
Cohesion: 0.40
Nodes (3): IncrustationLuminance, .ENTREES, .FRAGMENT

### Community 191 - "Onglet"
Cohesion: 0.67
Nodes (3): Onglet, Editeur, Visionneuse

### Community 192 - "Moment"
Cohesion: 0.67
Nodes (3): Moment, Position, Temps

## Knowledge Gaps
- **739 isolated node(s):** `projekt-v3`, `RACCOURCIS`, `Bibliotheque`, `Ouvrir`, `ImporterComposant` (+734 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1210 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **47 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `operateurs/canaux_maths.rs`, `app.rs`, `commandes.rs`, `projekt-graph/src/tests.rs`, `moteur`, `Engine`, `graph.rs`, `Demande`, `GraphError`, `rendre_cadrage`, `Contexte<'a>`, `HoteSansAbleton`, `mesure_gpu.rs`, `Ui`, `performance.rs`, `operateurs/texture_datamosh.rs`, `recherche.rs`, `operateurs/texture_retroaction.rs`, `courbes.rs`, `FormatTexture`, `afficher`, `liaison.rs`, `bibliotheque.rs`, `Retroaction`, `Act`, `.ui`, `TamponCode`, `EngineError`, `vue.rs`, `App`, `DemandeCadrage`, `time`, `src/composant.rs`, `presse_papiers.rs`, `sync.rs`, `Contexte`, `modes_apercu.rs`, `repondre`, `operateurs/texture_rendu3d.rs`, `apercus.rs`, `Command`, `Vue`, `operateurs/texture_video.rs`, `projekt-engine/src/lib.rs`, `operateurs/geometrie_import_gltf.rs`, `rangement.rs`, `HoteMemoire`, `Requete`, `ParamValue`, `Rect`, `operateurs/canaux_declencheur.rs`, `operateurs/texture_flou.rs`, `operateurs/audio_analyse.rs`, `operateurs/texture_particules.rs`, `src/outils.rs`, `interface.rs`, `.niveau`, `History`, `crate`, `HoteMcp`?**
  _High betweenness centrality (0.207) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `NodeId` (e.g. with `.describe_node()` and `.transport()`) actually correct?**
  _`NodeId` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `RACCOURCIS`, `Bibliotheque` to the rest of the system?**
  _739 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `state.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.08144796380090498 - nodes in this community are weakly interconnected._
- **Why does `Engine` connect `Engine` to `operateurs/canaux_maths.rs`, `state.rs`, `app.rs`, `tests/outils.rs`, `moteur`, `Contexte<'a>`, `mesure_gpu.rs`, `operateurs/texture_datamosh.rs`, `performance.rs`, `soleil_rend_avec_la_video`, `operateurs/texture_retroaction.rs`, `FormatTexture`, `liaison.rs`, `EngineError`, `vue.rs`, `App`, `NodeId`, `time`, `Contexte`, `src/mcp.rs`, `operateurs/texture_rendu3d.rs`, `apercus.rs`, `Vue`, `operateurs/texture_video.rs`, `projekt-engine/src/lib.rs`, `operateurs/geometrie_import_gltf.rs`, `HoteMemoire`, `ParamValue`, `operateurs/canaux_declencheur.rs`, `operateurs/audio_analyse.rs`, `operateurs/texture_particules.rs`, `crate`, `HoteMcp`?**
  _High betweenness centrality (0.064) - this node is a cross-community bridge._
- **Are the 133 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 133 INFERRED edges - model-reasoned connections that need verification._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.08985507246376812 - nodes in this community are weakly interconnected._
# Graph Report - reference-des-noeuds-generee-et-pages-de  (2026-11-29)

## Corpus Check
- 304 files · ~578,668 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 50 file(s) not represented in the graph (top: .essai 22, .projekt 13, (none) 7)

## Summary
- 4506 nodes · 10180 edges · 213 communities (183 shown, 30 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 652 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `88979d17`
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
- Bonnes pratiques
- sender.rs
- GraphError
- plugin/src/lib.rs
- TextureNoeud
- decoder.rs
- MesureGpu
- operateurs/texture_datamosh.rs
- operateurs/texture_glsl.rs
- pulse.rs
- HwBackend
- ableton-link.md
- projekt-mcp/src/lib.rs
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
- App
- Maillage
- analyse.rs
- installation.rs
- vue.rs
- theme.rs
- NodeKindDef
- App
- Projekt v3 sous Windows
- NodeId
- Incoming
- Controleur
- src/composant.rs
- CommandeMcp
- Projekt v3
- manifeste.rs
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
- mod.rs
- NoeudCanaux
- LecteurFichier
- Partage
- queue.rs
- Requete
- reseau.rs
- Rect
- operateurs/canaux_declencheur.rs
- Outils
- operateurs/texture_flou.rs
- operateurs/audio_analyse.rs
- essai-gui.sh
- operateurs/texture_particules.rs
- src/outils.rs
- .mcp.json
- time
- HoteMemoire
- presse_papiers.rs
- projekt-video/src/lib.rs
- History
- Materiau
- geometrie.rs
- essais.md
- Banc d'essai visuel de l'éditeur
- Nœud Datamosh
- rendu3d.rs
- crate
- projekt-audio/src/lecteur.rs
- LinkSnapshot
- Site de documentation de Projekt
- super
- operateurs/geometrie_instances.rs
- Médias des exemples v3
- recherche.rs
- mesure_gpu.rs
- diagnostic_audio.rs
- content.config.ts
- .panneau_parametres
- Demande
- noeuds/sortie_ecran.rs
- ProjektLinkMaster
- .evaluate
- decode_message
- projekt-app/src/catalogue.rs
- Phase
- ProjektLinkNotes
- Piloter Projekt avec Claude Desktop (Windows)
- Params<'a>
- master_ui.rs
- Audio v3 : sources de `audio.analyse`
- Genre
- rendre_cadrage
- Lecteur audio (`audio.lecteur`)
- package.json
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
- liaison.rs
- ouvrir
- sectionNoeud
- operateurs/canaux_horloge.rs
- Interface de Projekt (refonte UI/UX)
- TamponCode
- bibliotheque.rs
- Projekt par MCP
- Registry
- EngineError
- Projekt Link (plugin VST3)
- depannage.md
- guide/interface.md
- Scène 3D : géométries, matériaux, lumières, caméra, rendu
- Deus Ex Solaris - clip Projekt
- DemandeCadrage
- noeuds/audio_analyse.rs
- operateurs/texture_retroaction.rs
- ParamValue
- Image
- noeuds-liens.md
- premier-projet.md
- shader.md
- Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »
- sortie-performance.md
- Mises à jour automatiques
- src/components/ThemeSelect.astro
- exemples.md
- installer.md
- Moment
- projekt-mcp/src/catalogue.rs
- Ajouter un nœud
- build-versions.sh
- projekt-link-sim.rs
- FrameFormat
- video-3d-datamosh.md
- [0.3.0] - 2026-11-29
- construire
- tsconfig.json
- guide/index.md
- [0.3.0] - 2026-11-29
- signer-release.sh
- release.sh
- catalogue.sh
- generer-nouveautes.sh
- recuperer-releases.sh
- paquet-windows.sh

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 320 edges
2. `moteur()` - 158 edges
3. `ajouter()` - 132 edges
4. `param()` - 131 edges
5. `App` - 125 edges
6. `Engine` - 103 edges
7. `NodeKindDef` - 91 edges
8. `Contexte` - 84 edges
9. `History` - 78 edges
10. `lier()` - 76 edges

## Surprising Connections (you probably didn't know these)
- `Publication` --references--> `main()`  [INFERRED]
  site/README.md → scripts/essai-gui/noeud.py
- `Annexe : le nœud Particules (`texture.particules`)` --references--> `nombre()`  [INFERRED]
  docs/ajouter-un-noeud.md → site/src/content.config.ts
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `l_indicateur_montre_le_tempo_les_slots_et_les_notes()` --calls--> `encode_hello()`  [INFERRED]
  crates/projekt-app/src/master.rs → plugins/projekt-link/src/osc.rs
- `main()` --calls--> `encode_event()`  [INFERRED]
  crates/projekt-link/src/bin/projekt-link-sim.rs → plugins/projekt-link/src/osc.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`
- 3-file cycle: `crates/projekt-engine/src/etat_gpu.rs -> crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/rendu3d.rs -> crates/projekt-engine/src/etat_gpu.rs`

## Communities (213 total, 30 thin omitted)

### Community 0 - "operateurs/canaux_maths.rs"
Cohesion: 0.58
Nodes (8): addition_multiplication_avec_operande(), assert_proche(), canal(), chaine(), deux_entrees_appariees_par_nom(), minimum_maximum_puissance_valeur_absolue(), plage_d_entree_vers_plage_de_sortie(), soustraction_division_et_division_par_zero()

### Community 1 - "state.rs"
Cohesion: 0.14
Nodes (17): Attack, beat_bar_pulse(), enveloppe_hit(), enveloppe_note(), extrapolation_du_transport(), HeldNote, LinkState, MACROS (+9 more)

### Community 2 - "app.rs"
Cohesion: 0.07
Nodes (31): AIDE_SOURCE_AUDIO, ajouter_couleur(), ajuster(), AUTOSAVE, choisir_apercus(), choix_source_audio(), ChoixAudio, Fichier (+23 more)

### Community 3 - "StatusShared"
Cohesion: 0.18
Nodes (7): Status, connecte_moins_de_5_s(), CONNECTED_TIMEOUT, Inner, st(), StatusShared, StatusSnapshot

### Community 4 - "tests/outils.rs"
Cohesion: 0.07
Nodes (45): appeler(), le_serveur_expose_les_outils_et_passe_par_history(), scenario(), appeler(), apply_commands_cree_relie_et_regle(), apply_commands_est_atomique(), arrange_nodes_range_sans_chevauchement_et_s_annule_en_un_pas(), Banc (+37 more)

### Community 5 - "Uniformes"
Cohesion: 0.03
Nodes (36): Composite, .ENTREES, .FRAGMENT, DecalageChromatique, .ENTREES, .FRAGMENT, Degrade, .FRAGMENT (+28 more)

### Community 6 - "Operateur"
Cohesion: 0.03
Nodes (49): slot(), Operateur, Params, Resultat, Canaux, Geometrie, Image, Inchange (+41 more)

### Community 7 - "osc.rs"
Cohesion: 0.13
Nodes (26): audio(), ctl(), decode_incoming(), decode_incoming_aller_retour(), enc(), encode_audio(), encode_control(), encode_event() (+18 more)

### Community 8 - "cli.rs"
Cohesion: 0.11
Nodes (15): AIDE, analyser(), BPM_SNAPSHOT, catalogue(), DELAI_PREMIERE_IMAGE, IMAGES_SNAPSHOT, info(), l_exemple_pendules_ableton_rend_a_une_position_non_nulle() (+7 more)

### Community 9 - "projet.rs"
Cohesion: 0.06
Nodes (31): la_periode_suit_la_cadence(), Limite, I120, I30, I60, Illimitee, Synchro, .TOUTES (+23 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.11
Nodes (29): add(), aller_retour(), c(), cadre(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), commentaires_ajout_retrait_et_inverses(), commentaires_invalides_refuses() (+21 more)

### Community 11 - "moteur"
Cohesion: 0.07
Nodes (74): sans_etat_ableton_absent(), la_rotation_automatique_anime_l_azimut(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), le_cube_a_24_sommets_et_12_triangles(), le_cylindre_a_des_bouchons_par_defaut(), la_fusion_additionne_les_sommets_des_entrees_reliees(), le_noeud_copie_la_geometrie_et_compose_avec_les_instances_d_entree() (+66 more)

### Community 12 - "emitter.rs"
Cohesion: 0.11
Nodes (28): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, controls(), drain(), Emitter (+20 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.10
Nodes (8): plein_ecran!, OperateurPleinEcran, OperateurPleinEcran<T>, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link - protocole Ableton (ou tout DAW) vers Projekt"
Cohesion: 0.14
Nodes (14): Capture, Côté Projekt, Deux plugins dans le même binaire, Export hors ligne, Identification, Messages, Messages plugin vers Projekt, Messages Projekt vers plugin (+6 more)

### Community 16 - "graph.rs"
Cohesion: 0.08
Nodes (16): Edition, EtatCommentaires, Ableton, .SCENES_MAX, check_pos(), Commentaire, CommentId, GenreCommentaire (+8 more)

### Community 17 - "resolution.rs"
Cohesion: 0.08
Nodes (18): MODEL_VERSION, definition(), CadrageEntree, EnregistrementNoeud, definir_noeud!, COTE_MAX, ModeResolution, Fixee (+10 more)

### Community 18 - "Bonnes pratiques"
Cohesion: 0.04
Nodes (42): Ce que Claude peut faire, Claude modifie le graphe que vous avez sous les yeux, Réglages du serveur, Sécurité, Tout s'annule, Dépannage, Et ensuite, Méthode 1 : une commande (+34 more)

### Community 19 - "sender.rs"
Cohesion: 0.12
Nodes (12): AudioBlock, bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts (+4 more)

### Community 20 - "GraphError"
Cohesion: 0.05
Nodes (40): GraphError, CanalVide, CheminAmbigu, CheminIntrouvable, CommentaireExistant, CommentaireIncoherent, CommentaireInconnu, CompteurIncoherent (+32 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.18
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "TextureNoeud"
Cohesion: 0.05
Nodes (18): creer_texture(), usages_noeud(), Contexte<'a>, creer_par_defaut(), Entree, fabrique(), FabriqueOperateur, fabriques() (+10 more)

### Community 23 - "decoder.rs"
Cohesion: 0.08
Nodes (21): champ_mouvement(), choisir_format(), codec_supporte(), creer_peripherique(), DecoderOptions, empaqueter_natif(), err(), hw_params() (+13 more)

### Community 24 - "MesureGpu"
Cohesion: 0.17
Nodes (4): ImageMesuree, marqueurs(), MesureGpu, Tampon

### Community 25 - "operateurs/texture_datamosh.rs"
Cohesion: 0.10
Nodes (29): APPARIEMENT_ENTETE, avec_figer_a_un_et_un_mouvement_constant_l_image_accumulee_se_deplace(), banc_estimation_1080p(), Champ, COPIE, COUT, Datamosh, encoder_estimation() (+21 more)

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.07
Nodes (18): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), Glsl (+10 more)

### Community 27 - "pulse.rs"
Cohesion: 0.13
Nodes (8): CANAUX, FRAMES_PAR_BLOC, FREQUENCE, iterer(), lire(), MONITEUR_SYSTEME, moniteurs(), ouvrir()

### Community 28 - "HwBackend"
Cohesion: 0.18
Nodes (8): accelerateur(), nom_accelerateur(), HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "ableton-link.md"
Cohesion: 0.04
Nodes (42): ableton.niveau, ableton.notes, ableton.transport, Dépannage, Exemple : un flash sur le kick, Installer, Les nœuds Ableton dans Projekt, Les trois plugins (+34 more)

### Community 30 - "projekt-mcp/src/lib.rs"
Cohesion: 0.09
Nodes (18): lancer(), lancer_avec_reveil(), Mcp, canal(), Message, Pont, TAILLE_SNAPSHOT_DEFAUT, TAILLE_SNAPSHOT_MAX (+10 more)

### Community 31 - ".cuire"
Cohesion: 0.19
Nodes (12): appliquer3(), cofacteurs(), colonne3(), determinant3(), echelle(), la_matrice_trs_applique_echelle_rotation_puis_position(), matrice_trs(), rotation_x() (+4 more)

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.09
Nodes (21): Cadences mesurées du nœud (RTX 4070 Laptop, Linux, NVDEC), Cadences UHD mesurées, Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Formats pris en charge (+13 more)

### Community 33 - "ProjektLinkFx"
Cohesion: 0.14
Nodes (11): ProjektLinkFx, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION, .VST3_CLASS_ID (+3 more)

### Community 34 - "courbes.rs"
Cohesion: 0.19
Nodes (11): bornes(), c(), COULEURS, dessiner(), FENETRE, HistoriqueCanaux, l_historique_ne_garde_que_quelques_secondes(), le_temps_qui_recule_repart_de_zero_et_les_bornes_sont_sures() (+3 more)

### Community 35 - "EtatGpu"
Cohesion: 0.17
Nodes (5): EtatGpu, FORMAT_PROFONDEUR, les_ressources_sont_recreees_au_changement_de_taille(), TamponProfondeur, TextureHistorique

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
Cohesion: 0.22
Nodes (9): 2. L'opérateur (projekt-engine), Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Compute et 3D : passes avancées, Lire l'état Ableton (nœuds `ableton.*`), Lire un autre nœud : la rétroaction sans cycle, Nœuds Géométrie (port `Geometrie`), Pas de temps (dt) : ne pas compter les images (+1 more)

### Community 41 - "plugins/projekt-link/src/lib.rs"
Cohesion: 0.09
Nodes (23): main(), AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, Control, Black, Capture, Export (+15 more)

### Community 43 - "Act"
Cohesion: 0.06
Nodes (40): Act, Aide, AjouterCommentaire, AjouterNoeud, Annuler, ArborescenceAffichee, BasculerPause, BasculerSortie (+32 more)

### Community 44 - "App"
Cohesion: 0.08
Nodes (13): App, bouton_icone(), FilMenu, Icone, Debut, Fenetres, Lecture, Pause (+5 more)

### Community 45 - "Maillage"
Cohesion: 0.12
Nodes (6): fusionner(), Geometrie, Instance, Maillage, TamponsMaillage, translation()

### Community 46 - "analyse.rs"
Cohesion: 0.12
Nodes (23): ALPHA_FLUX, Analyseur, BANDES_HZ, COMPRESSION_LOG, debut_de_sinus_grave_declenche_les_basses_seulement(), DECLIN_ATTAQUE_S, FENETRE, FLUX_MIN (+15 more)

### Community 47 - "installation.rs"
Cohesion: 0.12
Nodes (32): application(), avec_suffixe(), copier_dossier(), copier_lien(), creer_dossier_temporaire(), dossier(), est_build_de_dev(), extraire() (+24 more)

### Community 48 - "vue.rs"
Cohesion: 0.10
Nodes (24): AnimationVue, apercu_de_composant(), bandeau_erreur(), barre_lecteur(), borner(), cadre_apercu(), des_crans_successifs_s_additionnent_et_le_zoom_reste_borne(), la_premiere_vue_est_acceptee_telle_quelle() (+16 more)

### Community 49 - "theme.rs"
Cohesion: 0.05
Nodes (39): ACCENT, appliquer(), AVERTISSEMENT, BORD, BORD_NOEUD, CATEGORIES, couleur_categorie(), couleur_port() (+31 more)

### Community 50 - "NodeKindDef"
Cohesion: 0.02
Nodes (42): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+34 more)

### Community 51 - "App"
Cohesion: 0.10
Nodes (5): App, Dialogue, Remplacement, Nouveau, Ouvrir

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 53 - "NodeId"
Cohesion: 0.12
Nodes (12): est_kind_port(), Graph, ParamExpose, remapper_references(), un_composant_exporte_puis_importe_est_une_copie_independante(), Link, Node, NodeId (+4 more)

### Community 54 - "Incoming"
Cohesion: 0.16
Nodes (25): assert_proche(), canal(), enveloppe_monte_tient_et_redescend(), filtre_de_note_et_de_slot(), frappe_decroit_meme_si_la_note_est_tenue(), montage(), sans_etat_ableton_valeurs_neutres(), presence_expire_apres_cinq_secondes() (+17 more)

### Community 55 - "Controleur"
Cohesion: 0.10
Nodes (13): a_jour_erreur_et_version_ignoree(), attendre(), attendre_ou_rien(), aucun_acces_reseau_si_la_preference_est_coupee_ou_l_option_passee(), Controleur, Evenement, ADejour, Disponible (+5 more)

### Community 56 - "src/composant.rs"
Cohesion: 0.08
Nodes (32): nom_type(), ajout(), contenu(), deconnecter(), entier_du_type(), exemple(), exposer_et_masquer_un_parametre_s_annulent(), EXTENSION (+24 more)

### Community 57 - "CommandeMcp"
Cohesion: 0.07
Nodes (39): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3 (+31 more)

### Community 58 - "Projekt v3"
Cohesion: 0.15
Nodes (12): Compiler, Composants (sous-graphes), Dépendances système (Linux), Exemples, Organisation, Projekt v3, Serveur MCP, Sorties (+4 more)

### Community 59 - "manifeste.rs"
Cohesion: 0.12
Nodes (18): Version, analyser(), Archive, archive_signee(), CLE_PUBLIQUE, cles(), est_plus_recente(), EXEMPLE (+10 more)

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
Nodes (23): Contexte, LecteurAudio, Apercu, apercu_dessine(), entier_non_negatif(), NoeudGeometrie, nouveau(), Producteur (+15 more)

### Community 70 - "modes_apercu.rs"
Cohesion: 0.11
Nodes (19): Besoins, Donnees, ensemble(), fige_ne_garde_que_les_sorties(), Horloge, id(), l_horloge_ne_compte_pas_la_pause(), ModeApercu (+11 more)

### Community 71 - "repondre"
Cohesion: 0.10
Nodes (19): ErreurNoeud, EtatGraphe, Hote, RapportErreurs, repondre(), Reponse, Ableton, Appliquer (+11 more)

### Community 72 - "src/mcp.rs"
Cohesion: 0.11
Nodes (26): annuler_annule_une_modification_du_mcp_sans_force(), annuler_refuse_un_geste_de_l_utilisateur_sauf_avec_force(), dossier_exemples_par_defaut(), dossier_mcp(), etat_ableton(), EXTENSION_PROJET, hote(), HoteMcp (+18 more)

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
Nodes (20): AGE_MAX_POOL, Apercus, ECHANTILLONS_MAX, encoder_pyramide(), etapes_reduction(), FORMAT_MINIATURE, hors_de_vue(), Intermediaire (+12 more)

### Community 80 - "Command"
Cohesion: 0.06
Nodes (37): Applied, Command, AddComment, AddNode, Batch, BindParam, Connect, Disconnect (+29 more)

### Community 81 - "deposer.rs"
Cohesion: 0.16
Nodes (13): AUDIO, chaque_noeud_cree_existe_et_a_un_parametre_fichier(), classer(), Depot, Composant, Noeud, Projet, GLTF (+5 more)

### Community 82 - "TypeLiaison"
Cohesion: 0.07
Nodes (18): PipelineCompute, un_compute_ecrit_une_texture_puis_un_autre_la_relit(), disposition(), groupe(), Liaison, Echantillonneur, Stockage, Texture (+10 more)

### Community 83 - "projekt-link/src/master.rs"
Cohesion: 0.19
Nodes (8): bouclage_control_audio_et_status(), DEFAULT_EXPORT, Inner, lancement_ignore_si_projekt_repond(), MasterApi, recv(), start_master(), start_master_to()

### Community 84 - "Vue"
Cohesion: 0.14
Nodes (4): cle_survol(), etiquette_port(), info_port(), Vue

### Community 85 - "server.rs"
Cohesion: 0.14
Nodes (11): handle(), LinkHandle, lock(), MAX_CONTROLS, pas_de_reponse_hors_master(), receive(), reception_de_tous_les_messages(), reponse_status_au_master() (+3 more)

### Community 86 - "operateurs/texture_video.rs"
Cohesion: 0.12
Nodes (29): ATTENTE_CALE, CONVERSION, Dessin, Disposition, Nv12, Yuv16, dossier(), ecart_par_blocs() (+21 more)

### Community 87 - "ajouter_parametres_camera"
Cohesion: 0.21
Nodes (7): ajouter_parametres_camera(), definition(), definition(), definition(), definition(), LUMIERES_MAX, OBJETS_MAX

### Community 88 - "Piste"
Cohesion: 0.14
Nodes (7): Piste, construire(), echantillon(), Etat, ouvrir_flux(), remplir(), Chargement

### Community 89 - "projekt-engine/src/lib.rs"
Cohesion: 0.18
Nodes (8): apercus(), EtatNoeud, image(), l_image_additionne_noeuds_et_apercus(), TempsGpu, texture_de(), une_image_reutilisee_garde_la_valeur_mais_n_est_plus_courante(), MesuresImage

### Community 90 - "operateurs/geometrie_import_gltf.rs"
Cohesion: 0.09
Nodes (23): Ajustement, Etirer, Remplir, ToutMontrer, resoudre_chemin(), WGSL_AJUSTEMENT, appliquer(), Charge (+15 more)

### Community 91 - "aide.rs"
Cohesion: 0.17
Nodes (12): ChoixVide, Bibliotheque, Exemple, ImporterComposant, Ouvrir, etat_vide(), exemples(), fenetre() (+4 more)

### Community 92 - "service.rs"
Cohesion: 0.11
Nodes (22): actualiser_peripheriques(), BLOCS_EN_ATTENTE, CACHE_PERIPHERIQUES, CachePeripheriques, composer_liste(), DELAI_PERIPHERIQUES, descriptions(), index_sortie() (+14 more)

### Community 93 - "rangement.rs"
Cohesion: 0.20
Nodes (20): ajoute(), APERCU, BALAYAGES, chaine_rangee_de_gauche_a_droite_sans_recouvrement(), commande_positions(), croisements(), disposition(), ECART_COLONNES (+12 more)

### Community 94 - "launch.rs"
Cohesion: 0.20
Nodes (13): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+5 more)

### Community 95 - "mod.rs"
Cohesion: 0.11
Nodes (14): archive_de_test(), dossier(), FICHIER_PREFERENCES, la_relance_choisit_le_lanceur_s_il_existe(), les_preferences_se_relisent(), manifeste_json(), PAGE_PAR_DEFAUT, RELANCE (+6 more)

### Community 96 - "NoeudCanaux"
Cohesion: 0.33
Nodes (4): CanalValeur, NoeudCanaux, produit_des_canaux(), rapport_canaux()

### Community 97 - "LecteurFichier"
Cohesion: 0.13
Nodes (8): analyse_suit_le_son_et_retombe_en_pause(), attaques_aux_temps_d_une_piste_a_120_bpm(), clics(), horloge_interne_avance_boucle_et_s_arrete(), instants_attaques(), LecteurFichier, normaliser(), sortie_introuvable_garde_l_horloge_interne()

### Community 98 - "Partage"
Cohesion: 0.16
Nodes (8): EntreeAudio, executer(), Instantane, Partage, partage_publie_et_lit_sans_verrou(), peripherique_inconnu_signale_une_erreur_et_rend_zeros(), REGISTRE, sortie_absente_donne_une_erreur_lisible()

### Community 99 - "queue.rs"
Cohesion: 0.23
Nodes (6): channel(), Consumer, Consumer<T>, entre_threads(), Producer<T>, Ring

### Community 100 - "Requete"
Cohesion: 0.08
Nodes (21): ActionTransport, AllerA, Lecture, Pause, DemandeTransport, Requete, Ableton, Annuler (+13 more)

### Community 101 - "reseau.rs"
Cohesion: 0.10
Nodes (14): agent(), DELAI_CONNEXION, DELAI_MANIFESTE, Etape, Extraction, Preparation, Remplacement, Telechargement (+6 more)

### Community 102 - "Rect"
Cohesion: 0.09
Nodes (22): analyser_xrandr(), detecter(), Ecran, ecran_depuis_info(), EnumDisplayMonitors(), enumerer(), GetMonitorInfoW(), MonitorInfoExW (+14 more)

### Community 103 - "operateurs/canaux_declencheur.rs"
Cohesion: 0.62
Nodes (6): assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache(), impulsion_sur_franchissement_de_seuil(), montage(), sortie()

### Community 104 - "Outils"
Cohesion: 0.09
Nodes (22): Architecture, Canaux (`get_canaux`), Commandes de `apply_commands`, Composants (`group_nodes`, `ungroup`, `expose_param`), Configuration de Claude Code, Configuration de Claude Desktop, En-têtes Host et Origin, Enregistrement et ouverture (`save_project`, `open_project`) (+14 more)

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
Cohesion: 0.08
Nodes (37): ajouter(), ArrangeNodesParams, CameraScene, CanauxParams, collecter_exemples(), construire_scene(), CreateShaderParams, DecrireParams (+29 more)

### Community 112 - "time"
Cohesion: 0.13
Nodes (17): assert_proche(), canal(), huit_macros_du_slot_choisi(), sans_etat_ableton_valeurs_neutres(), assert_proche(), canal(), rms_et_crete_du_slot(), sans_etat_ableton_valeurs_neutres() (+9 more)

### Community 113 - "HoteMemoire"
Cohesion: 0.09
Nodes (9): annuler_depuis_mcp(), refaire_depuis_mcp(), REFUS_ANNULER, REFUS_REFAIRE, DemandeApercu, EtatApercu, ResultatHistorique, HoteMemoire (+1 more)

### Community 114 - "presse_papiers.rs"
Cohesion: 0.21
Nodes (16): ajout(), coller_dans_un_autre_graphe_conserve_les_parametres(), coller_est_un_seul_pas_d_annulation_avec_de_nouveaux_identifiants(), commande_coller(), commande_coller_dans(), commande_dupliquer(), copier(), copier_un_composant_emporte_son_contenu_et_coller_dans_un_composant() (+8 more)

### Community 116 - "projekt-video/src/lib.rs"
Cohesion: 0.10
Nodes (11): NOMS_CANAUX, matrice_de(), bloc_de_mouvement_etale_sur_les_cellules(), CELLULE_MOUVEMENT, ChampMouvement, f32_vers_f16(), Matrice, Bt2020 (+3 more)

### Community 117 - "History"
Cohesion: 0.20
Nodes (10): decalage_anime_change_l_image(), deux_couleurs(), FRAGMENT, gradient_sur_la_luminance(), gris(), posterisation_en_deux_niveaux(), couleur(), masque_noir_rend_transparent_et_blanc_opaque() (+2 more)

### Community 118 - "Materiau"
Cohesion: 0.18
Nodes (6): GenreLumiere, Ambiante, Directionnelle, Ponctuelle, Lumiere, Materiau

### Community 119 - "geometrie.rs"
Cohesion: 0.17
Nodes (25): bien_orientee(), calculer_normales(), croix(), cube(), cuire_applique_les_instances_et_les_normales(), cylindre(), grille_indices(), indices_valides() (+17 more)

### Community 120 - "essais.md"
Cohesion: 0.08
Nodes (19): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. La description dans l'interface et dans la référence, 4. Vérifier, Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Conventions, Résolution et format : rien à faire (+11 more)

### Community 121 - "Banc d'essai visuel de l'éditeur"
Cohesion: 0.10
Nodes (19): Aides d'essai de l'application, Aperçus, Apparence de l'éditeur (palette, catégories, ports), Banc d'essai visuel de l'éditeur, Captures, Coût GPU réel : total et par nœud, Format du scénario, Limites (+11 more)

### Community 122 - "Nœud Datamosh"
Cohesion: 0.25
Nodes (7): Nœud Datamosh, Paramètres (tous modulables), Performance de l'estimation, Ports, Principe, Recette : vidéo du Soleil + datamosh piloté par le kick, Tests

### Community 123 - "rendu3d.rs"
Cohesion: 0.07
Nodes (19): tampon(), nettoyer_erreur(), Camera, Cible3d, ConfigRendu3d, Dessin, DispositionSommets, identite() (+11 more)

### Community 124 - "crate"
Cohesion: 0.09
Nodes (9): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), CORPS, le_balayage_revele_les_points_selon_sa_position(), points(), CORPS, la_camera_pilotee_par_canal_remplace_les_parametres() (+1 more)

### Community 125 - "projekt-audio/src/lecteur.rs"
Cohesion: 0.15
Nodes (12): decoder(), CLICS_120, flac_et_ogg_generes_par_ffmpeg_sont_decodes(), generer(), mp3_genere_par_ffmpeg(), nom_de(), sorties(), SR (+4 more)

### Community 126 - "LinkSnapshot"
Cohesion: 0.15
Nodes (5): decay(), frac(), LinkSnapshot, secs(), TransportSnapshot

### Community 127 - "Site de documentation de Projekt"
Cohesion: 0.13
Nodes (12): charger(), main(), Accès à l'image côté Dokploy, Ajouter une page, Docker, Lancer en local, Publication, Secrets du dépôt (+4 more)

### Community 128 - "super"
Cohesion: 0.16
Nodes (8): Gauche, Arborescence, Bibliotheque, LARGEUR_MAX, LARGEUR_MIN, MiseEnPage, un_ecart_d_un_pixel_n_est_pas_un_changement(), un_fichier_abime_donne_des_valeurs_raisonnables()

### Community 129 - "operateurs/geometrie_instances.rs"
Cohesion: 0.17
Nodes (17): cercle_et_sphere_respectent_le_rayon(), emplacements(), hasard(), Instances, .ENTREES, l_aleatoire_est_borne_et_reproductible(), l_inclinaison_sort_les_orbites_du_plan(), la_couleur_va_de_la_premiere_a_la_derniere_copie() (+9 more)

### Community 130 - "Médias des exemples v3"
Cohesion: 0.50
Nodes (3): Médias des exemples v3, Vidéo de remplacement, Vidéo UHD du Soleil (`soleil.mp4`)

### Community 131 - "recherche.rs"
Cohesion: 0.17
Nodes (15): ajout(), commande_inserer_sur_lien(), distance_segment(), HAUTEUR_PORT, ids(), inserer_sur_un_lien_est_un_seul_pas(), LARGEUR_NOEUD, le_filtre_porte_sur_l_identifiant_et_la_categorie() (+7 more)

### Community 132 - "mesure_gpu.rs"
Cohesion: 0.14
Nodes (13): ANNEAU, fonctionnalites_mesure(), garder_plus_recente(), interpreter(), la_plus_recente_de_chaque_nature_l_emporte(), les_apercus_ont_un_seul_intervalle_sans_noeud(), les_durees_des_noeuds_sont_les_ecarts_entre_marqueurs(), MARQUEURS_MAX (+5 more)

### Community 133 - "diagnostic_audio.rs"
Cohesion: 0.12
Nodes (10): DELAI_ALERTE, l_alerte_attend_le_delai_sans_son(), le_niveau_sous_le_seuil_seul_declenche_le_silence(), mode_fichier(), SEUIL_SILENCE, Silences, SOURCE_FICHIER, SOURCE_PERIPHERIQUE (+2 more)

### Community 134 - "content.config.ts"
Cohesion: 0.16
Nodes (16): Catalogue, CATEGORIES, chargerReference(), collections, documentation, Noeud, normaliser(), pageCategorie() (+8 more)

### Community 135 - ".panneau_parametres"
Cohesion: 0.18
Nodes (7): champs_numeriques(), choix_ecran(), diagnostic(), extensions_fichier(), libelle_param(), selecteur_noeud(), widget_param()

### Community 136 - "Demande"
Cohesion: 0.12
Nodes (17): Demande, BasculerSortie, Cadrer, Coller, Copier, Couper, Dupliquer, Epingler (+9 more)

### Community 138 - "ProjektLinkMaster"
Cohesion: 0.13
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 139 - ".evaluate"
Cohesion: 0.16
Nodes (3): EvalReport, ranger_les_mesures_met_a_jour_les_noeuds_et_l_image(), valeur_liee()

### Community 140 - "decode_message"
Cohesion: 0.31
Nodes (11): Arg, B, D, F, H, I, S, decode_message() (+3 more)

### Community 141 - "projekt-app/src/catalogue.rs"
Cohesion: 0.18
Nodes (10): Catalogue, Demande, Ajouter, description(), fantome(), GlisserNoeud, groupes(), la_recherche_trouve_par_nom_et_par_description() (+2 more)

### Community 142 - "Phase"
Cohesion: 0.20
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

### Community 147 - "Audio v3 : sources de `audio.analyse`"
Cohesion: 0.25
Nodes (7): Audio v3 : sources de `audio.analyse`, Carte son externe sous Windows, Différences avec `audio.lecteur`, Paramètres, Source Fichier, Source Périphérique, Tests

### Community 148 - "Genre"
Cohesion: 0.17
Nodes (15): entree_source(), est_moniteur(), Genre, genre_de(), Entree, SortieLoopback, SortieSysteme, peripheriques_par_genre() (+7 more)

### Community 149 - "rendre_cadrage"
Cohesion: 0.44
Nodes (9): l_exemple_retroaction_montre_des_trainees(), rendre(), rendre_a_position(), rendre_cadrage(), rendre_depuis(), rendre_images(), rendre_images_avec(), rendre_images_depuis() (+1 more)

### Community 150 - "Lecteur audio (`audio.lecteur`)"
Cohesion: 0.29
Nodes (6): Canaux, Commandes (interface, MCP), Lecteur audio (`audio.lecteur`), Paramètres, Sans carte son, Tests

### Community 151 - "package.json"
Cohesion: 0.14
Nodes (13): astro, @astrojs/starlight, dependencies, astro, @astrojs/starlight, name, private, scripts (+5 more)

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
Nodes (6): Commande, Aide, Catalogue, Info, Interface, Snapshot

### Community 161 - "Disposition"
Cohesion: 0.33
Nodes (6): Disposition, Aleatoire, Cercle, Grille, Orbites, Sphere

### Community 162 - "liaison.rs"
Cohesion: 0.27
Nodes (7): nom_source(), est_liable(), ligne(), resume(), source_canal(), sources(), texte_valeur()

### Community 163 - "ouvrir"
Cohesion: 0.67
Nodes (5): flux_cpal(), ouvrir(), ouvrir_pulse(), ouvrir_sortie(), ouvrir_sortie_systeme()

### Community 164 - "sectionNoeud"
Cohesion: 0.24
Nodes (11): Annexe : le nœud Particules (`texture.particules`), Performance mesurée, bornes(), cellule(), nombre(), oui(), sectionCanaux(), sectionNoeud() (+3 more)

### Community 165 - "operateurs/canaux_horloge.rs"
Cohesion: 0.80
Nodes (4): assert_proche(), canal(), signature_6_8_et_retour_a_zero(), tempo_et_signature_4_4()

### Community 166 - "Interface de Projekt (refonte UI/UX)"
Cohesion: 0.17
Nodes (11): Barre d'outils (sous le menu), Captures avant / après, Glisser-déposer de fichiers, Interface de Projekt (refonte UI/UX), Menus contextuels (clic droit), Mise en page mémorisée, Notifications (toasts), Nœuds 3D et Lecteur audio (+3 more)

### Community 167 - "TamponCode"
Cohesion: 0.31
Nodes (3): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode

### Community 168 - "bibliotheque.rs"
Cohesion: 0.44
Nodes (7): enregistrer_dans(), Entree, exporter(), lire(), lister(), nom_de_fichier(), un_composant_enregistre_dans_la_bibliotheque_se_reimporte()

### Community 169 - "Projekt par MCP"
Cohesion: 0.20
Nodes (9): `audio.analyse` : source et périphérique, Canaux (sources de modulation), Commandes de `apply_commands`, Méthode, Performance, Projekt par MCP, Rétroaction (traînées, échos), Shaders WGSL (`texture.shader`) (+1 more)

### Community 171 - "EngineError"
Cohesion: 0.13
Nodes (12): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND, EngineError, Adaptateur, Graphe (+4 more)

### Community 172 - "Projekt Link (plugin VST3)"
Cohesion: 0.18
Nodes (9): Compilation, Installation, Macros, Master : fenêtre du plugin, Master : paramètres, capture, lancement, Notion de Slot, Projekt Link (plugin VST3), Réglages dans Ableton Live (+1 more)

### Community 173 - "depannage.md"
Cohesion: 0.20
Nodes (9): J'ai fait une erreur, L'image est noire, La vidéo ne se lit pas, Le plein écran n'est pas sur le bon écran, Le projet est lent, Où demander de l'aide ?, Pas de son analysé (les valeurs audio restent à zéro), Un projet ne s'ouvre pas ou un nœud est « inconnu » (+1 more)

### Community 174 - "guide/interface.md"
Cohesion: 0.20
Nodes (9): Ajouter un nœud, de trois façons, Annuler, rétablir, Enregistrer, Ensuite, Le clic droit, Les notifications, Les zones de l'écran, Notes, cadres et composants (+1 more)

### Community 175 - "Scène 3D : géométries, matériaux, lumières, caméra, rendu"
Cohesion: 0.20
Nodes (9): Cadence mesurée, Caméra, Limites, Lumière (`geometrie.lumiere`), Matériau (`geometrie.materiau`), Rendu 3D (`texture.rendu3d`), Scène 3D : géométries, matériaux, lumières, caméra, rendu, Shader WGSL de matériau (+1 more)

### Community 177 - "Deus Ex Solaris - clip Projekt"
Cohesion: 0.25
Nodes (7): Deus Ex Solaris - clip Projekt, Fichiers, Le graphe (ids), Lecture, Paramètres du shader (nœud 47), Règles, Structure du morceau (analyse du mp3)

### Community 178 - "DemandeCadrage"
Cohesion: 0.25
Nodes (3): sortie_par_defaut(), DemandeCadrage, png_borne()

### Community 180 - "operateurs/texture_retroaction.rs"
Cohesion: 0.39
Nodes (8): couleur(), FRAGMENT, la_chaine_classique_produit_des_trainees(), la_persistance_donne_la_meme_trainee_a_30_et_60_images_par_seconde(), rouge(), sans_cible_l_image_n_vaut_l_entree_de_n_moins_1(), trainee_apres_une_demi_seconde(), une_cible_inconnue_se_comporte_comme_sans_cible()

### Community 181 - "ParamValue"
Cohesion: 0.11
Nodes (14): est_chemin(), groupe_de(), parametre_type(), definition(), flottant(), ParamDef, ParamValue, Bool (+6 more)

### Community 182 - "Image"
Cohesion: 0.24
Nodes (4): Chargee, Dessin, empreinte(), Image

### Community 183 - "noeuds-liens.md"
Cohesion: 0.22
Nodes (8): D'où viennent les canaux ?, Ensuite, Exemple pas à pas : un flou qui pulse, Les modulations : faire bouger un réglage, Les paramètres, Les quatre types de ports, Relier deux nœuds, Se retrouver dans un gros projet

### Community 184 - "premier-projet.md"
Cohesion: 0.22
Nodes (8): 1. Lancer Projekt, 2. Ouvrir l'exemple « demo », 3. Comprendre ce que vous voyez, 4. Changer quelque chose, 5. Ajouter un nœud, 6. Le plein écran, 7. Enregistrer, Et ensuite ?

### Community 185 - "shader.md"
Cohesion: 0.22
Nodes (8): Aller plus loin, Ce que vous avez sous la main, Exemple 1 : des anneaux animés, Exemple 2 : modifier une image existante, Exemple 3 : une traînée avec la rétroaction, La règle de base, Le même effet en GLSL, Si le code a une erreur

### Community 186 - "Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris »"
Cohesion: 0.25
Nodes (7): Carte son externe, Claude Desktop, Contenu, Essai du clip, Installation, Projekt v3 pour Windows - paquet d'essai « Deus Ex Solaris », Source Fichier

### Community 187 - "sortie-performance.md"
Cohesion: 0.22
Nodes (8): Choisir le moteur graphique : PROJEKT_BACKEND, Ensuite, Envoyer l'image sur un écran, La cadence de rendu, La résolution, Les options en ligne de commande, Que faire si ça rame ?, Surveiller la fluidité

### Community 188 - "Mises à jour automatiques"
Cohesion: 0.25
Nodes (7): Essais, Fonctionnement, Installation, Manifeste, Mises à jour automatiques, Sécurité, Variables, options et désactivation

### Community 189 - "src/components/ThemeSelect.astro"
Cohesion: 0.29
Nodes (3): select, version, docVersion()

### Community 190 - "exemples.md"
Cohesion: 0.25
Nodes (7): Avec Ableton Live, Avec la 3D, Avec la vidéo, Comment s'en servir, Deus Ex Solaris (`deus-ex-solaris.projekt`), Le Soleil (`soleil.projekt`), Pour débuter

### Community 191 - "installer.md"
Cohesion: 0.25
Nodes (7): Et ensuite ?, L'avertissement SmartScreen, Linux, Mises à jour automatiques, Portable avec deux cartes graphiques, Vérifier que tout va bien, Windows

### Community 192 - "Moment"
Cohesion: 0.67
Nodes (3): Moment, Position, Temps

### Community 193 - "projekt-mcp/src/catalogue.rs"
Cohesion: 0.48
Nodes (5): catalogue_json(), FORMAT_CATALOGUE, le_catalogue_couvre_tout_le_registre(), types_de_noeuds(), un_type_decrit_ses_ports_et_ses_parametres()

### Community 194 - "Ajouter un nœud"
Cohesion: 0.29
Nodes (6): 1. La définition (projekt-graph), 3. Les tests, Ajouter un nœud, Conventions, Récapitulatif, Résolution et format : rien à faire

### Community 195 - "build-versions.sh"
Cohesion: 0.48
Nodes (5): add_json(), allege(), build_one(), donnees_ci(), build-versions.sh script

### Community 197 - "FrameFormat"
Cohesion: 0.33
Nodes (5): compacter(), FrameFormat, Nv12, Rgba, Yuv16

### Community 198 - "video-3d-datamosh.md"
Cohesion: 0.33
Nodes (5): Datamosh, Ensuite, Rétroaction, Scène 3D, Vidéo

### Community 199 - "[0.3.0] - 2026-11-29"
Cohesion: 0.40
Nodes (4): [0.3.0] - 2026-11-29, Corrections, Journal des modifications, Nouveautés

### Community 201 - "tsconfig.json"
Cohesion: 0.40
Nodes (4): astro/tsconfigs/strict, exclude, extends, include

### Community 202 - "guide/index.md"
Cohesion: 0.50
Nodes (3): Aller plus loin, Et la musique ?, Par où commencer ?

### Community 203 - "[0.3.0] - 2026-11-29"
Cohesion: 0.50
Nodes (3): [0.3.0] - 2026-11-29, Corrections, Nouveautés

## Knowledge Gaps
- **979 isolated node(s):** `projekt-v3`, `RACCOURCIS`, `Bibliotheque`, `Ouvrir`, `ImporterComposant` (+974 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 1503 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **30 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `operateurs/canaux_maths.rs`, `app.rs`, `recherche.rs`, `mesure_gpu.rs`, `diagnostic_audio.rs`, `Operateur`, `.panneau_parametres`, `Demande`, `projekt-graph/src/tests.rs`, `.evaluate`, `moteur`, `Engine`, `graph.rs`, `GraphError`, `rendre_cadrage`, `TextureNoeud`, `MesureGpu`, `operateurs/canaux_lissage.rs`, `performance.rs`, `operateurs/texture_datamosh.rs`, `courbes.rs`, `liaison.rs`, `afficher`, `operateurs/canaux_horloge.rs`, `TamponCode`, `bibliotheque.rs`, `Act`, `App`, `EngineError`, `.niveau`, `vue.rs`, `DemandeCadrage`, `App`, `operateurs/texture_retroaction.rs`, `ParamValue`, `Incoming`, `src/composant.rs`, `CommandeMcp`, `sync.rs`, `Contexte`, `modes_apercu.rs`, `repondre`, `src/mcp.rs`, `lier`, `apercus.rs`, `Command`, `Vue`, `operateurs/texture_video.rs`, `projekt-engine/src/lib.rs`, `operateurs/geometrie_import_gltf.rs`, `rangement.rs`, `NoeudCanaux`, `Requete`, `Rect`, `operateurs/canaux_declencheur.rs`, `.ui`, `operateurs/texture_flou.rs`, `operateurs/audio_analyse.rs`, `operateurs/texture_particules.rs`, `src/outils.rs`, `time`, `HoteMemoire`, `presse_papiers.rs`, `History`, `crate`?**
  _High betweenness centrality (0.158) - this node is a cross-community bridge._
- **Are the 2 inferred relationships involving `NodeId` (e.g. with `.describe_node()` and `.transport()`) actually correct?**
  _`NodeId` has 2 INFERRED edges - model-reasoned connections that need verification._
- **What connects `projekt-v3`, `RACCOURCIS`, `Bibliotheque` to the rest of the system?**
  _979 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `state.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.14039408866995073 - nodes in this community are weakly interconnected._
- **Why does `Contexte` connect `Contexte` to `operateurs/geometrie_instances.rs`, `operateurs/texture_glsl.rs`, `Video`, `Uniformes`, `Operateur`, `plein_ecran.rs`, `Phase`, `lier`, `NodeId`, `TextureNoeud`, `operateurs/texture_datamosh.rs`, `Image`, `projekt-engine/src/lib.rs`, `operateurs/geometrie_import_gltf.rs`, `AnalyseAudio`, `LinkSnapshot`?**
  _High betweenness centrality (0.061) - this node is a cross-community bridge._
- **Are the 133 inferred relationships involving `moteur()` (e.g. with `un_compute_ecrit_une_texture_puis_un_autre_la_relit()` and `les_ressources_sont_recreees_au_changement_de_taille()`) actually correct?**
  _`moteur()` has 133 INFERRED edges - model-reasoned connections that need verification._
- **Should `app.rs` be split into smaller, more focused modules?**
  _Cohesion score 0.07017543859649122 - nodes in this community are weakly interconnected._
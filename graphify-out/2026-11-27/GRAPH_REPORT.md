# Graph Report - noeud-shader-glsl-traduit-par-naga  (2026-11-27)

## Corpus Check
- 108 files · ~63,176 words
- Verdict: corpus is large enough that graph structure adds value.
- Unclassified: 10 file(s) not represented in the graph (top: (none) 4, .projekt 3, .toml 2)

## Summary
- 1283 nodes · 2735 edges · 78 communities (59 shown, 19 thin omitted)
- Extraction: 94% EXTRACTED · 6% INFERRED · 0% AMBIGUOUS · INFERRED: 161 edges (avg confidence: 0.85)
- Token cost: 0 input · 0 output

## Graph Freshness
- Built from commit: `0b4ff948`
- Run `git rev-parse HEAD` and compare to check if the graph is stale.
- Run `graphify update .` after code changes (no API cost).

## Community Hubs (Navigation)
- crate
- NodeId
- App
- master.rs
- NodeKindDef
- Contexte
- Operateur
- osc.rs
- cli.rs
- projet.rs
- projekt-graph/src/tests.rs
- Params
- emitter.rs
- plein_ecran.rs
- Projekt Link (plugin VST3)
- Engine
- Graph
- resolution.rs
- Emitter
- sender.rs
- GraphError
- plugin/src/lib.rs
- Contexte<'a>
- VideoDecoder
- ParamValue
- queue.rs
- operateurs/texture_glsl.rs
- History
- HwBackend
- ProjektLinkMaster
- Command
- TextureNoeud
- Décodage vidéo matériel de Projekt v3 : essai
- ProjektLinkNotes
- ProjektLinkFx
- TamponCode
- operateur.rs
- Glsl
- projekt-video-probe.rs
- decoder.rs
- Ajouter un nœud
- Event
- .process
- .ouvrir_avec
- operateurs/texture_shader.rs
- master_ui.rs
- projekt-link/src/lib.rs
- AudioIOLayout
- headless.rs
- .resoudre_sortie_texture
- Registry
- EngineError
- Projekt v3 sous Windows
- .new
- ParamKind
- VideoError
- GestureKey
- PortType
- Projekt v3
- Composite
- ModeResolution
- Flou
- projekt-link/build-windows.sh
- scripts/build-windows.sh
- projekt-app
- ffmpeg-dev.sh
- video-probe.sh
- noeuds/canaux_horloge.rs
- noeuds/sortie_ecran.rs
- noeuds/texture_degrade.rs
- noeuds/texture_recadrage.rs
- projekt_link
- check-rust.sh
- test-plugin.sh
- projekt-video
- Ring<T>

## God Nodes (most connected - your core abstractions)
1. `NodeId` - 107 edges
2. `param()` - 49 edges
3. `Engine` - 44 edges
4. `moteur()` - 44 edges
5. `NodeKindDef` - 44 edges
6. `ajouter()` - 42 edges
7. `App` - 40 edges
8. `GraphError` - 37 edges
9. `Command` - 35 edges
10. `Contexte` - 34 edges

## Surprising Connections (you probably didn't know these)
- `info()` --calls--> `creer_headless()`  [INFERRED]
  crates/projekt-app/src/cli.rs → crates/projekt-engine/src/headless.rs
- `rendre_images()` --calls--> `creer_headless()`  [INFERRED]
  crates/projekt-app/src/cli.rs → crates/projekt-engine/src/headless.rs
- `la_frappe_est_envoyee_apres_le_delai_en_une_entree()` --calls--> `appliquer()`  [INFERRED]
  crates/projekt-app/src/code.rs → crates/projekt-app/src/sync.rs
- `configuration_eframe()` --calls--> `backends()`  [INFERRED]
  crates/projekt-app/src/gpu.rs → crates/projekt-engine/src/headless.rs
- `creer_texture()` --calls--> `format_wgpu()`  [INFERRED]
  crates/projekt-engine/src/lib.rs → crates/projekt-engine/src/operateur.rs

## Import Cycles
- 2-file cycle: `crates/projekt-engine/src/headless.rs -> crates/projekt-engine/src/lib.rs -> crates/projekt-engine/src/headless.rs`
- 2-file cycle: `crates/projekt-engine/src/operateur.rs -> crates/projekt-engine/src/plein_ecran.rs -> crates/projekt-engine/src/operateur.rs`

## Communities (78 total, 19 thin omitted)

### Community 0 - "crate"
Cohesion: 0.07
Nodes (69): amplitude_nulle_donne_zero_et_graine_change_le_bruit(), borne_deterministe_et_variable(), canal(), ligne_invalide_signalee(), plusieurs_canaux_nommes(), assert_proche(), canal_absent_signale(), enveloppe_attaque_maintien_relache() (+61 more)

### Community 1 - "NodeId"
Cohesion: 0.06
Nodes (28): Apercus, ajout(), appliquer(), appliquer_deplacements(), commande_delier(), commande_relier(), commande_supprimer(), commande_vider_entree() (+20 more)

### Community 2 - "App"
Cohesion: 0.06
Nodes (35): Act, Annuler, BasculerSortie, ChoisirEcran, ChoisirSortie, Enregistrer, EnregistrerSous, Nouveau (+27 more)

### Community 3 - "master.rs"
Cohesion: 0.06
Nodes (28): build_spec(), default_path(), default_path_with(), defaut_windows(), defaut_wine_home_puis_utilisateur(), echec_lisible(), env(), is_wine() (+20 more)

### Community 4 - "NodeKindDef"
Cohesion: 0.05
Nodes (19): definition(), definition(), definition(), definition(), definition(), definition(), definition(), definition() (+11 more)

### Community 5 - "Contexte"
Cohesion: 0.07
Nodes (19): Contexte, Degrade, .FRAGMENT, Mix, .ENTREES, .FRAGMENT, Niveaux, .ENTREES (+11 more)

### Community 6 - "Operateur"
Cohesion: 0.07
Nodes (18): Operateur, Resultat, Canaux, Image, Inchange, Relais, Valeur, Bruit (+10 more)

### Community 7 - "osc.rs"
Cohesion: 0.12
Nodes (27): audio(), ctl(), decode_status(), enc(), encode_audio(), encode_control(), encode_event(), encode_hello() (+19 more)

### Community 8 - "cli.rs"
Cohesion: 0.09
Nodes (18): AIDE, analyser(), Commande, Aide, Info, Interface, Snapshot, Version (+10 more)

### Community 9 - "projet.rs"
Cohesion: 0.16
Nodes (12): annuler_jusqu_a_l_etat_enregistre_rend_non_modifie(), Configuration, DEMO, dossier_temp(), ecrire(), enregistrer_puis_ouvrir_redonne_le_meme_graphe(), la_demo_est_valide_et_complete(), la_resolution_du_projet_compte_comme_une_modification() (+4 more)

### Community 10 - "projekt-graph/src/tests.rs"
Cohesion: 0.14
Nodes (18): add(), aller_retour(), c(), chargement_refuse_un_compteur_ou_un_identifiant_incoherent(), commandes_et_inverses(), connect(), lot_atomique_annule_en_cas_d_erreur(), nom_vide_refuse_au_chargement_et_a_la_restauration() (+10 more)

### Community 11 - "Params"
Cohesion: 0.09
Nodes (15): Params, avancer(), Declencheur, niveau(), Phase, Attaque, Impulsion, Maintien (+7 more)

### Community 12 - "emitter.rs"
Cohesion: 0.17
Nodes (19): controls(), drain(), Frame, MACRO_RESYNC_SECONDS, MACRO_THRESHOLD, macros_of(), macros_seuil_et_resynchro(), master_pas_de_commande_sur_notes() (+11 more)

### Community 13 - "plein_ecran.rs"
Cohesion: 0.12
Nodes (8): plein_ecran!, nettoyer_erreur(), OperateurPleinEcran, passe(), PipelinePleinEcran, PleinEcran, .ENTREES, .FRAGMENT

### Community 14 - "Projekt Link (plugin VST3)"
Cohesion: 0.08
Nodes (22): Capture, Côté Projekt, Deux plugins dans le même binaire, Export hors ligne, Identification, Messages, Messages plugin vers Projekt, Messages Projekt vers plugin (+14 more)

### Community 15 - "Engine"
Cohesion: 0.12
Nodes (4): Engine, EvalReport, rouge(), Texture

### Community 16 - "Graph"
Cohesion: 0.16
Nodes (6): Graph, Link, Node, PortRef, pref(), resolution_valide()

### Community 17 - "resolution.rs"
Cohesion: 0.12
Nodes (12): MODEL_VERSION, CadrageEntree, EnregistrementNoeud, definir_noeud!, COTE_MAX, PARAM_FORMAT, PARAM_HAUTEUR, PARAM_LARGEUR (+4 more)

### Community 18 - "Emitter"
Cohesion: 0.19
Nodes (10): audio_blocs_de_512_et_positions(), audio_debordement_compte_sans_bloquer(), audio_part_si_status_capture_arme_meme_parametre_faux(), audio_rien_si_non_arme_et_saut_de_lecture(), AudioPush, Emitter, setup_master(), to_i16() (+2 more)

### Community 19 - "sender.rs"
Cohesion: 0.15
Nodes (11): bouclage_udp(), HELLO_PERIOD, Kind, Fx, Master, Notes, MasterParts, POLL (+3 more)

### Community 20 - "GraphError"
Cohesion: 0.10
Nodes (19): GraphError, CompteurIncoherent, Cycle, EntreeOccupee, HorsPlage, IdentifiantIncoherent, Json, LienIntrouvable (+11 more)

### Community 21 - "plugin/src/lib.rs"
Cohesion: 0.16
Nodes (4): Link, LinkParams, macro_param(), MasterParams

### Community 22 - "Contexte<'a>"
Cohesion: 0.16
Nodes (3): Contexte<'a>, format_wgpu(), Ressources

### Community 23 - "VideoDecoder"
Cohesion: 0.16
Nodes (7): compacter(), StreamInfo, VideoDecoder, FrameFormat, Nv12, Rgba, VideoFrame

### Community 24 - "ParamValue"
Cohesion: 0.14
Nodes (10): parametres_communs(), ParamDef, ParamValue, Bool, Couleur, Float, Int, Texte (+2 more)

### Community 25 - "queue.rs"
Cohesion: 0.19
Nodes (6): channel(), Consumer, Consumer<T>, entre_threads(), Producer<T>, Ring

### Community 26 - "operateurs/texture_glsl.rs"
Cohesion: 0.17
Nodes (9): code_valide_se_traduit_en_wgsl(), ENTREES, erreur_rapportee_a_la_ligne_du_code(), erreurs_naga(), FIN_IMAGE, FIN_MAIN_IMAGE, fonction_absente_signalee(), PREAMBULE (+1 more)

### Community 28 - "HwBackend"
Cohesion: 0.15
Nodes (6): HwBackend, Aucun, Auto, Cuda, D3d11va, Vaapi

### Community 29 - "ProjektLinkMaster"
Cohesion: 0.15
Nodes (9): MasterHandle, ProjektLinkMaster, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION (+1 more)

### Community 30 - "Command"
Cohesion: 0.16
Nodes (12): check_pos(), Command, AddNode, Batch, Connect, Disconnect, MoveNode, RemoveNode (+4 more)

### Community 31 - "TextureNoeud"
Cohesion: 0.23
Nodes (7): creer_texture(), EtatNoeud, texture_de(), TextureNoeud, FormatTexture, Rgba16Float, Rgba8

### Community 32 - "Décodage vidéo matériel de Projekt v3 : essai"
Cohesion: 0.15
Nodes (12): Ce qui a été construit, Ce qui marche, Ce qui ne marche pas, et pourquoi, Chaîne de décodage, Décodage vidéo matériel de Projekt v3 : essai, Linux natif, Pistes zéro-copie vers wgpu (hors périmètre, non essayées), Provenance de l'archive (risque accepté) (+4 more)

### Community 33 - "ProjektLinkNotes"
Cohesion: 0.15
Nodes (11): .MIDI_INPUT, .MIDI_INPUT, ProjektLinkNotes, .EMAIL, .MIDI_INPUT, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL (+3 more)

### Community 34 - "ProjektLinkFx"
Cohesion: 0.15
Nodes (11): ProjektLinkFx, .EMAIL, .NAME, .SAMPLE_ACCURATE_AUTOMATION, .URL, .VENDOR, .VERSION, .VST3_CLASS_ID (+3 more)

### Community 35 - "TamponCode"
Cohesion: 0.27
Nodes (3): DELAI, la_frappe_est_envoyee_apres_le_delai_en_une_entree(), TamponCode

### Community 36 - "operateur.rs"
Cohesion: 0.18
Nodes (5): creer_par_defaut(), Entree, FabriqueOperateur, fabriques(), operateur!

### Community 37 - "Glsl"
Cohesion: 0.18
Nodes (5): Glsl, utilise_le_temps(), source_shader(), entete(), OperateurPleinEcran<T>

### Community 38 - "projekt-video-probe.rs"
Cohesion: 0.24
Nodes (8): Args, lire_args(), main(), passe(), DecodeStage, Convert, Decode, Transfer

### Community 39 - "decoder.rs"
Cohesion: 0.20
Nodes (3): DecoderOptions, init_ffmpeg(), ordre_auto()

### Community 40 - "Ajouter un nœud"
Cohesion: 0.17
Nodes (11): 1. La définition (projekt-graph), 2. L'opérateur (projekt-engine), 3. Les tests, Ajouter un nœud, Cas courant : une passe plein écran, Cas général : implémenter `Operateur`, Conventions, Lire un autre nœud : la rétroaction sans cycle (+3 more)

### Community 41 - "Event"
Cohesion: 0.17
Nodes (12): Control, Black, Capture, Export, ExportCancel, Fullscreen, Scene, Event (+4 more)

### Community 43 - ".ouvrir_avec"
Cohesion: 0.24
Nodes (4): choisir_format(), codec_supporte(), creer_peripherique(), hw_params()

### Community 44 - "operateurs/texture_shader.rs"
Cohesion: 0.20
Nodes (5): ADAPTATEUR_EFFET, ENTREES, PREAMBULE_SHADER, Shader, utilise_le_temps()

### Community 45 - "master_ui.rs"
Cohesion: 0.20
Nodes (6): capture_label(), editor(), EXPORT_FORMATS, HEIGHT, UiState, WIDTH

### Community 46 - "projekt-link/src/lib.rs"
Cohesion: 0.22
Nodes (9): AUDIO_BLOCK_FRAMES, AUDIO_BLOCK_MAX_FRAMES, AUDIO_QUEUE_BLOCKS, DEFAULT_PORT, parse_port(), port_from_env(), QUEUE_CAPACITY, start() (+1 more)

### Community 47 - "AudioIOLayout"
Cohesion: 0.31
Nodes (3): .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS, .AUDIO_IO_LAYOUTS

### Community 48 - "headless.rs"
Cohesion: 0.27
Nodes (5): backends(), backends_depuis(), creer_headless(), Headless, VARIABLE_BACKEND

### Community 51 - "EngineError"
Cohesion: 0.28
Nodes (7): EngineError, Adaptateur, Graphe, Lecture, PasDeTexture, Peripherique, f16_vers_f32()

### Community 52 - "Projekt v3 sous Windows"
Cohesion: 0.22
Nodes (8): Arborescence livrée, Choix de la cible, Compiler, Dépendances du .exe, Essais sous Wine, Modifications du code, Projekt v3 sous Windows, Reste à tester sur un vrai PC Windows

### Community 54 - "ParamKind"
Cohesion: 0.25
Nodes (8): ParamKind, Bool, Couleur, Float, Int, Texte, Vec2, Vec3

### Community 55 - "VideoError"
Cohesion: 0.32
Nodes (6): err(), VideoError, AcceleraterInconnu, AccelerateurIndisponible, AucunFluxVideo, Ffmpeg

### Community 56 - "GestureKey"
Cohesion: 0.48
Nodes (6): auto_key(), Entry, GestureKey, Custom, Move, Param

### Community 57 - "PortType"
Cohesion: 0.29
Nodes (4): PortType, Canaux, Geometrie, Valeur

### Community 58 - "Projekt v3"
Cohesion: 0.29
Nodes (6): Compiler, Organisation, Projekt v3, Tests, Vidéo, Windows

### Community 59 - "Composite"
Cohesion: 0.40
Nodes (3): Composite, .ENTREES, .FRAGMENT

### Community 60 - "ModeResolution"
Cohesion: 0.40
Nodes (4): ModeResolution, Fixee, Heritee, Projet

### Community 62 - "projekt-link/build-windows.sh"
Cohesion: 0.50
Nodes (3): CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, build-windows.sh script

### Community 63 - "scripts/build-windows.sh"
Cohesion: 0.50
Nodes (3): CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER, CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS, build-windows.sh script

### Community 65 - "projekt-app"
Cohesion: 1.00
Nodes (3): projekt-app, projekt-engine, projekt-graph

## Knowledge Gaps
- **253 isolated node(s):** `AUTOSAVE`, `Editeur`, `Visionneuse`, `Nouveau`, `Ouvrir` (+248 more)
  These have ≤1 connection - possible missing edges or undocumented components. (Counts symbols only; 412 node(s) total have ≤1 connection when file, concept and rationale nodes are included.)
- **19 thin communities (<3 nodes) omitted from report** — run `graphify query` to explore isolated nodes.

## Suggested Questions
_Questions this graph is uniquely positioned to answer:_

- **Why does `NodeId` connect `NodeId` to `crate`, `App`, `TamponCode`, `Contexte`, `Operateur`, `projekt-graph/src/tests.rs`, `Engine`, `Graph`, `.resoudre_sortie_texture`, `EngineError`, `GraphError`, `Contexte<'a>`, `GestureKey`, `History`, `Command`, `TextureNoeud`?**
  _High betweenness centrality (0.215) - this node is a cross-community bridge._
- **Are the 37 inferred relationships involving `param()` (e.g. with `amplitude_nulle_donne_zero_et_graine_change_le_bruit()` and `borne_deterministe_et_variable()`) actually correct?**
  _`param()` has 37 INFERRED edges - model-reasoned connections that need verification._
- **What connects `AUTOSAVE`, `Editeur`, `Visionneuse` to the rest of the system?**
  _253 weakly-connected nodes found - possible documentation gaps or missing edges._
- **Should `crate` be split into smaller, more focused modules?**
  _Cohesion score 0.0740563784042045 - nodes in this community are weakly interconnected._
- **Why does `Contexte` connect `Contexte` to `NodeId`, `operateur.rs`, `Glsl`, `Operateur`, `Params`, `Contexte<'a>`, `Composite`, `Flou`, `TextureNoeud`?**
  _High betweenness centrality (0.054) - this node is a cross-community bridge._
- **Are the 33 inferred relationships involving `moteur()` (e.g. with `amplitude_nulle_donne_zero_et_graine_change_le_bruit()` and `borne_deterministe_et_variable()`) actually correct?**
  _`moteur()` has 33 INFERRED edges - model-reasoned connections that need verification._
- **Should `NodeId` be split into smaller, more focused modules?**
  _Cohesion score 0.06464883925947693 - nodes in this community are weakly interconnected._
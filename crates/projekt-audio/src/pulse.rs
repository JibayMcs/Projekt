//! Capture PulseAudio / PipeWire (protocole pulse) sous Linux : les sources « monitor » (ce que
//! joue chaque sortie) sont listées et capturées directement, sans `pactl`.
//!
//! La capture ouvre la source en flux d'enregistrement (`libpulse-simple`) en float 32 bits,
//! stéréo à 48 kHz ; le mono est calculé par la couche appelante (même forme que cpal).

use libpulse_binding::callbacks::ListResult;
use libpulse_binding::context::{Context, FlagSet as ContextFlags, State as ContextState};
use libpulse_binding::mainloop::standard::{IterateResult, Mainloop};
use libpulse_binding::sample::{Format, Spec};
use libpulse_binding::stream::Direction;
use libpulse_simple_binding::Simple;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{SyncSender, TrySendError};

/// Source PulseAudio désignant le monitor du sink par défaut (la sortie système).
pub const MONITEUR_SYSTEME: &str = "@DEFAULT_MONITOR@";

/// Fréquence et canaux demandés à PulseAudio (il rééchantillonne au besoin).
pub const FREQUENCE: u32 = 48_000;
const CANAUX: u8 = 2;
/// Frames par bloc lu (10 ms à 48 kHz).
const FRAMES_PAR_BLOC: usize = 480;

/// Sorties du serveur PulseAudio / PipeWire : (source monitor du sink, description lisible du sink).
pub fn moniteurs() -> Result<Vec<(String, String)>, String> {
    let ml = Rc::new(RefCell::new(
        Mainloop::new().ok_or("boucle PulseAudio impossible")?,
    ));
    let mut ctx = Context::new(&*ml.borrow(), "Projekt").ok_or("contexte PulseAudio impossible")?;
    ctx.connect(None, ContextFlags::NOFLAGS, None)
        .map_err(|e| format!("connexion PulseAudio : {e}"))?;
    loop {
        iterer(&ml)?;
        match ctx.get_state() {
            ContextState::Ready => break,
            ContextState::Failed | ContextState::Terminated => {
                return Err("connexion PulseAudio refusée".into());
            }
            _ => {}
        }
    }
    let trouves = Rc::new(RefCell::new(Vec::new()));
    let fini = Rc::new(Cell::new(false));
    let (t, f) = (trouves.clone(), fini.clone());
    let _operation = ctx.introspect().get_sink_info_list(move |resultat| match resultat {
        ListResult::Item(info) => {
            if let Some(moniteur) = info.monitor_source_name.as_deref() {
                let description = info
                    .description
                    .as_deref()
                    .or(info.name.as_deref())
                    .unwrap_or(moniteur);
                t.borrow_mut()
                    .push((moniteur.to_string(), description.to_string()));
            }
        }
        ListResult::End | ListResult::Error => f.set(true),
    });
    while !fini.get() {
        iterer(&ml)?;
    }
    ctx.disconnect();
    Ok(trouves.take())
}

/// Un tour de la boucle d'événements PulseAudio, bloquant.
fn iterer(ml: &Rc<RefCell<Mainloop>>) -> Result<(), String> {
    match ml.borrow_mut().iterate(true) {
        IterateResult::Success(_) => Ok(()),
        IterateResult::Quit(_) | IterateResult::Err(_) => {
            Err("boucle PulseAudio interrompue".into())
        }
    }
}

/// Ouvre un flux d'enregistrement sur `source` (nom de source, ou [`MONITEUR_SYSTEME`]).
pub fn ouvrir(source: &str) -> Result<Simple, String> {
    let spec = Spec {
        format: Format::FLOAT32NE,
        channels: CANAUX,
        rate: FREQUENCE,
    };
    Simple::new(
        None,
        "Projekt",
        Direction::Record,
        Some(source),
        "Analyse audio",
        &spec,
        None,
        None,
    )
    .map_err(|e| format!("capture PulseAudio « {source} » : {e}"))
}

/// Lit le flux et envoie des blocs mono jusqu'à ce que le récepteur soit lâché (retour `Ok`) ou
/// qu'une lecture échoue. Un bloc est jeté quand le canal est plein, comme pour cpal.
pub fn lire(flux: Simple, tx: SyncSender<Vec<f32>>) -> Result<(), String> {
    let canaux = usize::from(CANAUX);
    let mut octets = vec![0u8; FRAMES_PAR_BLOC * canaux * 4];
    loop {
        flux.read(&mut octets)
            .map_err(|e| format!("lecture PulseAudio : {e}"))?;
        let mono: Vec<f32> = octets
            .chunks_exact(canaux * 4)
            .map(|frame| {
                let somme: f32 = frame
                    .chunks_exact(4)
                    .map(|s| f32::from_ne_bytes([s[0], s[1], s[2], s[3]]))
                    .sum();
                somme / canaux as f32
            })
            .collect();
        match tx.try_send(mono) {
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => return Ok(()),
        }
    }
}

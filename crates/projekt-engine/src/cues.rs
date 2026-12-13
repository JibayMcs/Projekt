//! Playing presets and cues: recall with a fade, without copying the graph.
//!
//! A recall ([`CuePlayer::trigger`]) writes the target values of the preset to the graph at once,
//! in one undoable batch: the project file and the parameters panel show the destination state,
//! and a single undo goes back to the previous state. The fade is runtime state of the player:
//! during it, [`CuePlayer::tick`] computes, for each parameter of the preset, the value between
//! where it was and where it goes (see [`projekt_graph::interpolate`]: numbers, vectors and
//! colors move, integers, toggles and texts switch at mid-fade), and the engine evaluates the
//! nodes with these values in place of the graph's ([`crate::Engine::set_param_overrides`]). Only
//! the faded parameters are touched, and only while the fade lasts; a parameter bound to a channel
//! keeps following its channel.
//!
//! A parameter changed by someone else during the fade (a slider, an undo, the MCP) leaves the
//! fade: its graph value wins at once. Undoing the recall thus stops the fade.
//!
//! Triggers come from the interface (GO, previous, a cue or a preset), the MCP, and the
//! `channels.cue` nodes, which ask through the engine ([`crate::Engine::take_cue_requests`]) on
//! a rising edge of a parameter or an input channel (a MIDI controller or note through
//! `channels.midi_in`, see `docs/dev/td/presets.md`).

use std::collections::BTreeMap;

use projekt_graph::{Command, FadeCurve, Graph, History, NodeId, ParamValue, PresetId, interpolate};

/// Values that replace the graph's during a fade, by node then parameter.
pub type ParamOverrides = BTreeMap<NodeId, BTreeMap<String, ParamValue>>;

/// What to play.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CueAction {
    /// The cue after the current one (the first one if none is current): GO.
    Next,
    /// The cue before the current one.
    Previous,
    /// The cue at this position of the list (from 0).
    Go(usize),
    /// A preset outside the cue list, with its own fade.
    Recall { preset: PresetId, fade: f32, curve: FadeCurve },
}

/// State of the cue list read by the `channels.cue` nodes.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CueStatus {
    /// Position of the current cue (from 0), `None` before the first GO.
    pub current: Option<usize>,
    /// Progress of the fade in time, 0 to 1 (1 when no fade runs).
    pub progress: f32,
    pub fading: bool,
    /// Number of cues of the list.
    pub count: usize,
}

/// One faded parameter.
#[derive(Debug, Clone)]
struct Track {
    node: NodeId,
    param: String,
    from: ParamValue,
    to: ParamValue,
}

#[derive(Debug, Clone)]
struct Fade {
    /// Preset the fade goes to.
    preset: PresetId,
    tracks: Vec<Track>,
    /// Start of the fade, in seconds of the caller's clock.
    start: f64,
    duration: f32,
    curve: FadeCurve,
}

/// Plays the presets and the cue list of a project (see the module documentation).
#[derive(Debug, Clone, Default)]
pub struct CuePlayer {
    current: Option<usize>,
    fade: Option<Fade>,
    overrides: ParamOverrides,
    progress: f32,
}

impl CuePlayer {
    /// Position of the current cue, `None` before the first GO.
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// True while a fade runs.
    pub fn fading(&self) -> bool {
        self.fade.is_some()
    }

    /// Preset the running fade goes to, whatever asked for it (a pad, a key, MIDI, GO, back);
    /// `None` when no fade runs.
    pub fn fading_preset(&self) -> Option<PresetId> {
        self.fade.as_ref().map(|f| f.preset)
    }

    /// Status for the `channels.cue` nodes (see [`crate::Engine::set_cue_status`]).
    pub fn status(&self, graph: &Graph) -> CueStatus {
        CueStatus {
            current: self.current,
            progress: if self.fade.is_some() { self.progress } else { 1.0 },
            fading: self.fade.is_some(),
            count: graph.show().cues().len(),
        }
    }

    /// Forgets the current cue and stops the fade (another project is opened).
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Plays `action` at instant `now` (seconds): writes the target values to the history in one
    /// undoable batch, then starts the fade from the values shown right now (those of a fade in
    /// progress included). Returns false when there is nothing to play (end of the list, no
    /// cue); the history is untouched then.
    pub fn trigger(&mut self, history: &mut History, action: CueAction, now: f64) -> Result<bool, String> {
        let show = history.graph().show();
        let (cue, preset, fade, curve) = match action {
            CueAction::Recall { preset, fade, curve } => (None, preset, fade, curve),
            CueAction::Next | CueAction::Previous | CueAction::Go(_) => {
                let index = match (action, self.current) {
                    (CueAction::Go(i), _) => Some(i),
                    (CueAction::Next, None) => Some(0),
                    (CueAction::Next, Some(i)) => Some(i + 1),
                    (CueAction::Previous, Some(i)) => i.checked_sub(1),
                    _ => None,
                };
                let Some(c) = index.and_then(|i| show.cues().get(i).map(|c| (i, c))) else { return Ok(false) };
                (Some(c.0), c.1.preset, c.1.fade, c.1.curve)
            }
        };
        let p = show.preset(preset).ok_or_else(|| projekt_graph::GraphError::UnknownPreset(preset).to_string())?;
        let changes = history.graph().recall_values(&p.values);
        // Start from what is shown: a fade cut short goes on from its current values.
        let tracks: Vec<Track> = changes
            .into_iter()
            .map(|(node, param, current, to)| {
                let from = self.overrides.get(&node).and_then(|m| m.get(&param)).cloned().unwrap_or(current);
                Track { node, param, from, to }
            })
            .collect();
        let commands: Vec<Command> =
            tracks.iter().map(|t| Command::SetParam { node: t.node, param: t.param.clone(), value: t.to.clone() }).collect();
        if !commands.is_empty() {
            history.apply_batch(commands).map_err(|e| e.to_string())?;
        }
        if cue.is_some() {
            self.current = cue;
        }
        let fade = if fade.is_finite() { fade.max(0.0) } else { 0.0 };
        self.fade = (fade > 0.0 && !tracks.is_empty()).then_some(Fade { preset, tracks, start: now, duration: fade, curve });
        self.progress = 0.0;
        self.overrides.clear();
        Ok(true)
    }

    /// Advances the fade to instant `now` and returns the values the engine must use in place of
    /// the graph's (empty when no fade runs). A parameter whose graph value is no longer the
    /// target of the fade (changed meanwhile, undo) leaves the fade.
    pub fn tick(&mut self, graph: &Graph, now: f64) -> &ParamOverrides {
        self.overrides.clear();
        let Some(f) = self.fade.as_mut() else { return &self.overrides };
        f.tracks.retain(|t| graph.node(t.node).and_then(|n| n.params.get(&t.param)) == Some(&t.to));
        let progress = if f.duration > 0.0 { ((now - f.start) / f64::from(f.duration)).clamp(0.0, 1.0) as f32 } else { 1.0 };
        self.progress = progress;
        if progress >= 1.0 || f.tracks.is_empty() {
            self.fade = None;
            self.progress = 1.0;
            return &self.overrides;
        }
        let mix = f.curve.apply(progress);
        for t in &f.tracks {
            self.overrides.entry(t.node).or_default().insert(t.param.clone(), interpolate(&t.from, &t.to, mix));
        }
        &self.overrides
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Cue, ParamValue as V};

    fn add(h: &mut History, kind: &str) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap()
    }

    fn set(h: &mut History, node: NodeId, param: &str, value: V) {
        h.apply(Command::SetParam { node, param: param.into(), value }).unwrap();
    }

    /// A counter at threshold 0 / modulo 0 (preset A) and 1 / 8 (preset B), two cues A then B
    /// with a 2 s linear fade; the graph ends at A.
    fn scene() -> (History, NodeId) {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "channels.counter");
        set(&mut h, n, "threshold", V::Float(0.0));
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![n] }).unwrap();
        set(&mut h, n, "threshold", V::Float(1.0));
        set(&mut h, n, "modulo", V::Int(8));
        h.apply(Command::CapturePreset { name: "B".into(), nodes: vec![n] }).unwrap();
        let (a, b) = (PresetId(1), PresetId(2));
        h.apply(Command::SetCues { cues: vec![Cue::new(a, 2.0, FadeCurve::Linear), Cue::new(b, 2.0, FadeCurve::Linear)] }).unwrap();
        set(&mut h, n, "threshold", V::Float(0.0));
        set(&mut h, n, "modulo", V::Int(0));
        (h, n)
    }

    fn shown(p: &ParamOverrides, n: NodeId, param: &str) -> Option<V> {
        p.get(&n).and_then(|m| m.get(param)).cloned()
    }

    #[test]
    fn go_fades_numbers_and_switches_integers_at_mid_fade() {
        let (mut h, n) = scene();
        let mut player = CuePlayer::default();
        // First GO: cue 0 (preset A), already the state of the graph: nothing to fade.
        assert!(player.trigger(&mut h, CueAction::Next, 0.0).unwrap());
        assert_eq!(player.current(), Some(0));
        assert!(!player.fading());
        // Second GO: cue 1 (preset B), written at once to the graph.
        let before = h.graph().clone();
        assert!(player.trigger(&mut h, CueAction::Next, 10.0).unwrap());
        assert_eq!(player.current(), Some(1));
        assert_eq!(h.graph().node(n).unwrap().params["threshold"], V::Float(1.0));
        let o = player.tick(h.graph(), 10.5).clone();
        assert_eq!(shown(&o, n, "threshold"), Some(V::Float(0.25)));
        assert_eq!(shown(&o, n, "modulo"), Some(V::Int(0)), "before mid-fade");
        let o = player.tick(h.graph(), 11.0).clone();
        assert_eq!(shown(&o, n, "threshold"), Some(V::Float(0.5)));
        assert_eq!(shown(&o, n, "modulo"), Some(V::Int(8)), "from mid-fade");
        assert!((player.status(h.graph()).progress - 0.5).abs() < 1e-6);
        // End of the fade: no override left, the graph holds the target.
        assert!(player.tick(h.graph(), 12.0).is_empty());
        assert!(!player.fading());
        assert_eq!(player.status(h.graph()), CueStatus { current: Some(1), progress: 1.0, fading: false, count: 2 });
        // A single undo goes back to the state before the GO.
        h.undo().unwrap();
        assert_eq!(*h.graph().node(n).unwrap(), *before.node(n).unwrap());
        // End of the list: nothing more.
        assert!(!player.trigger(&mut h, CueAction::Next, 20.0).unwrap());
        assert!(player.trigger(&mut h, CueAction::Previous, 20.0).unwrap());
        assert_eq!(player.current(), Some(0));
    }

    #[test]
    fn undo_during_the_fade_stops_it() {
        let (mut h, n) = scene();
        let mut player = CuePlayer::default();
        player.trigger(&mut h, CueAction::Go(1), 0.0).unwrap();
        assert!(!player.tick(h.graph(), 0.5).is_empty());
        h.undo().unwrap();
        assert!(player.tick(h.graph(), 0.6).is_empty(), "the graph values win");
        assert!(!player.fading());
        assert_eq!(h.graph().node(n).unwrap().params["threshold"], V::Float(0.0));
    }

    #[test]
    fn a_new_go_starts_from_the_values_shown() {
        let (mut h, n) = scene();
        let mut player = CuePlayer::default();
        player.trigger(&mut h, CueAction::Go(1), 0.0).unwrap();
        player.tick(h.graph(), 1.0);
        // Back to A halfway: the fade goes from 0.5 (shown), not from 1 (graph).
        player.trigger(&mut h, CueAction::Go(0), 1.0).unwrap();
        let o = player.tick(h.graph(), 2.0).clone();
        assert_eq!(shown(&o, n, "threshold"), Some(V::Float(0.25)));
    }

    #[test]
    fn recall_outside_the_list_and_cut() {
        let (mut h, n) = scene();
        let mut player = CuePlayer::default();
        let action = CueAction::Recall { preset: PresetId(2), fade: 0.0, curve: FadeCurve::Smooth };
        assert!(player.trigger(&mut h, action, 0.0).unwrap());
        assert_eq!(player.current(), None, "a recall does not move in the list");
        assert!(player.tick(h.graph(), 0.0).is_empty(), "no fade: a cut");
        assert_eq!(h.graph().node(n).unwrap().params["modulo"], V::Int(8));
        let missing = CueAction::Recall { preset: PresetId(9), fade: 1.0, curve: FadeCurve::Linear };
        assert!(player.trigger(&mut h, missing, 0.0).is_err());
    }

    #[test]
    fn the_fading_preset_is_the_target_of_the_running_fade() {
        let (mut h, _) = scene();
        let mut player = CuePlayer::default();
        assert_eq!(player.fading_preset(), None);
        // GO to cue 1 (preset B): B fades in.
        player.trigger(&mut h, CueAction::Go(1), 0.0).unwrap();
        assert_eq!(player.fading_preset(), Some(PresetId(2)));
        // Back to cue 0 (preset A) during the fade: A takes over.
        player.trigger(&mut h, CueAction::Previous, 1.0).unwrap();
        assert_eq!(player.fading_preset(), Some(PresetId(1)));
        // End of the fade: nothing fades any more.
        player.tick(h.graph(), 10.0);
        assert_eq!(player.fading_preset(), None);
    }
}

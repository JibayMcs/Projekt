//! `channels.script`: a Rhai script computes the output channels.
//!
//! The script reads the constants `a` and `b` (maps of the input channels), `time`, `dt`
//! (seconds), `tempo`, `beats`, `beat`, `bar`, `playing` (Ableton transport, 0 and false without
//! it) and the map `state`, kept from one evaluation to the next. Its value is the map of the
//! output channels, in the alphabetical order of their names. A rising edge of `reset_button`,
//! or time going backwards, empties `state`.
//!
//! The script is compiled only when the code changes. Each evaluation is bounded in operations,
//! in data size and in wall clock time, so that a script can never freeze the rendering; `sleep`,
//! `eval` and `import` are disabled. An error reads `rhai:LINE:COLUMN: message`, the shape the
//! code editor locates.
//!
//! The node is time dependent only when the code names one of the time variables.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rhai::{AST, Dynamic, Engine, EvalAltResult, Map, Position, Scope};

use crate::expressions::{Limits, Transport, error_text, innermost, push_time, reads_time, rhai_engine};
use crate::{Context, OpResult, Operator, Params, operator};

/// Bounds of one evaluation.
const LIMITS: Limits =
    Limits { operations: 200_000, duration: Some(Duration::from_millis(250)), elements: 10_000, string: 100_000 };

/// What one evaluation gives to the script, besides the state.
#[derive(Default)]
struct Frame<'a> {
    a: &'a [(String, f32)],
    b: &'a [(String, f32)],
    time: f32,
    dt: f32,
    transport: Transport,
}

/// The Rhai engine of a node, the compiled code and the state.
struct Runner {
    engine: Engine,
    /// Start of the current evaluation, read by the progress callback of the engine.
    started: Rc<Cell<Instant>>,
    code: Option<String>,
    compiled: Result<AST, String>,
    reads_time: bool,
    state: Map,
    #[cfg(test)]
    compilations: usize,
}

impl Default for Runner {
    fn default() -> Self {
        let (mut engine, started) = rhai_engine(LIMITS);
        engine.on_print(|text| log::info!("channels.script: {text}"));
        engine.on_debug(|text, _, position| log::debug!("channels.script: {position:?} {text}"));
        Self {
            engine,
            started,
            code: None,
            compiled: Ok(AST::empty()),
            reads_time: false,
            state: Map::new(),
            #[cfg(test)]
            compilations: 0,
        }
    }
}

impl Runner {
    /// Compiles `code` if it is not the code already compiled. The state is kept, so that the
    /// script can be edited while it runs.
    fn compile(&mut self, code: String) {
        if self.code.as_ref() == Some(&code) {
            return;
        }
        #[cfg(test)]
        {
            self.compilations += 1;
        }
        self.reads_time = reads_time(&code);
        self.compiled = self.engine.compile(&code).map_err(|e| located(e.1, e.0.to_string()));
        self.code = Some(code);
    }

    /// Runs the compiled code and returns the output channels.
    fn run(&mut self, frame: &Frame<'_>) -> Result<Vec<(String, f32)>, String> {
        let ast = self.compiled.as_ref().map_err(Clone::clone)?;
        let map = |channels: &[(String, f32)]| -> Map {
            channels.iter().map(|(name, v)| (name.as_str().into(), Dynamic::from_float(f64::from(*v)))).collect()
        };
        let mut scope = Scope::new();
        scope.push_constant("a", map(frame.a));
        scope.push_constant("b", map(frame.b));
        push_time(&mut scope, frame.time, frame.dt, frame.transport);
        scope.push("state", std::mem::take(&mut self.state));
        let variables = scope.len();
        self.started.set(Instant::now());
        let result = self.engine.eval_ast_with_scope::<Dynamic>(&mut scope, ast);
        // The variables of the script go, so that `state` is the one of the node even when the
        // script shadowed it. What it wrote before an error is kept.
        scope.rewind(variables);
        let state = scope.remove::<Map>("state");
        let map_kept = state.is_some();
        self.state = state.unwrap_or_default();
        let value = result.map_err(runtime_error)?;
        if !map_kept {
            return Err(projekt_i18n::t!("engine.channels.script.state_not_a_map"));
        }
        channels_of(value)
    }
}

/// Output channels of the value returned by the script.
fn channels_of(value: Dynamic) -> Result<Vec<(String, f32)>, String> {
    let found = value.type_name();
    let Some(map) = value.try_cast::<Map>() else {
        return Err(projekt_i18n::t!("engine.channels.script.not_a_map", found = found));
    };
    map.into_iter()
        .map(|(name, v)| {
            let number = v
                .as_float()
                .ok()
                .or_else(|| v.as_int().ok().map(|i| i as f64))
                .or_else(|| v.as_bool().ok().map(|b| f64::from(u8::from(b))))
                .ok_or_else(|| {
                    projekt_i18n::t!("engine.channels.script.not_a_number", channel = name, found = v.type_name())
                })? as f32;
            Ok((name.to_string(), if number.is_finite() { number } else { 0.0 }))
        })
        .collect()
}

/// `message` prefixed with its position in the code, when it has one.
fn located(position: Position, message: String) -> String {
    match position.line() {
        Some(line) => format!("rhai:{line}:{}: {message}", position.position().unwrap_or(1)),
        None => message,
    }
}

/// Text of an execution error, located at the line that failed.
fn runtime_error(error: Box<EvalAltResult>) -> String {
    let (inner, position) = innermost(error);
    located(position, error_text(inner, LIMITS))
}

#[derive(Default)]
struct Script {
    runner: Runner,
    time: Option<f32>,
    previous_button: bool,
}

impl Operator for Script {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        // A new code changes the signature of the node: it is recomputed (and compiled) anyway.
        self.runner.reads_time
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let button = ctx.params.bool("reset_button");
        if self.time.is_some_and(|previous| ctx.time < previous) || (button && !self.previous_button) {
            self.runner.state.clear();
        }
        self.time = Some(ctx.time);
        self.previous_button = button;

        self.runner.compile(ctx.params.text("code"));
        let transport = Transport::of(ctx.ableton);
        let frame = Frame { a: ctx.channels("a"), b: ctx.channels("b"), time: ctx.time, dt: ctx.dt, transport };
        self.runner.run(&frame).map(OpResult::Channels)
    }
}

operator!("channels.script", Script);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn run(runner: &mut Runner, code: &str, frame: &Frame<'_>) -> Result<Vec<(String, f32)>, String> {
        runner.compile(code.to_string());
        runner.run(frame)
    }

    fn list(channels: &[(&str, f32)]) -> Vec<(String, f32)> {
        channels.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn simple_script_reads_both_inputs_and_the_time() {
        let mut r = Runner::default();
        let (a, b) = (list(&[("x", 2.0)]), list(&[("x", 10.0)]));
        let frame = Frame {
            a: &a,
            b: &b,
            time: 3.0,
            dt: 0.5,
            transport: Transport { tempo: 120.0, beats: 6.0, playing: true, ..Default::default() },
        };
        let code = "#{ sum: a.x + b.x, clock: time + dt, tempo: tempo, beats: beats, on: playing,
                        absent: a.y ?? 7, half: lerp(0.0, a.x, 0.5), top: clamp(b.x, 0.0, 1.0) }";
        let out = run(&mut r, code, &frame).unwrap();
        let expected = [
            ("absent", 7.0),
            ("beats", 6.0),
            ("clock", 3.5),
            ("half", 1.0),
            ("on", 1.0),
            ("sum", 12.0),
            ("tempo", 120.0),
            ("top", 1.0),
        ];
        assert_eq!(out, list(&expected));
    }

    #[test]
    fn state_persists_and_the_code_is_compiled_once() {
        let mut r = Runner::default();
        let code = "state.count = (state.count ?? 0) + 1; let state = 0; #{ n: 1 }";
        let code_out = "state.count = (state.count ?? 0) + 1; #{ n: state.count }";
        for _ in 0..3 {
            run(&mut r, code, &Frame::default()).unwrap();
        }
        // Editing the code keeps the state.
        assert_eq!(run(&mut r, code_out, &Frame::default()).unwrap(), list(&[("n", 4.0)]));
        assert_eq!(run(&mut r, code_out, &Frame::default()).unwrap(), list(&[("n", 5.0)]));
        assert_eq!(r.compilations, 2);
    }

    #[test]
    fn compile_and_execution_errors_give_the_line() {
        let mut r = Runner::default();
        let error = run(&mut r, "let x = 1;\nlet y = ;\n#{}", &Frame::default()).unwrap_err();
        assert!(error.starts_with("rhai:2:"), "{error}");
        // The failed compilation is cached too.
        assert!(r.run(&Frame::default()).is_err());
        assert_eq!(r.compilations, 1);

        let error = run(&mut r, "let x = 1;\n\n#{ v: x + missing }", &Frame::default()).unwrap_err();
        assert!(error.starts_with("rhai:3:") && error.contains("missing"), "{error}");
        // Inside a function: the line that failed, not the line of the call.
        let error = run(&mut r, "fn f() {\n  throw \"boom\";\n}\nf()", &Frame::default()).unwrap_err();
        assert!(error.starts_with("rhai:2:") && error.contains("boom"), "{error}");

        assert!(run(&mut r, "42", &Frame::default()).is_err());
        assert!(run(&mut r, "#{ name: \"text\" }", &Frame::default()).unwrap_err().contains("name"));
        assert!(run(&mut r, "state = 1; #{}", &Frame::default()).is_err());
    }

    #[test]
    fn endless_loop_is_interrupted() {
        let mut r = Runner::default();
        let error = run(&mut r, "state.seen = true;\nloop { }", &Frame::default()).unwrap_err();
        assert!(error.starts_with("rhai:2:"), "{error}");
        assert!(r.state.contains_key("seen"));
        // The runner still works afterwards.
        assert_eq!(run(&mut r, "#{ ok: 1 }", &Frame::default()).unwrap(), list(&[("ok", 1.0)]));
    }

    #[test]
    fn blocking_and_file_features_are_disabled() {
        let mut r = Runner::default();
        for code in ["sleep(10); #{}", "eval(\"1\"); #{}", "import \"other\" as o; #{}"] {
            assert!(run(&mut r, code, &Frame::default()).is_err(), "{code}");
        }
    }

    #[test]
    fn time_dependency_follows_the_names_read() {
        for code in ["#{ v: time }", "#{ v: dt * 2.0 }", "let x = beats; #{}", "for i in 0..bar {} #{}", "`${time}`"] {
            assert!(reads_time(code), "{code}");
        }
        for code in ["#{ time: a.time }", "// time\n#{}", "/* dt */ #{}", "#{ v: a[\"time\"] }", "let runtime = 1; #{}"] {
            assert!(!reads_time(code), "{code}");
        }
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn node_is_recomputed_only_when_inputs_or_read_time_change() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 2".into()));
        let n = add_node(&mut g, "channels.script");
        link(&mut g, c, n, "a");
        let code = "state.n = (state.n ?? 0) + 1; #{ x: a.x, n: state.n }";
        param(&mut g, n, "code", ParamValue::Text(code.into()));
        for time in [0.0, 1.0, 2.0] {
            e.evaluate(g.graph(), time, &[n]).unwrap();
        }
        assert_eq!(channel(&e, n, "n"), 1.0);
        param(&mut g, c, "channels", ParamValue::Text("x = 3".into()));
        e.evaluate(g.graph(), 3.0, &[n]).unwrap();
        assert_eq!((channel(&e, n, "x"), channel(&e, n, "n")), (3.0, 2.0));

        param(&mut g, n, "code", ParamValue::Text("state.n += 1; #{ n: state.n, t: time }".into()));
        e.evaluate(g.graph(), 4.0, &[n]).unwrap();
        e.evaluate(g.graph(), 5.0, &[n]).unwrap();
        assert_eq!((channel(&e, n, "n"), channel(&e, n, "t")), (4.0, 5.0));

        // An error stays on the node, with its line, and the last channels are kept.
        param(&mut g, n, "code", ParamValue::Text("\nloop { }".into()));
        e.evaluate(g.graph(), 6.0, &[n]).unwrap();
        assert!(e.error(n).unwrap().starts_with("rhai:2:"));
        assert_eq!(channel(&e, n, "n"), 4.0);
    }
}

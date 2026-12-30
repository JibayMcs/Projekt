//! Expressions of the parameters (see `projekt_graph::expression` and
//! `docs/dev/td/expressions.md`), and what every use of Rhai in the engine shares with the
//! `channels.script` node: the locked down [`rhai::Engine`], the variables of time and tempo, the
//! detection of time dependency and the position of the errors.
//!
//! A formula sees `time`, `dt`, `tempo`, `beats`, `beat`, `bar`, `playing`, `value` (the value
//! entered by the user), `ch(node, channel)` and `cell(table, row, column)`. It is compiled once per text, whatever the number
//! of parameters that use it, and computed again only when a node it cites has a new result, when
//! the entered value changes, or at each new instant if it reads the time. An error is the result
//! of the computation like any other: it is memorized, and the parameter keeps its entered value.
//!
//! The budget counts operations and sizes, never the wall clock: an offline render gives the same
//! values on every machine.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};

use projekt_graph::{Expression, Graph, Node, NodeId, ParamDef, ParamValue};
use projekt_link::LinkSnapshot;
use rhai::module_resolvers::DummyModuleResolver;
use rhai::{AST, Dynamic, EvalAltResult, Position, Scope};

use crate::NodeState;
use crate::operators::channels_table::TableData;

/// Bounds of one evaluation.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub operations: u64,
    /// Wall clock limit, for the operations that are expensive on large data.
    pub duration: Option<Duration>,
    /// Elements of an array or of a map.
    pub elements: usize,
    /// Characters of a string.
    pub string: usize,
}

/// Budget of an expression: a formula, not a program.
const LIMITS: Limits = Limits { operations: 5_000, duration: None, elements: 256, string: 10_000 };

/// Rhai engine without access to the outside, bounded by `limits`. The cell holds the start of
/// the current evaluation, to set before each one when `limits` has a duration.
pub(crate) fn rhai_engine(limits: Limits) -> (rhai::Engine, Rc<Cell<Instant>>) {
    let started = Rc::new(Cell::new(Instant::now()));
    let mut engine = rhai::Engine::new();
    engine.set_max_operations(limits.operations);
    engine.set_max_array_size(limits.elements);
    engine.set_max_map_size(limits.elements);
    engine.set_max_string_size(limits.string);
    engine.set_module_resolver(DummyModuleResolver::new());
    for symbol in ["eval", "import"] {
        engine.disable_symbol(symbol);
    }
    // `sleep` would block the rendering without counting operations. `disable_symbol` does
    // not reach library functions: these definitions take their place.
    engine.register_fn("sleep", |_: i64| no_sleep());
    engine.register_fn("sleep", |_: f64| no_sleep());
    if let Some(max) = limits.duration {
        let clock = started.clone();
        engine.on_progress(move |operations| (operations % 64 == 0 && clock.get().elapsed() > max).then_some(Dynamic::UNIT));
    }
    engine.register_fn("clamp", |x: f64, min: f64, max: f64| x.max(min).min(max));
    engine.register_fn("lerp", |from: f64, to: f64, t: f64| from + (to - from) * t);
    (engine, started)
}

fn no_sleep() -> Result<(), Box<EvalAltResult>> {
    Err(projekt_i18n::t!("engine.channels.script.no_sleep").into())
}

/// Ableton transport seen by a script, all zero without it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Transport {
    pub tempo: f32,
    pub beats: f64,
    pub beat: f32,
    pub bar: f32,
    pub playing: bool,
}

impl Transport {
    pub fn of(ableton: Option<&LinkSnapshot>) -> Self {
        ableton.map_or_else(Self::default, |s| Self {
            tempo: s.transport().bpm,
            beats: s.position(),
            beat: s.beat(),
            bar: s.bar(),
            playing: s.transport().playing,
        })
    }
}

/// Gives the time and the transport to a script, as constants.
pub(crate) fn push_time(scope: &mut Scope<'_>, time: f32, dt: f32, transport: Transport) {
    scope.push_constant("time", f64::from(time));
    scope.push_constant("dt", f64::from(dt));
    scope.push_constant("tempo", f64::from(transport.tempo));
    scope.push_constant("beats", transport.beats);
    scope.push_constant("beat", f64::from(transport.beat));
    scope.push_constant("bar", f64::from(transport.bar));
    scope.push_constant("playing", transport.playing);
}

/// Innermost error and its position: the line that failed, rather than the call of the function
/// that contains it.
// Boxed because `map_err` hands over the box of Rhai.
#[allow(clippy::boxed_local)]
pub(crate) fn innermost(error: Box<EvalAltResult>) -> (EvalAltResult, Position) {
    let mut inner = *error;
    let mut position = inner.position();
    while let EvalAltResult::ErrorInFunctionCall(_, _, source, _) | EvalAltResult::ErrorInModule(_, source, _) = inner {
        inner = *source;
        if !inner.position().is_none() {
            position = inner.position();
        }
    }
    (inner, position)
}

/// Text of an error, without its position.
pub(crate) fn error_text(error: EvalAltResult, limits: Limits) -> String {
    match error {
        EvalAltResult::ErrorTooManyOperations(_) => {
            projekt_i18n::t!("engine.channels.script.too_many_operations", max = limits.operations)
        }
        EvalAltResult::ErrorTerminated(..) => {
            projekt_i18n::t!("engine.channels.script.too_long", max = limits.duration.unwrap_or_default().as_millis())
        }
        mut other => {
            let _ = other.take_position();
            other.to_string()
        }
    }
}

/// Names whose presence in the code makes it time dependent.
const TIME_NAMES: [&str; 8] = ["time", "dt", "tempo", "beats", "beat", "bar", "playing", "timestamp"];

/// True if the code names a time variable, outside comments and strings. Names after a `.` or
/// before a `:` (properties and map keys) do not count. Backtick strings are read as code, since
/// they can interpolate an expression: a false positive only costs a recomputation.
pub(crate) fn reads_time(code: &str) -> bool {
    let c: Vec<char> = code.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '/' if at(i + 1) == '/' => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if at(i + 1) == '*' => {
                i += 2;
                while i < c.len() && !(c[i] == '*' && at(i + 1) == '/') {
                    i += 1;
                }
                i += 2;
            }
            quote @ ('"' | '\'') => {
                i += 1;
                while i < c.len() && c[i] != quote {
                    i += if c[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
            }
            first if first.is_alphanumeric() || first == '_' => {
                let start = i;
                while at(i).is_alphanumeric() || at(i) == '_' {
                    i += 1;
                }
                let word: String = c[start..i].iter().collect();
                // `x.time` is a property, `0..time` is a range.
                let property = start > 0 && c[start - 1] == '.' && (start < 2 || c[start - 2] != '.');
                let next = c[i..].iter().position(|d| !d.is_whitespace()).map(|n| i + n);
                let key = next.is_some_and(|n| c[n] == ':' && at(n + 1) != ':');
                if !property && !key && TIME_NAMES.contains(&word.as_str()) {
                    return true;
                }
            }
            _ => i += 1,
        }
    }
    false
}

/// Why an expression gives no value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpressionError {
    /// Line and column (from 1) in the text of the expression, when the error has a place.
    pub position: Option<(usize, usize)>,
    pub message: String,
}

impl ExpressionError {
    fn new(message: String) -> Self {
        Self { position: None, message }
    }

    fn at(position: Position, message: String) -> Self {
        Self { position: position.line().map(|l| (l, position.position().unwrap_or(1))), message }
    }
}

impl std::fmt::Display for ExpressionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.position {
            Some((line, column)) => {
                f.write_str(&projekt_i18n::t!("engine.expression.located", line = line, column = column, message = self.message))
            }
            None => f.write_str(&self.message),
        }
    }
}

/// A compiled text, shared by the expressions that have it.
struct Compiled {
    ast: Result<AST, ExpressionError>,
    reads_time: bool,
}

/// Value given by an expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Computed {
    /// The whole parameter.
    Whole(ParamValue),
    /// One component of a vector or of a colour.
    Component(usize, f32),
}

/// Last computation of an expression, and what it depended on.
struct Memo {
    text: String,
    compiled: Rc<Compiled>,
    entered: ParamValue,
    /// Cited nodes and the version of their result (`None`: node not in the graph).
    sources: Vec<(Option<NodeId>, Option<u64>)>,
    time: f32,
    result: Result<Computed, ExpressionError>,
}

/// What `ch` and `cell` read during an evaluation.
#[derive(Default)]
struct Call {
    /// Node of each citation.
    sources: Vec<NodeId>,
    /// Channels of the cited nodes, lent by their state.
    channels: HashMap<NodeId, Vec<(String, f32)>>,
    /// Table of the cited table nodes.
    tables: HashMap<NodeId, Rc<TableData>>,
    /// What was asked and not found, with the index of its citation.
    missing: Option<(usize, Missing)>,
}

enum Missing {
    Channel(String),
    /// The cited node has no table (never read without error).
    Table,
    Row { row: i64, rows: usize },
    Column(String),
}

/// What the frame gives to the expressions.
#[derive(Clone, Copy)]
pub(crate) struct Frame<'a> {
    pub time: f32,
    pub ableton: Option<&'a LinkSnapshot>,
    /// A new Ableton state arrived since the last evaluation.
    pub ableton_changed: bool,
}

/// Compiled expressions and their last results.
#[derive(Default)]
pub(crate) struct Expressions {
    /// Created at the first expression: most projects have none.
    engine: Option<rhai::Engine>,
    call: Rc<RefCell<Call>>,
    /// By [`Expression::indexed_text`].
    compiled: HashMap<String, Rc<Compiled>>,
    memos: HashMap<NodeId, BTreeMap<String, Memo>>,
    #[cfg(test)]
    pub compilations: usize,
    #[cfg(test)]
    pub evaluations: usize,
}

impl Expressions {
    /// Forgets the results of a node that is gone.
    pub fn forget(&mut self, node: NodeId) {
        self.memos.remove(&node);
    }

    /// Forgets the results of the expressions `node` no longer has.
    pub fn prune(&mut self, node: &Node) {
        if node.expressions.is_empty() {
            self.memos.remove(&node.id);
        } else if let Some(m) = self.memos.get_mut(&node.id).filter(|m| m.len() > node.expressions.len()) {
            m.retain(|key, _| node.expressions.contains_key(key));
        }
    }

    /// Error of the last computation of the expression `key` of `node`.
    pub fn error(&self, node: NodeId, key: &str) -> Option<&ExpressionError> {
        self.memos.get(&node)?.get(key)?.result.as_ref().err()
    }

    /// Value of the expression `key` of `node`, computed only if something it depends on changed.
    /// `entered`: value of the parameter without the expression.
    #[allow(clippy::too_many_arguments)]
    pub fn value(
        &mut self,
        graph: &Graph,
        node: NodeId,
        key: &str,
        expression: &Expression,
        entered: &ParamValue,
        def: Option<&ParamDef>,
        states: &mut BTreeMap<NodeId, NodeState>,
        frame: Frame<'_>,
    ) -> Result<Computed, ExpressionError> {
        let previous = self.memos.get(&node).and_then(|m| m.get(key));
        let version = |id: &Option<NodeId>| {
            id.filter(|id| graph.node(*id).is_some()).map(|id| states.get(&id).map_or(0, |s| s.version))
        };
        // The text is compared first: the same one keeps its compiled form without any lookup.
        let same_text = previous.is_some_and(|m| m.text == expression.text);
        let compiled = match previous {
            Some(m) if same_text => m.compiled.clone(),
            _ => self.compile(expression),
        };
        let previous = self.memos.get(&node).and_then(|m| m.get(key));
        if let Some(m) = previous {
            let fresh = Rc::ptr_eq(&m.compiled, &compiled)
                // An error cites the names of the text.
                && (same_text || m.result.is_ok())
                && m.entered == *entered
                && m.sources.len() == expression.sources.len()
                && m.sources.iter().zip(&expression.sources).all(|((id, v), source)| id == source && *v == version(source))
                && !(compiled.reads_time && (m.time != frame.time || frame.ableton_changed));
            if fresh {
                return m.result.clone();
            }
        }
        let dt = previous.map_or(0.0, |m| (frame.time - m.time).clamp(0.0, 1.0));
        let sources = expression.sources.iter().map(|s| (*s, version(s))).collect();
        #[cfg(test)]
        {
            self.evaluations += 1;
        }
        let result = self.run(graph, expression, &compiled, key, entered, def, states, frame, dt);
        let memo = Memo {
            text: expression.text.clone(),
            compiled,
            entered: entered.clone(),
            sources,
            time: frame.time,
            result: result.clone(),
        };
        self.memos.entry(node).or_default().insert(key.to_string(), memo);
        result
    }

    /// Compiled form of the text, from the cache if any expression already has it.
    fn compile(&mut self, expression: &Expression) -> Rc<Compiled> {
        let text = expression.indexed_text();
        if let Some(c) = self.compiled.get(&text) {
            return c.clone();
        }
        // Texts nobody uses any more (one per keystroke of an edited formula).
        self.compiled.retain(|_, c| Rc::strong_count(c) > 1);
        #[cfg(test)]
        {
            self.compilations += 1;
        }
        let call = &self.call;
        let engine = self.engine.get_or_insert_with(|| expression_engine(call));
        let ast = engine.compile(&text).map_err(|e| ExpressionError::at(e.1, e.0.to_string()));
        let compiled = Rc::new(Compiled { ast, reads_time: reads_time(&text) });
        self.compiled.insert(text, compiled.clone());
        compiled
    }

    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        graph: &Graph,
        expression: &Expression,
        compiled: &Compiled,
        key: &str,
        entered: &ParamValue,
        def: Option<&ParamDef>,
        states: &mut BTreeMap<NodeId, NodeState>,
        frame: Frame<'_>,
        dt: f32,
    ) -> Result<Computed, ExpressionError> {
        let ast = compiled.ast.as_ref().map_err(Clone::clone)?;
        let cited = |i: usize| {
            projekt_graph::expression::citations(&expression.text).ok().and_then(|c| Some(c.get(i)?.name.clone())).unwrap_or_default()
        };
        let mut sources = Vec::with_capacity(expression.sources.len());
        for (i, source) in expression.sources.iter().enumerate() {
            match source.filter(|s| graph.node(*s).is_some()) {
                Some(id) => sources.push(id),
                None => return Err(ExpressionError::new(projekt_i18n::t!("engine.expression.source_missing", name = cited(i)))),
            }
        }
        let component = projekt_graph::split_expression_key(key).1;
        let mut scope = Scope::new();
        push_time(&mut scope, frame.time, dt, Transport::of(frame.ableton));
        scope.push_constant_dynamic("value", entered_value(entered, component));

        // The channels are lent for the evaluation rather than copied: a source can have thousands.
        let mut channels = HashMap::new();
        for id in &sources {
            if let Some(s) = states.get_mut(id)
                && !channels.contains_key(id)
            {
                channels.insert(*id, std::mem::take(&mut s.channels));
            }
        }
        let tables = sources.iter().filter_map(|id| Some((*id, states.get(id)?.table.clone()?))).collect();
        *self.call.borrow_mut() = Call { sources, channels, tables, missing: None };
        let call = &self.call;
        let engine = self.engine.get_or_insert_with(|| expression_engine(call));
        let result = engine.eval_ast_with_scope::<Dynamic>(&mut scope, ast);
        let call = self.call.take();
        for (id, lent) in call.channels {
            if let Some(s) = states.get_mut(&id) {
                s.channels = lent;
            }
        }

        let value = result.map_err(|e| {
            let (error, position) = innermost(e);
            let message = match (error, call.missing) {
                (EvalAltResult::ErrorRuntime(..), Some((i, missing))) => match missing {
                    Missing::Channel(channel) => {
                        projekt_i18n::t!("engine.expression.channel_not_found", channel = channel, name = cited(i))
                    }
                    Missing::Table => projekt_i18n::t!("engine.expression.no_table", name = cited(i)),
                    Missing::Row { row, rows } => {
                        projekt_i18n::t!("engine.expression.row_not_found", row = row, rows = rows, name = cited(i))
                    }
                    Missing::Column(column) => {
                        projekt_i18n::t!("engine.expression.column_not_found", column = column, name = cited(i))
                    }
                },
                (EvalAltResult::ErrorVariableNotFound(name, _), _) => projekt_i18n::t!("engine.expression.unknown_name", name = name),
                (EvalAltResult::ErrorFunctionNotFound(name, _), _) => {
                    projekt_i18n::t!("engine.expression.unknown_function", name = name)
                }
                // Raised by a function of ours or by `throw`: the message is enough.
                (EvalAltResult::ErrorRuntime(message, _), None) => message.to_string(),
                (other, _) => error_text(other, LIMITS),
            };
            ExpressionError::at(position, message)
        })?;
        match component {
            Some(i) => number(&value).and_then(|x| in_range(x, def)).map(|x| Computed::Component(i, x)),
            None => whole(value, entered, def).map(Computed::Whole),
        }
        .map_err(ExpressionError::new)
    }
}

/// Engine of the expressions, whose `ch` and `cell` read `call`.
fn expression_engine(call: &Rc<RefCell<Call>>) -> rhai::Engine {
    let (mut engine, _) = rhai_engine(LIMITS);
    // Called on every frame: nothing to write in the log.
    engine.on_print(|_| {});
    engine.on_debug(|_, _, _| {});
    engine.register_fn("timestamp", || -> Result<(), Box<EvalAltResult>> {
        Err(projekt_i18n::t!("engine.expression.no_timestamp").into())
    });
    // Formulas are written with whole numbers too: `clamp(x, 0, 1)`, `sin(2)`.
    engine.register_fn("clamp", |x: Dynamic, min: Dynamic, max: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        Ok(argument(&x)?.max(argument(&min)?).min(argument(&max)?))
    });
    engine.register_fn("lerp", |from: Dynamic, to: Dynamic, t: Dynamic| -> Result<f64, Box<EvalAltResult>> {
        let from = argument(&from)?;
        Ok(from + (argument(&to)? - from) * argument(&t)?)
    });
    type Function = fn(f64) -> f64;
    let functions: [(&str, Function); 9] = [
        ("sin", f64::sin),
        ("cos", f64::cos),
        ("tan", f64::tan),
        ("asin", f64::asin),
        ("acos", f64::acos),
        ("atan", f64::atan),
        ("sqrt", f64::sqrt),
        ("exp", f64::exp),
        ("ln", f64::ln),
    ];
    for (name, f) in functions {
        engine.register_fn(name, move |x: i64| f(x as f64));
    }
    let cells = call.clone();
    engine.register_fn("cell", move |source: i64, row: i64, column: &str| cell(&cells, source, row, column));
    let cells = call.clone();
    // A row computed from a channel is a float: the row below it.
    engine.register_fn("cell", move |source: i64, row: f64, column: &str| cell(&cells, source, (row + 1e-4).floor() as i64, column));
    let call = call.clone();
    engine.register_fn("ch", move |source: i64, channel: &str| -> Result<f64, Box<EvalAltResult>> {
        let mut call = call.borrow_mut();
        let index = usize::try_from(source).unwrap_or(usize::MAX);
        let channels = call.sources.get(index).and_then(|id| call.channels.get(id));
        match channels.and_then(|c| c.iter().find(|(n, _)| n == channel)) {
            Some((_, v)) => Ok(f64::from(*v)),
            None => {
                call.missing = Some((index, Missing::Channel(channel.to_string())));
                Err(channel.into())
            }
        }
    });
    engine
}

/// Text of a cell of the table cited at `source`, rows counted from 0 without the header.
fn cell(call: &RefCell<Call>, source: i64, row: i64, column: &str) -> Result<String, Box<EvalAltResult>> {
    let mut call = call.borrow_mut();
    let index = usize::try_from(source).unwrap_or(usize::MAX);
    let found = match call.sources.get(index).and_then(|id| call.tables.get(id)) {
        None => Err(Missing::Table),
        Some(table) => match table.column(column) {
            None => Err(Missing::Column(column.to_string())),
            Some(c) => usize::try_from(row)
                .ok()
                .and_then(|r| table.cell(r, c))
                .map(str::to_string)
                .ok_or(Missing::Row { row, rows: table.rows() }),
        },
    };
    found.map_err(|missing| {
        call.missing = Some((index, missing));
        column.into()
    })
}

fn argument(x: &Dynamic) -> Result<f64, Box<EvalAltResult>> {
    number(x).map_err(Into::into)
}

fn wrong_type(expected: String, found: &Dynamic) -> String {
    projekt_i18n::t!("engine.expression.wrong_type", expected = expected, found = found.type_name())
}

/// Number of a result; a boolean is 0 or 1, like in a channel.
fn number(x: &Dynamic) -> Result<f64, String> {
    x.as_float()
        .ok()
        .or_else(|| x.as_int().ok().map(|i| i as f64))
        .or_else(|| x.as_bool().ok().map(|b| f64::from(u8::from(b))))
        .ok_or_else(|| wrong_type(projekt_i18n::t!("engine.expression.expected.number"), x))
}

/// `x` within the bounds of the parameter.
fn in_range(x: f64, def: Option<&ParamDef>) -> Result<f32, String> {
    let x = x as f32;
    if !x.is_finite() {
        return Err(projekt_i18n::t!("engine.expression.not_finite"));
    }
    let (min, max) = def.map_or((None, None), |d| (d.min, d.max));
    Ok(x.max(min.unwrap_or(f32::MIN)).min(max.unwrap_or(f32::MAX)))
}

/// The variable `value`: the entered value, or its component `component`.
fn entered_value(entered: &ParamValue, component: Option<usize>) -> Dynamic {
    let of = |v: &[f32]| match component {
        Some(i) => Dynamic::from_float(v.get(i).copied().map_or(0.0, f64::from)),
        None => v.iter().map(|x| Dynamic::from_float(f64::from(*x))).collect::<rhai::Array>().into(),
    };
    match entered {
        ParamValue::Float(x) => Dynamic::from_float(f64::from(*x)),
        ParamValue::Int(x) => Dynamic::from_int(i64::from(*x)),
        ParamValue::Bool(b) => Dynamic::from_bool(*b),
        ParamValue::Vec2(v) => of(v),
        ParamValue::Vec3(v) => of(v),
        ParamValue::Color(v) => of(v),
        ParamValue::Text(t) => t.clone().into(),
        ParamValue::Points(_) => Dynamic::UNIT,
    }
}

/// Value of a whole parameter of the type of `entered`. A single number goes to every component of
/// a vector, and to those of a colour but its alpha, like a binding.
fn whole(value: Dynamic, entered: &ParamValue, def: Option<&ParamDef>) -> Result<ParamValue, String> {
    /// Components from an array of `accepted` numbers, or from one number for all.
    fn components<const N: usize>(
        value: &Dynamic,
        accepted: &[usize],
        expected: String,
        def: Option<&ParamDef>,
    ) -> Result<(usize, [f32; N]), String> {
        let mut out = [0.0; N];
        let Some(list) = value.read_lock::<rhai::Array>() else {
            let x = number(value).map_err(|_| wrong_type(expected, value))?;
            return Ok((1, [in_range(x, def)?; N]));
        };
        if !accepted.contains(&list.len()) {
            return Err(wrong_type(expected, value));
        }
        for (o, x) in out.iter_mut().zip(list.iter()) {
            *o = in_range(number(x)?, def)?;
        }
        Ok((list.len(), out))
    }
    let vector = |count: usize| projekt_i18n::t!("engine.expression.expected.vector", count = count);
    Ok(match entered {
        ParamValue::Float(_) => ParamValue::Float(in_range(number(&value)?, def)?),
        ParamValue::Int(_) => ParamValue::Int(in_range(number(&value)?.round(), def)? as i32),
        ParamValue::Bool(_) => ParamValue::Bool(in_range(number(&value)?, None)? >= 0.5),
        ParamValue::Vec2(_) => ParamValue::Vec2(components(&value, &[2], vector(2), def)?.1),
        ParamValue::Vec3(_) => ParamValue::Vec3(components(&value, &[3], vector(3), def)?.1),
        ParamValue::Color(c) => {
            let expected = projekt_i18n::t!("engine.expression.expected.color");
            let (given, mut color) = components::<4>(&value, &[3, 4], expected, def)?;
            if given < 4 {
                color[3] = c[3];
            }
            ParamValue::Color(color)
        }
        ParamValue::Text(_) => match value.as_immutable_string_ref() {
            Ok(t) => ParamValue::Text(t.to_string()),
            Err(_) => return Err(wrong_type(projekt_i18n::t!("engine.expression.expected.text"), &value)),
        },
        ParamValue::Points(p) => ParamValue::Points(p.clone()),
    })
}

#[cfg(test)]
mod tests;

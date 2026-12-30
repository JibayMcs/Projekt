//! Protection against the endless loops of user shaders. A shader that never ends freezes the GPU
//! until the driver resets it, so the code written by the user (or by an AI) never reaches a
//! pipeline as is: every loop leaves once the invocation (one fragment, one vertex, one compute
//! thread) has used its [`LOOP_BUDGET`].
//!
//! The naga module is transformed, not the text: a private counter, shared by all the functions
//! of the invocation, is checked and incremented at the top of every `Statement::Loop`. Nested
//! loops and called functions are therefore covered by the same budget. The exit is a `break`:
//! the uniformity analysis of naga only follows `return` and `discard`, so a texture read with
//! implicit derivatives in or after the loop stays valid.
//!
//! A short loop whose number of iterations is a constant (at most [`SHORT_LOOP`], see [`constant_trips`])
//! always ends and gets no check: the driver can still unroll it.
//!
//! The original source is always compiled first: errors keep the message and the lines of the
//! entered code. A module without a loop to bound is used as is.
//!
//! Notes and limits: `docs/dev/td/shader-guard.md`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use naga::{
    AddressSpace, Arena, BinaryOperator, Block, Expression, Function, GlobalVariable, Handle, Literal, LocalVariable, Module, ResourceBinding, Scalar,
    Span, Statement, StorageAccess, Type, TypeInner, UnaryOperator,
};

use crate::fullscreen::clean_error;

/// Loop iterations allowed to one invocation, all checked loops added up (an iteration of an outer
/// loop counts like one of an inner loop). About 30 times what the most demanding ray marcher
/// measured uses; at this value an endless loop in 1920x1080 costs a slow frame, not a frozen GPU
/// (figures in `docs/dev/performance.md`).
pub const LOOP_BUDGET: u32 = 16_384;

/// Iterations a loop may total without being checked, when they are known when compiling.
const SHORT_LOOP: u32 = 64;

/// Bind group of the overrun flag. The resources of the nodes are all in group 0.
pub(crate) const FLAG_GROUP: u32 = 1;

/// How to protect a module.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Guard {
    /// Iterations allowed to one invocation, [`LOOP_BUDGET`] by default.
    pub budget: u32,
    /// Declares the overrun flag (group [`FLAG_GROUP`], binding 0), set to 1 by an invocation
    /// that runs out of budget. The pipeline layout must then contain [`LoopMonitor::layout`].
    pub report: bool,
    /// Length in bytes of the user code when it starts the source: the functions declared after
    /// it belong to the engine, their loops are bounded and stay as they are. `None`: all the
    /// functions are protected.
    pub user_code: Option<usize>,
}

impl Default for Guard {
    fn default() -> Self {
        Self { budget: LOOP_BUDGET, report: false, user_code: None }
    }
}

/// Result of [`create_module`].
pub(crate) struct GuardedModule {
    pub module: wgpu::ShaderModule,
    /// The module declares the overrun flag (never the case without a loop to bound).
    pub reports: bool,
}

/// Compiles user WGSL into a module that always ends. The error is the one of the original
/// source, with its lines. Nothing runs on the GPU here.
pub(crate) fn create_module(device: &wgpu::Device, label: &str, source: &str, guard: Guard) -> Result<GuardedModule, String> {
    let create = |source: wgpu::ShaderSource<'_>| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source });
        match pollster::block_on(scope.pop()) {
            None => Ok(module),
            Some(e) => Err(clean_error(&e.to_string())),
        }
    };
    let original = create(wgpu::ShaderSource::Wgsl(source.into()))?;
    // An accepted source that could not be protected is refused, never run unprotected.
    let failed = |e: String| projekt_i18n::t!("engine.shader_guard.failed", e = e);
    let mut module = parse(source).map_err(failed)?;
    if protect(&mut module, guard) == 0 {
        return Ok(GuardedModule { module: original, reports: false });
    }
    let module = create(wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(module))).map_err(failed)?;
    Ok(GuardedModule { module, reports: guard.report })
}

fn parse(source: &str) -> Result<Module, String> {
    // The device has already accepted the source with its own capabilities.
    let mut options = naga::front::wgsl::Options::new();
    options.capabilities = naga::valid::Capabilities::all();
    naga::front::wgsl::Frontend::new_with_options(options).parse(source).map_err(|e| e.message().to_string())
}

/// Bounds the loops of `module` that need it and returns their number. Without any, the module is
/// unchanged.
fn protect(module: &mut Module, guard: Guard) -> usize {
    let belongs_to_user = |span: Span| match (guard.user_code, span.to_range()) {
        (Some(length), Some(range)) => range.start < length,
        _ => true,
    };
    // A function only calls functions declared before it in the arena: their analysis is known.
    let mut with_barrier: Vec<Handle<Function>> = Vec::new();
    let mut costs: HashMap<Handle<Function>, Cost> = HashMap::new();
    let mut selected: Vec<(Handle<Function>, Vec<bool>)> = Vec::new();
    for (handle, function) in module.functions.iter() {
        if has_barrier(&function.body, &with_barrier) {
            with_barrier.push(handle);
        }
        let (checked, cost) = Analysis::run(module, function, &costs);
        costs.insert(handle, cost);
        if checked.contains(&true) && belongs_to_user(module.functions.get_span(handle)) {
            selected.push((handle, checked));
        }
    }
    // naga gives no span to the entry points: they are the user's only when everything is.
    let entry_points: Vec<Vec<bool>> = match guard.user_code {
        None => module.entry_points.iter().map(|e| Analysis::run(module, &e.function, &costs).0).collect(),
        Some(_) => Vec::new(),
    };
    let loops = selected.iter().map(|(_, checked)| checked).chain(&entry_points).flatten().filter(|c| **c).count();
    if loops == 0 {
        return 0;
    }

    let u32_type = module.types.insert(Type { name: None, inner: TypeInner::Scalar(Scalar::U32) }, Span::UNDEFINED);
    let mut counter = |name: &str| {
        module.global_variables.append(
            GlobalVariable {
                name: Some(name.into()),
                space: AddressSpace::Private,
                binding: None,
                ty: u32_type,
                init: None,
                memory_decorations: Default::default(),
            },
            Span::UNDEFINED,
        )
    };
    let globals = Globals {
        iterations: counter("projekt_loop_iterations"),
        barrier_iterations: counter("projekt_barrier_loop_iterations"),
        flag: guard.report.then(|| {
            let ty = module.types.insert(Type { name: None, inner: TypeInner::Atomic(Scalar::U32) }, Span::UNDEFINED);
            module.global_variables.append(
                GlobalVariable {
                    name: Some("projekt_loop_overrun".into()),
                    space: AddressSpace::Storage { access: StorageAccess::LOAD | StorageAccess::STORE },
                    binding: Some(ResourceBinding { group: FLAG_GROUP, binding: 0 }),
                    ty,
                    init: None,
                    memory_decorations: Default::default(),
                },
                Span::UNDEFINED,
            )
        }),
    };
    for (handle, checked) in selected {
        protect_function(module.functions.get_mut(handle), &globals, guard.budget, &with_barrier, &checked);
    }
    for (entry, checked) in module.entry_points.iter_mut().zip(&entry_points) {
        protect_function(&mut entry.function, &globals, guard.budget, &with_barrier, checked);
    }
    loops
}

/// Iterations of the unchecked loops of a block, or `None` when it contains a checked loop.
type Cost = Option<u32>;

/// Finds the loops of a function that need a check.
struct Analysis<'a> {
    module: &'a Module,
    function: &'a Function,
    /// Costs of the functions declared before this one.
    costs: &'a HashMap<Handle<Function>, Cost>,
    /// One value per loop, in the order of the text (a loop before those it contains).
    checked: Vec<bool>,
}

impl<'a> Analysis<'a> {
    fn run(module: &'a Module, function: &'a Function, costs: &'a HashMap<Handle<Function>, Cost>) -> (Vec<bool>, Cost) {
        let mut analysis = Self { module, function, costs, checked: Vec::new() };
        let cost = analysis.block(&function.body, false);
        (analysis.checked, cost)
    }

    fn block(&mut self, block: &Block, in_loop: bool) -> Cost {
        let mut total: Cost = Some(0);
        for (index, statement) in block.iter().enumerate() {
            let cost = match statement {
                Statement::Block(b) => self.block(b, in_loop),
                Statement::If { accept, reject, .. } => {
                    let (a, r) = (self.block(accept, in_loop), self.block(reject, in_loop));
                    add_costs(a, r)
                }
                Statement::Switch { cases, .. } => {
                    // Every case is analysed, even once the cost is unknown: `checked` needs all the loops.
                    let mut sum = Some(0);
                    for case in cases {
                        sum = add_costs(self.block(&case.body, in_loop), sum);
                    }
                    sum
                }
                Statement::Call { function, .. } => self.costs.get(function).copied().flatten(),
                Statement::Loop { body, continuing, break_if } => {
                    let rank = self.checked.len();
                    self.checked.push(true);
                    let inner = add_costs(self.block(body, true), self.block(continuing, true));
                    let trips = if break_if.is_none() { self.constant_trips(&block[..index], body, continuing, in_loop) } else { None };
                    let cost = trips
                        .zip(inner)
                        .and_then(|(trips, inner)| trips.checked_mul(inner.checked_add(1)?))
                        .filter(|total| *total <= SHORT_LOOP);
                    self.checked[rank] = cost.is_none();
                    cost
                }
                _ => Some(0),
            };
            total = add_costs(total, cost);
        }
        total
    }

    /// Number of iterations of a loop written `for (var i = A; i < B; i += C)` with constants, or
    /// `None` at the slightest doubt: a wrong answer here would let an endless loop reach the GPU.
    ///
    /// All of this must hold: the body starts with the exit test, on a value of `i` read there;
    /// the `continuing` block, which runs after each iteration, ends in a single `i = i + C` on a
    /// value of `i` read there; nothing else in the loop writes `i`, and no function receives a
    /// pointer to it; `i` is an integer that starts from a constant and cannot wrap around.
    fn constant_trips(&self, before: &[Statement], body: &Block, continuing: &Block, in_loop: bool) -> Option<u32> {
        let expressions = &self.function.expressions;
        // Exit test: the first statements are `emit`s, then `if i < B {} else { break; }`.
        let test = body.iter().position(|s| !matches!(s, Statement::Emit(_)))?;
        let Statement::If { condition, accept, reject } = &body[test] else { return None };
        let only_break = |b: &Block| matches!(b[..], [Statement::Break]);
        let continues_if = match expressions[*condition] {
            Expression::Unary { op: UnaryOperator::LogicalNot, expr } if only_break(accept) && reject.is_empty() => expr,
            _ if accept.is_empty() && only_break(reject) => *condition,
            _ => return None,
        };
        let Expression::Binary { op, left, right } = expressions[continues_if] else { return None };
        let inclusive = match op {
            BinaryOperator::Less => 0,
            BinaryOperator::LessEqual => 1,
            _ => return None,
        };
        let variable = self.fresh_read(left, &body[..test])?;
        let end = self.integer(right)? + inclusive;
        let max = match self.module.types[self.function.local_variables[variable].ty].inner {
            TypeInner::Scalar(Scalar::I32) => i64::from(i32::MAX),
            TypeInner::Scalar(Scalar::U32) => i64::from(u32::MAX),
            _ => return None,
        };

        // Step: the only write of `i` in the loop, always reached at the end of an iteration.
        if self.writes(body, variable) != 0 || self.writes(continuing, variable) != 1 {
            return None;
        }
        let step = continuing.iter().position(|s| self.stored(s, variable).is_some())?;
        let Expression::Binary { op: BinaryOperator::Add, left, right } = expressions[self.stored(&continuing[step], variable)?] else {
            return None;
        };
        if self.fresh_read(left, &continuing[..step])? != variable {
            return None;
        }
        let step = self.integer(right)?;
        if step <= 0 || end.checked_add(step)? > max {
            return None;
        }
        if self.is_passed_to_a_function(variable) {
            return None;
        }

        // Start: the last write before the loop in the same block, or else the initial value of a
        // variable nothing else writes, for a loop reached only once.
        let last = before.iter().rev().find(|s| self.writes_in(s, variable) != 0);
        let start = match last {
            Some(s) => self.integer(self.stored(s, variable)?)?,
            None if !in_loop && self.writes(&self.function.body, variable) == 1 => {
                self.integer(self.function.local_variables[variable].init?)?
            }
            None => return None,
        };
        let distance = (end - start).max(0);
        u32::try_from(distance.checked_add(step - 1)? / step).ok()
    }

    /// The local variable `value` was loaded from by one of the statements `emitted`: a value
    /// read elsewhere (`let j = i;` before the loop) would not follow the variable.
    fn fresh_read(&self, value: Handle<Expression>, emitted: &[Statement]) -> Option<Handle<LocalVariable>> {
        let Expression::Load { pointer } = self.function.expressions[value] else { return None };
        let Expression::LocalVariable(variable) = self.function.expressions[pointer] else { return None };
        let fresh = emitted.iter().any(|s| matches!(s, Statement::Emit(range) if range.clone().any(|e| e == value)));
        fresh.then_some(variable)
    }

    fn integer(&self, value: Handle<Expression>) -> Option<i64> {
        let literal = |e: &Expression| match *e {
            Expression::Literal(Literal::I32(v)) => Some(i64::from(v)),
            Expression::Literal(Literal::U32(v)) => Some(i64::from(v)),
            _ => None,
        };
        match self.function.expressions[value] {
            Expression::Constant(c) => literal(&self.module.global_expressions[self.module.constants[c].init]),
            ref e => literal(e),
        }
    }

    fn is_variable(&self, pointer: Handle<Expression>, variable: Handle<LocalVariable>) -> bool {
        matches!(self.function.expressions[pointer], Expression::LocalVariable(v) if v == variable)
    }

    /// Value written to `variable` by this very statement.
    fn stored(&self, statement: &Statement, variable: Handle<LocalVariable>) -> Option<Handle<Expression>> {
        match *statement {
            Statement::Store { pointer, value } if self.is_variable(pointer, variable) => Some(value),
            _ => None,
        }
    }

    /// Number of statements of `block` that write `variable`, nested ones included.
    fn writes(&self, block: &Block, variable: Handle<LocalVariable>) -> usize {
        block.iter().map(|s| self.writes_in(s, variable)).sum()
    }

    fn writes_in(&self, statement: &Statement, variable: Handle<LocalVariable>) -> usize {
        let mut count = 0;
        walk_statement(statement, &mut |s| count += usize::from(self.stored(s, variable).is_some()));
        count
    }

    fn is_passed_to_a_function(&self, variable: Handle<LocalVariable>) -> bool {
        let mut found = false;
        walk(&self.function.body, &mut |s| {
            if let Statement::Call { arguments, .. } = s {
                found |= arguments.iter().any(|a| self.is_variable(*a, variable));
            }
        });
        found
    }
}

fn add_costs(a: Cost, b: Cost) -> Cost {
    a?.checked_add(b?)
}

/// Variables added to the module.
struct Globals {
    iterations: Handle<GlobalVariable>,
    /// Iterations of the loops that contain a barrier, counted apart: all the threads of a
    /// workgroup go through those loops together, so this counter is the same for all of them
    /// and they leave together. With the shared counter, a thread that spent more iterations
    /// elsewhere would leave first and the others would wait for it at the barrier.
    barrier_iterations: Handle<GlobalVariable>,
    flag: Option<Handle<GlobalVariable>>,
}

/// Expressions shared by the checks of a function.
struct Check<'a> {
    iterations: Handle<Expression>,
    barrier_iterations: Handle<Expression>,
    flag: Option<Handle<Expression>>,
    budget: Handle<Expression>,
    one: Handle<Expression>,
    with_barrier: &'a [Handle<Function>],
}

/// `checked`: the result of [`Analysis::run`], the loops to change.
fn protect_function(function: &mut Function, globals: &Globals, budget: u32, with_barrier: &[Handle<Function>], checked: &[bool]) {
    if !checked.contains(&true) {
        return;
    }
    let expressions = &mut function.expressions;
    let mut add = |e: Expression| expressions.append(e, Span::UNDEFINED);
    let check = Check {
        iterations: add(Expression::GlobalVariable(globals.iterations)),
        barrier_iterations: add(Expression::GlobalVariable(globals.barrier_iterations)),
        flag: globals.flag.map(|f| add(Expression::GlobalVariable(f))),
        budget: add(Expression::Literal(Literal::U32(budget))),
        one: add(Expression::Literal(Literal::U32(1))),
        with_barrier,
    };
    let mut checked = checked.iter().copied();
    protect_block(&mut function.body, expressions, &check, &mut checked);
    debug_assert!(checked.next().is_none(), "one value per loop");
}

fn protect_block(block: &mut Block, expressions: &mut Arena<Expression>, check: &Check<'_>, checked: &mut impl Iterator<Item = bool>) {
    for statement in block.iter_mut() {
        match statement {
            Statement::Block(b) => protect_block(b, expressions, check, checked),
            Statement::If { accept, reject, .. } => {
                protect_block(accept, expressions, check, checked);
                protect_block(reject, expressions, check, checked);
            }
            Statement::Switch { cases, .. } => {
                for case in cases {
                    protect_block(&mut case.body, expressions, check, checked);
                }
            }
            Statement::Loop { body, continuing, .. } => {
                // Same order as the analysis; a missing answer would be a check.
                let needed = checked.next().unwrap_or(true);
                let barrier = has_barrier(body, check.with_barrier) || has_barrier(continuing, check.with_barrier);
                protect_block(body, expressions, check, checked);
                protect_block(continuing, expressions, check, checked);
                if needed {
                    let mut start = iteration_check(expressions, check, barrier);
                    start.append(body);
                    *body = start;
                }
            }
            _ => {}
        }
    }
}

/// `if counter >= budget { flag = 1; break; } counter = counter + 1;`
fn iteration_check(expressions: &mut Arena<Expression>, check: &Check<'_>, barrier: bool) -> Block {
    let counter = if barrier { check.barrier_iterations } else { check.iterations };
    let first = expressions.len();
    let mut add = |e: Expression| expressions.append(e, Span::UNDEFINED);
    let value = add(Expression::Load { pointer: counter });
    let exhausted = add(Expression::Binary { op: BinaryOperator::GreaterEqual, left: value, right: check.budget });
    let next = add(Expression::Binary { op: BinaryOperator::Add, left: value, right: check.one });
    let mut exit = Block::new();
    if let Some(flag) = check.flag {
        exit.push(Statement::Store { pointer: flag, value: check.one }, Span::UNDEFINED);
    }
    exit.push(Statement::Break, Span::UNDEFINED);
    let mut block = Block::new();
    block.push(Statement::Emit(expressions.range_from(first)), Span::UNDEFINED);
    block.push(Statement::If { condition: exhausted, accept: exit, reject: Block::new() }, Span::UNDEFINED);
    block.push(Statement::Store { pointer: counter, value: next }, Span::UNDEFINED);
    block
}

/// Calls `visit` on every statement of `block`, nested ones included.
fn walk(block: &Block, visit: &mut dyn FnMut(&Statement)) {
    block.iter().for_each(|s| walk_statement(s, visit));
}

fn walk_statement(statement: &Statement, visit: &mut dyn FnMut(&Statement)) {
    visit(statement);
    match statement {
        Statement::Block(b) => walk(b, visit),
        Statement::If { accept, reject, .. } => {
            walk(accept, visit);
            walk(reject, visit);
        }
        Statement::Switch { cases, .. } => cases.iter().for_each(|c| walk(&c.body, visit)),
        Statement::Loop { body, continuing, .. } => {
            walk(body, visit);
            walk(continuing, visit);
        }
        _ => {}
    }
}

/// True if `block` waits for the other threads, itself or through one of the functions `with_barrier`.
fn has_barrier(block: &Block, with_barrier: &[Handle<Function>]) -> bool {
    let mut found = false;
    walk(block, &mut |s| {
        found |= match s {
            Statement::ControlBarrier(_) | Statement::WorkGroupUniformLoad { .. } => true,
            Statement::Call { function, .. } => with_barrier.contains(function),
            _ => false,
        }
    });
    found
}

/// Readbacks in flight at most: beyond, the flag keeps its value until the next pass.
const READBACKS: usize = 4;

const IDLE: u8 = 0;
const IN_FLIGHT: u8 = 1;
const READY: u8 = 2;
const FAILED: u8 = 3;

struct Readback {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
    /// Rank of the pass it describes.
    pass: Cell<u64>,
}

/// Overrun flag of a pipeline, read back without ever waiting for the GPU: the answer arrives a
/// frame or more after the pass.
pub(crate) struct LoopMonitor {
    flag: wgpu::Buffer,
    binding: wgpu::BindGroup,
    readbacks: Vec<Readback>,
    passes: Cell<u64>,
    /// Rank and flag of the most recent pass read back.
    latest: RefCell<(u64, bool)>,
}

impl LoopMonitor {
    /// Layout of the group [`FLAG_GROUP`].
    pub fn layout(device: &wgpu::Device, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayout {
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("projekt.loop_flag"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        })
    }

    pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        let buffer = |label, usage| device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: 4, usage, mapped_at_creation: false });
        let flag = buffer(
            "projekt.loop_flag",
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        );
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("projekt.loop_flag"),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: flag.as_entire_binding() }],
        });
        let readbacks = (0..READBACKS)
            .map(|_| Readback {
                buffer: buffer("projekt.loop_flag.readback", wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                state: Arc::new(AtomicU8::new(IDLE)),
                pass: Cell::new(0),
            })
            .collect();
        Self { flag, binding, readbacks, passes: Cell::new(0), latest: RefCell::new((0, false)) }
    }

    pub fn binding(&self) -> &wgpu::BindGroup {
        &self.binding
    }

    /// To call after encoding a pass of the pipeline: copies the flag, then clears it.
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder) {
        self.collect();
        let Some(free) = self.readbacks.iter().find(|r| r.state.load(Ordering::Acquire) == IDLE) else { return };
        self.passes.set(self.passes.get() + 1);
        free.pass.set(self.passes.get());
        free.state.store(IN_FLIGHT, Ordering::Release);
        encoder.copy_buffer_to_buffer(&self.flag, 0, &free.buffer, 0, 4);
        encoder.clear_buffer(&self.flag, 0, None);
        let state = free.state.clone();
        encoder.map_buffer_on_submit(&free.buffer, wgpu::MapMode::Read, .., move |r| {
            state.store(if r.is_ok() { READY } else { FAILED }, Ordering::Release);
        });
    }

    fn collect(&self) {
        for r in &self.readbacks {
            match r.state.load(Ordering::Acquire) {
                READY => {
                    let set = r.buffer.get_mapped_range(..).is_ok_and(|bytes| bytes.iter().any(|b| *b != 0));
                    r.buffer.unmap();
                    let mut latest = self.latest.borrow_mut();
                    if r.pass.get() > latest.0 {
                        *latest = (r.pass.get(), set);
                    }
                }
                FAILED => {}
                _ => continue,
            }
            r.state.store(IDLE, Ordering::Release);
        }
    }

    /// True if an invocation of the last pass read back ran out of budget.
    pub fn exceeded(&self) -> bool {
        self.collect();
        self.latest.borrow().1
    }
}

/// Warning of a node whose shader ran out of budget.
pub(crate) fn warning() -> String {
    warning_for(LOOP_BUDGET)
}

/// Same warning for a shader compiled with its own [`Guard::budget`].
pub(crate) fn warning_for(budget: u32) -> String {
    projekt_i18n::t!("engine.shader_guard.exceeded", budget = budget)
}

#[cfg(test)]
#[path = "shader_guard_tests.rs"]
mod tests;

//! Real GPU and CPU costs: sorted rows of the Performance panel, badge colors and the MCP report.
//!
//! GPU times come from wgpu timestamp queries (see `projekt_engine::GpuTimer`), read
//! without waiting, one or two frames late. CPU times are measured permanently by the engine
//! (see [`Engine::cpu_costs`]) and by the application for its whole frames.

use eframe::egui::{self, Color32, RichText};
use projekt_engine::{CpuCosts, Engine, GpuMemory, NodeCpu, RollingTimes, TimeStats};
use projekt_graph::{Graph, NodeId};
use projekt_mcp::{MemoryEntry, gpu_memory_json};
use serde_json::{Value, json};

/// Budget of a frame at 60 fps, in milliseconds.
pub const BUDGET_MS: f32 = 1000.0 / 60.0;

/// A node and its GPU cost.
#[derive(Debug, Clone, PartialEq)]
pub struct LineCost {
    pub id: NodeId,
    pub name: String,
    pub kind: String,
    pub ms: f32,
    /// Share of the frame budget (1.0 = 16.7 ms).
    pub part: f32,
}

/// Share of the frame budget that a time in milliseconds represents.
pub fn part_budget(ms: f32) -> f32 {
    ms / BUDGET_MS
}

/// Badge color by budget share: green under 10%, orange under 30%, red above.
pub fn color_part(part: f32) -> Color32 {
    if part < 0.10 {
        crate::theme::OK
    } else if part < 0.30 {
        crate::theme::WARNING
    } else {
        crate::theme::ERROR_TEXT
    }
}

/// Text of a cost ("0.42 ms").
pub fn text_ms(ms: f32) -> String {
    format!("{ms:.2} ms")
}

/// GPU costs of the graph nodes, from the most to the least expensive.
pub fn lines(graph: &Graph, engine: &Engine) -> Vec<LineCost> {
    engine
        .gpu_costs()
        .into_iter()
        .filter_map(|(id, d)| {
            let n = graph.node(id)?;
            let ms = d.as_secs_f32() * 1000.0;
            Some(LineCost { id, name: n.name.clone(), kind: n.kind.clone(), ms, part: part_budget(ms) })
        })
        .collect()
}

/// A node of the Performance panel: GPU time of its last measurement, CPU over the window.
struct Row {
    id: NodeId,
    name: String,
    kind: String,
    gpu: Option<f32>,
    cpu: Option<NodeCpu>,
}

/// Rows of the panel: the nodes by GPU cost, then those with a CPU cost only, by CPU cost.
fn rows(graph: &Graph, engine: &Engine, cpu: &CpuCosts) -> Vec<Row> {
    let mut v: Vec<Row> = lines(graph, engine)
        .into_iter()
        .map(|l| Row { id: l.id, cpu: cpu.nodes.iter().find(|c| c.node == l.id).copied(), name: l.name, kind: l.kind, gpu: Some(l.ms) })
        .collect();
    for c in &cpu.nodes {
        if !v.iter().any(|r| r.id == c.node)
            && let Some(n) = graph.node(c.node)
        {
            v.push(Row { id: c.node, name: n.name.clone(), kind: n.kind.clone(), gpu: None, cpu: Some(*c) });
        }
    }
    v
}

fn millis(d: std::time::Duration) -> f32 {
    d.as_secs_f32() * 1000.0
}

fn stats_json(stats: Option<TimeStats>) -> Value {
    stats.map_or(Value::Null, |s| json!({ "avg": millis(s.avg), "max": millis(s.max) }))
}

/// `cpu` object of `get_performance`.
fn cpu_json(graph: &Graph, cpu: &CpuCosts, frame_times: Option<&RollingTimes>) -> Value {
    let nodes: Vec<Value> = cpu
        .nodes
        .iter()
        .filter_map(|c| {
            let n = graph.node(c.node)?;
            Some(json!({
                "node": c.node.0, "name": n.name, "type": n.kind,
                "avg_ms": millis(c.times.avg), "max_ms": millis(c.times.max), "recomputed": c.recomputed,
            }))
        })
        .collect();
    json!({
        "window_frames": cpu.frames,
        "evaluation_ms": stats_json(cpu.evaluation),
        "frame_ms": stats_json(frame_times.and_then(RollingTimes::stats)),
        "nodes": nodes,
    })
}

/// GPU memory estimate of the nodes, named by the graph, from the largest (see [`Engine::gpu_memory`]).
pub fn memory_entries(graph: &Graph, memory: &GpuMemory) -> Vec<MemoryEntry> {
    memory
        .nodes
        .iter()
        .filter_map(|m| {
            let n = graph.node(m.node)?;
            Some(MemoryEntry { node: m.node, name: n.name.clone(), kind: n.kind.clone(), bytes: m.bytes })
        })
        .collect()
}

/// Report of the MCP tool `get_performance`.
pub fn report(graph: &Graph, engine: &Engine, frame_times: Option<&RollingTimes>) -> Value {
    let nodes: Vec<Value> = lines(graph, engine)
        .iter()
        .map(|l| json!({ "node": l.id.0, "name": l.name, "type": l.kind, "gpu_ms": l.ms, "budget_share": l.part }))
        .collect();
    let memory = engine.gpu_memory();
    json!({
        "available": engine.gpu_timing_available(),
        "mode": engine.gpu_timing_mode(),
        "frame_budget_ms": BUDGET_MS,
        "gpu_frame_ms": engine.gpu_frame().map(|d| d.as_secs_f32() * 1000.0),
        "output_fps": engine.output_frame_rate(),
        "nodes": nodes,
        "cpu": cpu_json(graph, &engine.cpu_costs(), frame_times),
        "gpu_memory": gpu_memory_json(memory.total(), memory.pool, &memory_entries(graph, &memory)),
    })
}

/// One line "label: average, maximum" of a CPU time.
fn cpu_line(ui: &mut egui::Ui, label: String, stats: Option<TimeStats>) {
    ui.horizontal(|ui| {
        ui.label(label);
        match stats {
            Some(s) => {
                let avg = millis(s.avg);
                ui.label(RichText::new(text_ms(avg)).monospace().color(color_part(part_budget(avg))));
                ui.weak(projekt_i18n::t!("performance.maximum", time = text_ms(millis(s.max))));
            }
            None => {
                ui.weak(projekt_i18n::t!("performance.measuring"));
            }
        }
    });
}

/// Content of the Performance panel. Returns the clicked node, to select.
pub fn panel(ui: &mut egui::Ui, graph: &Graph, engine: &Engine, fps_interface: f32, frame_times: &RollingTimes) -> Option<NodeId> {
    let cpu = engine.cpu_costs();
    cpu_line(ui, projekt_i18n::t!("performance.cpu_evaluation"), cpu.evaluation);
    cpu_line(ui, projekt_i18n::t!("performance.cpu_frame"), frame_times.stats());
    ui.horizontal(|ui| {
        ui.label(projekt_i18n::t!("performance.output_rate"));
        ui.label(RichText::new(projekt_i18n::t!("performance.rate", rate = format!("{:.0}", engine.output_frame_rate()))).monospace());
        ui.weak(projekt_i18n::t!("performance.interface_rate", rate = format!("{fps_interface:.0}")));
    });
    ui.separator();
    if engine.gpu_timing_available() {
        gpu_summary(ui, engine);
    } else {
        ui.label(RichText::new(projekt_i18n::t!("performance.unavailable.title")).strong().color(crate::theme::WARNING));
        ui.weak(projekt_i18n::t!("performance.unavailable.detail"));
    }
    ui.separator();
    let mut clicked_node = None;
    let rows = rows(graph, engine, &cpu);
    if rows.is_empty() {
        ui.weak(projekt_i18n::t!("performance.none"));
        return None;
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("performance_noeuds").num_columns(5).spacing([14.0, 3.0]).striped(true).show(ui, |ui| {
            ui.weak(projekt_i18n::t!("performance.column.node"));
            ui.weak(projekt_i18n::t!("performance.column.gpu"));
            ui.weak(projekt_i18n::t!("performance.column.budget"));
            ui.weak(projekt_i18n::t!("performance.column.cpu_average"));
            ui.weak(projekt_i18n::t!("performance.column.cpu_maximum"));
            ui.end_row();
            for row in &rows {
                let r = ui.selectable_label(false, &row.name).on_hover_text(projekt_i18n::t!("performance.entry", kind = row.kind, id = row.id.0));
                if r.clicked() {
                    clicked_node = Some(row.id);
                }
                match row.gpu {
                    Some(ms) => {
                        let part = part_budget(ms);
                        ui.label(RichText::new(text_ms(ms)).monospace().color(color_part(part)));
                        ui.label(RichText::new(format!("{:.0} %", part * 100.0)).monospace().weak());
                    }
                    None => {
                        ui.weak("-");
                        ui.weak("-");
                    }
                }
                match row.cpu {
                    Some(c) => {
                        let avg = millis(c.times.avg);
                        ui.label(RichText::new(text_ms(avg)).monospace().color(color_part(part_budget(avg))));
                        ui.label(RichText::new(text_ms(millis(c.times.max))).monospace().weak());
                    }
                    None => {
                        ui.weak("-");
                        ui.weak("-");
                    }
                }
                ui.end_row();
            }
        });
    });
    clicked_node
}

/// GPU figures of the panel, when the device measures them.
fn gpu_summary(ui: &mut egui::Ui, engine: &Engine) {
    let total = engine.gpu_frame().map(|d| d.as_secs_f32() * 1000.0);
    ui.horizontal(|ui| {
        ui.label(projekt_i18n::t!("performance.gpu_nodes"));
        match total {
            Some(ms) => ui.label(RichText::new(text_ms(ms)).monospace().color(color_part(part_budget(ms)))),
            None => ui.weak(projekt_i18n::t!("performance.measuring")),
        };
    });
    ui.weak(projekt_i18n::t!("performance.mode_budget", mode = engine.gpu_timing_mode(), budget = format!("{:.1}", BUDGET_MS)));
    let memory = engine.gpu_memory();
    ui.label(
        RichText::new(projekt_i18n::t!("performance.gpu_memory", mb = format!("{:.1}", projekt_mcp::memory_mb(memory.total()))))
            .monospace(),
    )
    .on_hover_text(projekt_i18n::t!("performance.gpu_memory_hint"));
    if engine.gpu_timing_uses_passes() {
        ui.weak(projekt_i18n::t!("performance.fallback_mode"));
    }
    if engine.gpu_timing_failures() > 0 {
        ui.label(
            RichText::new(projekt_i18n::t!("performance.readback_failures", count = engine.gpu_timing_failures()))
                .color(crate::theme::WARNING),
        );
    }
}

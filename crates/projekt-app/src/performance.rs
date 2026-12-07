//! Real GPU cost: sorted rows of the Performance panel, badge colors and the MCP report.
//!
//! Times come from wgpu timestamp queries (see `projekt_engine::GpuTimer`), read
//! without waiting, one or two frames late.

use eframe::egui::{self, Color32, RichText};
use projekt_engine::{Engine, GpuMemory};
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
pub fn report(graph: &Graph, engine: &Engine) -> Value {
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
        "gpu_memory": gpu_memory_json(memory.total(), memory.pool, &memory_entries(graph, &memory)),
    })
}

/// Content of the Performance panel. Returns the clicked node, to select.
pub fn panel(ui: &mut egui::Ui, graph: &Graph, engine: &Engine, fps_interface: f32) -> Option<NodeId> {
    if !engine.gpu_timing_available() {
        ui.label(RichText::new(projekt_i18n::t!("performance.unavailable.title")).strong().color(crate::theme::WARNING));
        ui.weak(projekt_i18n::t!("performance.unavailable.detail"));
        return None;
    }
    let total = engine.gpu_frame().map(|d| d.as_secs_f32() * 1000.0);
    ui.horizontal(|ui| {
        ui.label(projekt_i18n::t!("performance.gpu_nodes"));
        match total {
            Some(ms) => ui.label(RichText::new(text_ms(ms)).monospace().color(color_part(part_budget(ms)))),
            None => ui.weak(projekt_i18n::t!("performance.measuring")),
        };
    });
    ui.horizontal(|ui| {
        ui.label(projekt_i18n::t!("performance.output_rate"));
        ui.label(RichText::new(projekt_i18n::t!("performance.rate", rate = format!("{:.0}", engine.output_frame_rate()))).monospace());
        ui.weak(projekt_i18n::t!("performance.interface_rate", rate = format!("{fps_interface:.0}")));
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
    ui.separator();
    let mut clicked_node = None;
    let lines = lines(graph, engine);
    if lines.is_empty() {
        ui.weak(projekt_i18n::t!("performance.none"));
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Grid::new("performance_noeuds").num_columns(3).spacing([14.0, 3.0]).striped(true).show(ui, |ui| {
            for l in &lines {
                let r = ui.selectable_label(false, &l.name).on_hover_text(projekt_i18n::t!("performance.entry", kind = l.kind, id = l.id.0));
                if r.clicked() {
                    clicked_node = Some(l.id);
                }
                ui.label(RichText::new(text_ms(l.ms)).monospace().color(color_part(l.part)));
                ui.label(RichText::new(format!("{:.0} %", l.part * 100.0)).monospace().weak());
                ui.end_row();
            }
        });
    });
    clicked_node
}

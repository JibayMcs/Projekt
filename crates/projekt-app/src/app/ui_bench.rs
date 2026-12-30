//! Cost of one interface frame, measured on the real application without a window: panels, node
//! editor and tessellation, the graph evaluation excluded (see docs/dev/perf/t5.md).
//!
//! `PROJEKT_UI_BENCH=<project.projekt>` chooses the scene. Run it with `XDG_CONFIG_HOME`,
//! `XDG_DATA_HOME` and `XDG_CACHE_HOME` pointing at a temporary folder: the application reads and
//! writes its settings there.

use super::*;

const SIZE: [f32; 2] = [1600.0, 900.0];

struct Bench {
    app: App,
    ctx: egui::Context,
    frame: eframe::Frame,
    time: f64,
}

/// Cost of one frame: whole interface, node editor alone, tessellation (milliseconds), vertices.
#[derive(Default, Clone, Copy)]
struct Cost {
    interface: f64,
    editor: f64,
    tessellation: f64,
    vertices: usize,
}

impl Bench {
    fn new(path: PathBuf) -> Self {
        let runtime = tokio::runtime::Runtime::new().expect("runtime");
        let config = gpu::configuration_eframe();
        let rs = runtime
            .block_on(async {
                let instance = config.wgpu_setup.new_instance().await;
                RenderState::create(&config, &instance, None, Default::default()).await
            })
            .expect("GPU adapter");
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut app = App::new(rs, Some(path), false, true, ctx.clone());
        app.limit_frame_rate = crate::frame_rate::FrameLimit::Sync;
        app.limit_surface = app.limit_frame_rate;
        // No question over what is measured.
        app.session_offers.clear();
        Self { app, ctx, frame: eframe::Frame::_new_kittest(), time: 0.0 }
    }

    fn frame(&mut self) -> Cost {
        self.time += 1.0 / 60.0;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(SIZE[0], SIZE[1]))),
            time: Some(self.time),
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.0);
        let start = Instant::now();
        let output = self.ctx.run_ui(input, |ui| {
            eframe::App::ui(&mut self.app, ui, &mut self.frame);
        });
        let interface = start.elapsed();
        let start = Instant::now();
        let primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let tessellation = start.elapsed().as_secs_f64() * 1000.0;
        let vertices = primitives
            .iter()
            .map(|p| match &p.primitive {
                egui::epaint::Primitive::Mesh(m) => m.vertices.len(),
                egui::epaint::Primitive::Callback(_) => 0,
            })
            .sum();
        Cost { interface: interface.as_secs_f64() * 1000.0, editor: self.app.ms_editor, tessellation, vertices }
    }

    /// Median costs of `frames` frames without any graph evaluation.
    fn measure(&mut self, frames: usize) -> Cost {
        // A frame rate limit whose period never elapses: the interface is redrawn alone.
        let limit = self.app.limit_frame_rate;
        self.app.limit_frame_rate = crate::frame_rate::FrameLimit::I30;
        self.app.limit_surface = self.app.limit_frame_rate;
        let costs: Vec<Cost> = (0..frames)
            .map(|_| {
                self.app.last_evaluation = Instant::now();
                self.frame()
            })
            .collect();
        self.app.limit_frame_rate = limit;
        self.app.limit_surface = limit;
        let median = |f: fn(&Cost) -> f64| {
            let mut v: Vec<f64> = costs.iter().map(f).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2]
        };
        Cost {
            interface: median(|c| c.interface),
            editor: median(|c| c.editor),
            tessellation: median(|c| c.tessellation),
            vertices: costs.last().map_or(0, |c| c.vertices),
        }
    }
}

impl Bench {
    /// The application on the scene of `PROJEKT_UI_BENCH`, its editor settled.
    fn settled() -> Self {
        let path = PathBuf::from(std::env::var_os("PROJEKT_UI_BENCH").expect("PROJEKT_UI_BENCH=<project>"));
        let mut bench = Self::new(path);
        // Fills the curves, the thumbnails and the node sizes, and lets the automatic framing settle.
        for _ in 0..360 {
            bench.frame();
            std::thread::sleep(Duration::from_millis(14));
        }
        bench.app.toggle_pause();
        bench
    }

    /// Frames of the displayed nodes, in graph units, by id, after the view reached `zoom`.
    fn node_frames(&mut self, zoom: f32) -> BTreeMap<NodeId, Rect> {
        let k = zoom / self.app.transform.scaling;
        self.app.target_view = Some(view::zoom_around(self.app.transform, self.app.rect_editor.center(), k));
        for _ in 0..90 {
            self.measure(1);
        }
        let to_graph = self.app.transform.inverse();
        self.app.lasso.nodes().iter().map(|(n, r)| (*n, to_graph * *r)).collect()
    }
}

#[test]
#[ignore = "run by hand: needs a GPU and PROJEKT_UI_BENCH"]
fn culled_nodes_keep_their_frames() {
    let mut bench = Bench::settled();
    let all = bench.node_frames(0.2);
    let zoomed = bench.node_frames(1.5);
    assert_eq!(all.keys().collect::<Vec<_>>(), zoomed.keys().collect::<Vec<_>>());
    let moved: Vec<_> = all
        .iter()
        .filter(|(n, r)| (r.min - zoomed[n].min).length() > 1.0 || (r.size() - zoomed[n].size()).length() > 1.0)
        .map(|(n, r)| (*n, *r, zoomed[n]))
        .collect();
    assert!(moved.is_empty(), "{} of {} nodes moved: {:?}", moved.len(), all.len(), &moved[..moved.len().min(5)]);
}

#[test]
#[ignore = "benchmark run by hand: needs a GPU and PROJEKT_UI_BENCH"]
fn interface_cost() {
    let mut bench = Bench::settled();
    let nodes = bench.app.project.history.graph().nodes().count();
    println!("{nodes} nodes, window {}x{}", SIZE[0], SIZE[1]);
    let show = |name: &str, bench: &mut Bench| {
        for _ in 0..90 {
            bench.frame();
        }
        let c = bench.measure(240);
        println!(
            "{name}: zoom {:.2} | interface {:.2} ms (editor {:.2}) + tessellation {:.2} ms = {:.2} ms | {} vertices",
            bench.app.transform.scaling,
            c.interface,
            c.editor,
            c.tessellation,
            c.interface + c.tessellation,
            c.vertices,
        );
    };
    show("whole graph", &mut bench);
    // Working zoom: part of the graph is off screen.
    let center = bench.app.rect_editor.center();
    for (name, zoom) in [("zoom 0.5", 0.5), ("zoom 1", 1.0)] {
        let k = zoom / bench.app.transform.scaling;
        bench.app.target_view = Some(view::zoom_around(bench.app.transform, center, k));
        show(name, &mut bench);
    }
}

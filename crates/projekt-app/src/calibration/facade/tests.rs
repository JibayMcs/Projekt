//! From the simulated facade to the surfaces of the graph, and back after a move.

use std::path::Path;
use std::sync::OnceLock;

use projekt_graph::surfaces::{MAX_SURFACES, Shape, Surface, apply, parse_surfaces, unit_square_to_quad};
use projekt_graph::{Command, Graph, History, NodeId, ParamValue};

use super::bench::{OPENINGS, Site, corners};
use super::convert::{Converted, Figure, Frame, Point, Spot, convert};
use super::drafts::{Drafts, Status};
use super::place::{self, Item};
use super::realign::{between, realign};
use super::{Facade, search};
use crate::calibration::measurement::Measurement;
use crate::mapping::surfaces;

const IMAGE: [u32; 2] = [1920, 1080];

fn flat() -> &'static Measurement {
    static ONCE: OnceLock<Measurement> = OnceLock::new();
    ONCE.get_or_init(|| Site::new(0.0).measure("Before", 1))
}

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn worst(points: &[Point], truth: &[Point]) -> f64 {
    assert_eq!(points.len(), truth.len());
    points.iter().zip(truth).map(|(a, b)| distance(*a, *b)).fold(0.0, f64::max)
}

fn found_on(m: &Measurement) -> Vec<Figure> {
    search(m, 0.5, &|| false).iter().map(|f| Figure::quad(f.corners)).collect()
}

/// Points of the surfaces of a node, in projector pixels.
fn projected(h: &History, node: NodeId, projector: [u32; 2]) -> Vec<Vec<Point>> {
    let frame = Frame::new(projector, IMAGE);
    surfaces::read(h.graph(), node).unwrap().iter().map(|s| s.points.iter().map(|p| frame.to_projector(*p)).collect()).collect()
}

fn show() -> (History, NodeId, NodeId) {
    let mut h = History::new(Graph::new());
    let add = |h: &mut History, kind: &str, x: f32| h.apply(Command::AddNode { kind: kind.into(), position: [x, 0.0], name: None }).unwrap().created.unwrap();
    let source = add(&mut h, "texture.noise", 0.0);
    let output = add(&mut h, "output.screen", 300.0);
    h.apply(Command::Connect { from: (source, "output".into()), to: (output, "input".into()) }).unwrap();
    (h, source, output)
}

fn item(name: &str, figure: &Figure, converted: &Converted, frame: Frame, grid: bool) -> Item {
    let (shape, cols, rows, points) = converted.surface(figure, grid).unwrap();
    Item { name: name.into(), target: None, shape, cols, rows, points: points.into_iter().map(|p| frame.to_output(p)).collect() }
}

#[test]
fn the_windows_of_a_facade_land_at_the_right_place_in_the_projected_image() {
    let (site, m) = (Site::new(0.0), flat());
    let figures = found_on(m);
    assert_eq!(figures.len(), OPENINGS.len(), "{figures:?}");
    let frame = Frame::new(m.map.projector, IMAGE);
    let items: Vec<Item> = figures
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let c = convert(&m.map, f);
            assert!(c.complete() && !c.wants_grid(), "{c:?}");
            item(&format!("Window {}", i + 1), f, &c, frame, false)
        })
        .collect();
    let (mut h, source, output) = show();
    let before = h.graph().to_json();
    let (node, ids) = place::write(&mut h, output, None, &items).unwrap();
    assert_eq!(ids.len(), 6);
    let mut errors = Vec::new();
    for (points, opening) in projected(&h, node, m.map.projector).iter().zip(OPENINGS) {
        let truth = corners(opening).map(|[x, y]| site.lit(x, y));
        errors.push(worst(points, &truth));
    }
    println!("worst corner of each surface, in projector pixels: {errors:.2?}");
    // A pixel of this camera is two pixels of the projector.
    assert!(errors.iter().all(|e| *e < 2.5), "{errors:?}");

    // The image of the output goes through the new node, and a single undo removes everything.
    let g = h.graph();
    assert_eq!(g.effective_inputs(output).into_values().collect::<Vec<_>>(), [node]);
    assert_eq!(g.effective_inputs(node).into_iter().collect::<Vec<_>>(), [("input_1".to_string(), source)]);
    assert_eq!(place::surface_nodes(g, output), [node]);
    h.undo().unwrap();
    let count = |json: &str| Graph::from_json(json).unwrap().nodes().count();
    assert_eq!(h.graph().nodes().count(), count(&before));
    assert_eq!(h.graph().effective_inputs(output).into_values().collect::<Vec<_>>(), [source]);
    assert!(!h.can_redo() || h.redo().unwrap().is_some());
}

#[test]
fn a_curved_wall_gets_a_grid() {
    let site = Site::new(0.09);
    let m = site.measure("Curved", 3);
    // A band drawn across the wall, over the round window.
    let band = [-2.6, -0.25, 1.9, 0.15];
    let figure = Figure::quad(corners(band).map(|[x, y]| site.seen(x, y)));
    let c = convert(&m.map, &figure);
    let (quad, grid) = (c.quad_error.unwrap(), c.grid.as_ref().unwrap());
    println!("quad {quad:.2} px, grid {} x {}: {:.2} px", grid.side, grid.side, grid.error);
    assert!(c.complete() && c.wants_grid() && quad > 5.0 && grid.error < 2.0);
    // The points of the grid are where the camera sees them on the wall, checked without the map.
    let on_photo = unit_square_to_quad(corners(band).map(|[x, y]| site.seen(x, y).map(|v| v as f32))).unwrap();
    for (i, p) in grid.points.iter().enumerate() {
        let at = [i % grid.side, i / grid.side].map(|k| k as f64 / (grid.side - 1) as f64);
        let truth = m.map.locate(apply(&on_photo, at)).unwrap();
        assert!(distance(*p, truth) < 1.0);
    }
    let made = item("Band", &figure, &c, Frame::new(m.map.projector, IMAGE), true);
    assert_eq!((made.shape, made.points.len()), (Shape::Grid, grid.side * grid.side));
    let (mut h, _, output) = show();
    let (node, _) = place::write(&mut h, output, None, &[made]).unwrap();
    assert_eq!(surfaces::read(h.graph(), node).unwrap()[0].shape, Shape::Grid);

    // A dark window in the curve: its inside is not measured, the grid leans on its outline.
    let window = Figure::quad(corners(OPENINGS[0]).map(|[x, y]| site.seen(x, y)));
    let c = convert(&m.map, &window);
    assert!(c.complete(), "{c:?}");
    let truth = corners(OPENINGS[0]).map(|[x, y]| site.lit(x, y));
    let points: Vec<Point> = c.spots.iter().filter_map(Spot::point).collect();
    assert!(worst(&points, &truth) < 3.0, "{}", worst(&points, &truth));
}

#[test]
fn a_corner_outside_the_measurement_is_told_and_never_made_up() {
    let (site, m) = (Site::new(0.0), flat());
    let inside = corners([-1.0, -0.3, 0.4, 0.2]).map(|[x, y]| site.seen(x, y));
    let mut out = inside;
    out[1] = [638.0, 4.0];
    let figure = Figure::quad(out);
    let c = convert(&m.map, &figure);
    assert!(matches!(c.spots[1], Spot::Missing(_)) && !c.complete(), "{c:?}");
    assert!(c.spots.iter().enumerate().all(|(i, s)| i == 1 || matches!(s, Spot::Measured(_))));
    assert_eq!((c.surface(&figure, false), c.surface(&figure, true)), (None, None));
    // Crossed sides.
    let crossed = convert(&m.map, &Figure::quad([inside[0], inside[2], inside[1], inside[3]]));
    assert!(crossed.folded && !crossed.complete());
}

#[test]
fn the_border_of_the_projected_light_is_not_a_window() {
    // A small projection in the middle of the photo: its border is the largest rectangle there.
    let mut site = Site::new(0.0);
    site.projector.focal = 1.6;
    let m = site.measure("Small", 4);
    let lit = [[0.0, 0.0], [1280.0, 0.0], [1280.0, 720.0], [0.0, 720.0]];
    let inverse = m.map.inverse();
    let border = lit.map(|p: Point| inverse.locate([p[0].clamp(3.0, 1277.0), p[1].clamp(3.0, 717.0)]).unwrap_or_default());
    for f in found_on(&m) {
        let points: [Point; 4] = f.points.as_slice().try_into().unwrap();
        assert!(projekt_graph::quad_detect::likeness(&points, &border) < 0.7, "{points:?}");
    }
}

#[test]
fn the_surfaces_follow_a_projector_that_moved() {
    let (before, m) = (Site::new(0.0), flat());
    let frame = Frame::new(m.map.projector, IMAGE);
    let (mut h, _, output) = show();
    let items: Vec<Item> = found_on(m).iter().enumerate().map(|(i, f)| item(&format!("W{i}"), f, &convert(&m.map, f), frame, false)).collect();
    let (node, _) = place::write(&mut h, output, None, &items).unwrap();
    // Set by hand since: a shape of another kind, its own settings, and one off the projector.
    surfaces::edit(&mut h, node, None, |list| {
        let near = |x: f64, y: f64| frame.to_output(before.lit(x, y));
        list[1].opacity = 0.5;
        list[1].source = 3;
        list.push(Surface { id: 40, name: "Triangle".into(), shape: Shape::Triangle, points: vec![near(-1.0, 0.0), near(0.4, 0.1), near(0.2, 1.6)], ..Default::default() });
        list.push(Surface { id: 41, name: "Away".into(), points: vec![[1.5, 0.0], [2.0, 0.0], [2.0, 0.5], [1.5, 0.5]], ..Default::default() });
        true
    })
    .unwrap();
    let old_list = surfaces::read(h.graph(), node).unwrap();

    for (what, site) in [("projector", before.projector_moved()), ("projector and phone", before.projector_moved().camera_moved())] {
        let after = site.measure("After", 2);
        let marks = [[-3.0, -1.8], [3.0, -1.7], [2.0, 1.8], [-2.8, 1.7]];
        let change = (what != "projector").then(|| {
            // Clicked by hand: rounded to the pixel.
            let on = |s: &Site| marks.map(|[x, y]| s.seen(x, y).map(f64::round)).to_vec();
            between(&on(&before), &on(&site)).unwrap()
        });
        let result = realign(&m.map, frame, &old_list, change);
        assert_eq!(result.lost, ["Away"]);
        assert_eq!(result.moved.len(), 7);
        let mut drafts = Drafts::default();
        drafts.bring(node, result.moved.into_iter().map(|r| (r.id, r.name, r.figure)));
        let items: Vec<Item> = drafts
            .list
            .iter()
            .map(|d| {
                assert_eq!(d.status(Some(node), &old_list), Status::Corrected);
                let c = convert(&after.map, &d.figure);
                Item { target: d.target(Some(node), &old_list), ..item(&d.name, &d.figure, &c, frame, c.wants_grid()) }
            })
            .collect();
        let mut again = h.clone();
        place::write(&mut again, output, Some(node), &items).unwrap();
        let list = surfaces::read(again.graph(), node).unwrap();
        assert_eq!(list.iter().map(|s| (s.id, &s.name, s.opacity, s.source)).collect::<Vec<_>>(), old_list.iter().map(|s| (s.id, &s.name, s.opacity, s.source)).collect::<Vec<_>>());
        assert_eq!(list[7], old_list[7]);
        let points = projected(&again, node, after.map.projector);
        let errors: Vec<f64> = points.iter().zip(OPENINGS).map(|(p, o)| worst(p, &corners(o).map(|[x, y]| site.lit(x, y)))).collect();
        let left: Vec<f64> = projected(&h, node, m.map.projector).iter().zip(OPENINGS).map(|(p, o)| worst(p, &corners(o).map(|[x, y]| site.lit(x, y)))).collect();
        println!("{what} moved: {errors:.2?} px, instead of {left:.0?} px");
        let limit = if what == "projector" { 3.5 } else { 6.0 };
        assert!(errors.iter().all(|e| *e < limit) && left.iter().all(|e| *e > 20.0), "{errors:?} {left:?}");
        // One undo step.
        again.undo().unwrap();
        assert_eq!(surfaces::read(again.graph(), node).unwrap(), old_list);
    }
}

#[test]
fn writing_keeps_what_the_node_became_meanwhile() {
    let (mut h, _, output) = show();
    let quad = |name: &str, target| Item { name: name.into(), target, shape: Shape::Quad, cols: 3, rows: 3, points: vec![[0.1, 0.1], [0.2, 0.1], [0.2, 0.2], [0.1, 0.2]] };
    let (node, ids) = place::write(&mut h, output, None, &[quad("A", None)]).unwrap();
    surfaces::edit(&mut h, node, None, |list| {
        list[0].name = "Mine".into();
        list.push(Surface { id: 9, name: "A".into(), points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], locked: true, ..Default::default() });
        true
    })
    .unwrap();
    let kept = surfaces::read(h.graph(), node).unwrap();
    let (_, new) = place::write(&mut h, output, Some(node), &[quad("A", None), quad("Gone", Some(77))]).unwrap();
    let list = surfaces::read(h.graph(), node).unwrap();
    assert_eq!(list[..2], kept[..]);
    // A name already taken gets a number; a surface removed meanwhile is made again.
    assert_eq!(list[2..].iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["A 2", "Gone"]);
    assert!(new.iter().all(|id| !ids.contains(id) && *id != 9));

    // Too many: nothing at all is written.
    let many: Vec<Item> = (0..MAX_SURFACES).map(|i| quad(&i.to_string(), None)).collect();
    let revision = h.graph().revision();
    assert!(place::write(&mut h, output, Some(node), &many).is_err());
    // A damaged list is not replaced.
    h.apply(Command::SetParam { node, param: "surfaces".into(), value: ParamValue::Text("[{".into()) }).unwrap();
    assert_eq!(h.graph().revision(), revision + 1);
    assert!(place::write(&mut h, output, Some(node), &[quad("A", None)]).is_err());
    assert!(parse_surfaces("[{").is_err());
    // Nor is another node taken for this one.
    assert!(place::write(&mut h, output, Some(output), &[quad("A", None)]).is_err());
}

#[test]
fn a_node_that_deforms_the_image_after_the_surfaces_is_told() {
    let (mut h, source, output) = show();
    let warp = h.apply(Command::AddNode { kind: "texture.grid_warp".into(), position: [600.0, 0.0], name: None }).unwrap().created.unwrap();
    let list = h.apply(Command::AddNode { kind: "texture.surfaces".into(), position: [500.0, 0.0], name: None }).unwrap().created.unwrap();
    h.apply(Command::Disconnect { from: (source, "output".into()), to: (output, "input".into()) }).unwrap();
    for (from, to, port) in [(source, list, "input_1"), (list, warp, "input"), (warp, output, "input")] {
        h.apply(Command::Connect { from: (from, "output".into()), to: (to, port.into()) }).unwrap();
    }
    assert_eq!(place::surface_nodes(h.graph(), output), [list]);
    assert_eq!(place::deformed_after(h.graph(), output, list), Some(warp));
    // A new node goes after the deformation.
    let shape = Item { name: "A".into(), target: None, shape: Shape::Quad, cols: 3, rows: 3, points: vec![[0.1, 0.1], [0.2, 0.1], [0.2, 0.2], [0.1, 0.2]] };
    let (new, _) = place::write(&mut h, output, None, &[shape]).unwrap();
    assert_eq!(place::deformed_after(h.graph(), output, new), None);
}

#[test]
fn an_output_inside_a_component_gets_its_node_there() {
    let (mut h, _, output) = show();
    let group = h.apply(Command::Group { nodes: vec![output], name: None }).unwrap().created.unwrap();
    let shape = Item { name: "A".into(), target: None, shape: Shape::Quad, cols: 3, rows: 3, points: vec![[0.1, 0.1], [0.2, 0.1], [0.2, 0.2], [0.1, 0.2]] };
    let (node, _) = place::write(&mut h, output, None, &[shape]).unwrap();
    assert_eq!(h.graph().parent_of(node), Some(group));
    assert_eq!(place::surface_nodes(h.graph(), output), [node]);
    h.undo().unwrap();
    assert!(h.graph().node(node).is_none());
}

#[test]
fn proposals_are_kept_refused_corrected_and_never_come_back() {
    let found = search(flat(), 0.5, &|| false);
    let mut d = Drafts::default();
    d.propose(&found);
    assert_eq!((d.list.len(), d.proposals().len()), (6, 6));
    let keys: Vec<u64> = d.list.iter().map(|d| d.key).collect();
    d.keep(&[keys[0], keys[1]].into(), &[]);
    d.reject(&[keys[2]].into());
    let names: Vec<String> = d.list.iter().filter(|d| d.kept).map(|d| d.name.clone()).collect();
    assert_eq!(names, [projekt_i18n::t!("facade.default_name", n = 1), projekt_i18n::t!("facade.default_name", n = 2)]);
    // A corrected shape stays as it is, even after another search.
    let mine = d.get_mut(keys[0]).unwrap();
    mine.figure.points[0][0] += 6.0;
    mine.touch();
    let corrected = mine.figure.clone();
    d.propose(&found);
    assert_eq!((d.list.len(), d.proposals().len()), (5, 3));
    assert_eq!(d.get(keys[0]).unwrap().figure, corrected);
    d.take_back();
    assert_eq!((d.list.len(), d.refused.len()), (6, 0));
    // The names of the surfaces of the node count too.
    let taken = [Surface { name: projekt_i18n::t!("facade.default_name", n = 3), ..Default::default() }];
    let key = d.draw([[10.0, 60.0], [10.0, 10.0], [90.0, 10.0], [90.0, 60.0]], &taken);
    assert_eq!(d.get(key).unwrap().name, projekt_i18n::t!("facade.default_name", n = 4));
    assert_eq!(d.get(key).unwrap().figure.points[0], [10.0, 10.0]);
}

#[test]
fn an_image_of_other_proportions_is_where_the_output_shows_it() {
    let f = Frame::new([1920, 1200], [1920, 1080]);
    assert!(!f.fills() && Frame::new([1280, 720], [1920, 1080]).fills());
    assert_eq!((f.to_output([0.0, 60.0]), f.to_output([1920.0, 1140.0])), ([0.0, 0.0], [1.0, 1.0]));
    assert_eq!(f.to_projector([0.5, 0.0]), [960.0, 60.0]);
}

/// Makes the measurements of `scripts/gui-test/audit/windows/calibration-facade.scenario`:
/// `PROJEKT_FACADE_FOLDER=folder cargo test -p projekt-app --lib makes_the_facade -- --ignored`.
#[test]
#[ignore = "writes a fixture"]
fn makes_the_facade_of_the_interface_test() {
    use crate::calibration::measurement::save;
    let folder = std::path::PathBuf::from(std::env::var_os("PROJEKT_FACADE_FOLDER").expect("PROJEKT_FACADE_FOLDER"));
    let site = Site::new(0.03);
    save(&folder, &site.measure("Avant", 1_780_000_000), true).unwrap();
    save(&folder, &site.projector_moved().measure("Projecteur bouge", 1_780_086_400), true).unwrap();
    save(&folder, &site.projector_moved().camera_moved().measure("Tout bouge", 1_780_090_000), true).unwrap();
}

/// A window with one shape drawn on the photo and written in the graph of a project never saved.
fn written_window() -> (Facade, History, NodeId) {
    let (mut h, _, _) = show();
    let mut facade = Facade::default();
    let key = facade.drafts.draw(corners(OPENINGS[0]).map(|[x, y]| Site::new(0.0).seen(x, y)), &[]);
    let d = facade.drafts.get_mut(key).unwrap();
    d.converted = Some((d.revision, convert(&flat().map, &d.figure)));
    let target = facade.target(&h, &|_| None);
    facade.place(&mut h, &target);
    let node = facade.drafts.list[0].linked.as_ref().unwrap().node;
    (facade, h, node)
}

/// Another document with the same node and surface ids, holding its own surface.
fn foreign(node: NodeId) -> History {
    let (mut h, _, output) = show();
    let shape = Item { name: "Foreign".into(), target: None, shape: Shape::Quad, cols: 3, rows: 3, points: vec![[0.6, 0.6], [0.7, 0.6], [0.7, 0.7], [0.6, 0.7]] };
    assert_eq!(place::write(&mut h, output, None, &[shape]).unwrap().0, node);
    h
}

#[test]
fn a_link_of_a_replaced_document_never_corrects_a_surface_of_the_new_one() {
    // Opened from a project never saved, then "new project" from such a project.
    for path in [Some(Path::new("/nowhere/other.projekt")), None] {
        // In the graph and unchanged, in the graph and changed since, and refused from the photo.
        for (changed, refused) in [(false, false), (true, false), (true, true)] {
            let (mut facade, _, node) = written_window();
            let key = facade.drafts.list[0].key;
            facade.drafts.list[0].changed = changed;
            if refused {
                facade.drafts.reject(&[key].into());
            }
            let mut h = foreign(node);
            let kept = surfaces::read(h.graph(), node).unwrap();
            facade.document_replaced();
            if facade.project.as_deref() != path {
                facade.change_project(path);
            }
            facade.drafts.take_back();
            // Nothing that was not written is lost.
            assert_eq!(facade.drafts.list.len(), usize::from(changed));
            let target = facade.target(&h, &|_| None);
            assert_eq!(target.node, Some(node));
            assert!(facade.plan(&target).corrected.is_empty());
            facade.place(&mut h, &target);
            assert_eq!(surfaces::read(h.graph(), node).unwrap()[..1], kept[..]);
        }
    }
}

#[test]
fn saving_under_a_name_keeps_the_links() {
    let (mut facade, _, node) = written_window();
    let linked = facade.drafts.list[0].linked.clone();
    for path in ["/nowhere/first.projekt", "/elsewhere/copy.projekt"] {
        facade.change_project(Some(Path::new(path)));
        assert_eq!(facade.drafts.list[0].linked, linked);
        assert_eq!(facade.goal.node, Some(node));
    }
}

#[test]
fn a_shape_whose_writing_was_undone_is_not_lost_with_the_document() {
    let (mut facade, mut h, _) = written_window();
    facade.check_links(&h);
    assert!(!facade.drafts.list[0].changed);
    h.undo().unwrap();
    facade.check_links(&h);
    facade.document_replaced();
    assert_eq!(facade.drafts.list.len(), 1);
    assert_eq!(facade.drafts.list[0].linked, None);
}

#[test]
fn a_placed_shape_is_still_placed_after_undo_and_redo() {
    let (mut facade, mut h, node) = written_window();
    facade.check_links(&h);
    h.undo().unwrap();
    facade.check_links(&h);
    assert!(facade.drafts.list[0].missing);
    h.redo().unwrap();
    facade.check_links(&h);
    assert!(!facade.drafts.list[0].missing);
    assert!(!facade.drafts.list[0].changed);
    let target = facade.target(&h, &|_| None);
    assert_eq!(target.node, Some(node));
    let surfaces = target.surfaces.as_deref().unwrap_or_default();
    assert_eq!(facade.drafts.list[0].status(target.node, surfaces), Status::Written);
    let plan = facade.plan(&target);
    assert!(plan.new.is_empty() && plan.corrected.is_empty());
}

#[test]
fn a_corrected_shape_is_still_to_correct_after_undo_and_redo() {
    let (mut facade, mut h, node) = written_window();
    let d = &mut facade.drafts.list[0];
    d.touch();
    d.converted = Some((d.revision, convert(&flat().map, &d.figure)));
    h.undo().unwrap();
    facade.check_links(&h);
    h.redo().unwrap();
    facade.check_links(&h);
    let target = facade.target(&h, &|_| None);
    assert_eq!(target.node, Some(node));
    assert_eq!(facade.plan(&target).corrected.len(), 1);
}

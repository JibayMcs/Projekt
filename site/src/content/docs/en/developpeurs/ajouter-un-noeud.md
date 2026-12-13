---
title: Add a node
description: Add a node type to Projekt, from its definition to its reference page.
---

A node type fits in two files, without changing any central list:

| What | Where | Declared by |
| --- | --- | --- |
| Definition (ports, parameters) | `crates/projekt-graph/src/nodes/<file>.rs` | `define_node!(function)` |
| Operator (GPU or CPU computation) | `crates/projekt-engine/src/operators/<file>.rs` | `operator!("kind", Type)` or `fullscreen!("kind", Type)` |

A `build.rs` in each of the two crates turns every `*.rs` file in these folders into a
module: there is no `mod` to write. The macros put the definition and the factory into
distributed registries (`inventory` crate). `Registry::builtin()` and
`projekt_engine::factory(kind)` find them at startup. The engine knows no node name: it creates
one operator per node of the graph.

The `every_registry_node_has_an_operator_and_vice_versa` test (projekt-engine) fails if a
definition has no operator, or the other way around.

## Conventions

- **Identifier (`kind`)**: `family.name`, lowercase and in English (`texture.blur`,
  `value.lfo`). It is written into `.projekt` files: once published, it never changes, and
  neither do the port and parameter identifiers, also in English (`snake_case`).
- **File names**: the kind with `_` instead of the dot (`texture_blur.rs`), the same in both
  crates.
- **Category**: `texture`, `channels`, `geometry`, `value`, `output`, `component` or `ableton`.
  The add menu and the reference use it.
- **Code in English**: identifiers, comments, log messages. **Displayed texts live in the
  translation catalogs**: labels, descriptions and parameter choices go into
  `crates/projekt-i18n/locales/fr/` (French, the reference language) and
  `crates/projekt-i18n/locales/en/` (English) (see `docs/dev/i18n.md`), under keys such as
  `node.texture.mix.label` and `node.texture.mix.param.factor.label`, never in the Rust code.
- **Reserved `tex_` prefix**: the common resolution and format parameters use it.

## 1. The definition (projekt-graph)

A real example, `crates/projekt-graph/src/nodes/texture_mix.rs`:

```rust
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mix", "texture")
        .with_input("a", PortType::Texture)
        .with_input("b", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("factor", ParamValue::Float(0.5)).range(0.0, 1.0))
}

define_node!(definition);
```

What `NodeKindDef` offers:

- `with_input(name, type)`: required input. When it is not connected, the evaluation puts the node
  in error and it keeps its last image; the operator is not called.
- `with_optional_input(name, type)`: the operator is called even without a link.
- `with_output(name, type)`: the main output of a Texture node is called `output`.
- `with_param(ParamDef)`: `ParamDef::new(id, default)`, then if needed
  `.range(min, max)` (checked on every change and on load), `.unit("Hz")`, or
  `.choices(&["Sinus", "Triangle"])` (an `Int` parameter shown as a drop-down list).
- `with_channel(name)`: declares a published channel, for a Channels node whose names are fixed.
  The reference lists them (see below).
- `.structural()`: reserved for nodes that organize the graph without computing anything
  (component, component input and output). They have no operator.

Value types: `Float`, `Int`, `Bool`, `Vec2`, `Vec3`, `Color` (linear RGBA), `Text`, `Points` (list of normalized `[x, y]` points, origin at the top left; `max_points` limits their count).

### Resolution and format: nothing to do

Every node with a Texture output automatically gets four common parameters
(`crates/projekt-graph/src/resolution.rs`): `tex_resolution` (Inherited from input, Project or
Fixed), `tex_width` and `tex_height` (Fixed mode), `tex_format` (16-bit float or 8-bit).
"Inherited" takes the resolution of the first connected Texture input, in the order of the inputs
in the definition: so the order of your inputs decides which one is inherited from.

## 2. The operator (projekt-engine)

### Common case: a fullscreen pass

Most Texture nodes are a WGSL fragment applied to the whole image. A real example,
`crates/projekt-engine/src/operators/texture_mix.rs`:

```rust
use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Mix;

impl Fullscreen for Mix {
    const INPUTS: &'static [&'static str] = &["a", "b"];
    // u.p.x = factor
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let ca = textureSampleLevel(a, smp, in.uv, 0.0);
    let cb = textureSampleLevel(b, smp, in.uv, 0.0);
    return mix(ca, cb, u.p.x);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        Uniforms::p([ctx.params.float("factor"), 0.0, 0.0, 0.0])
    }
}

fullscreen!("texture.mix", Mix);
```

The engine puts a header before `FRAGMENT`: the `u` uniforms (`u.p`, `u.q`, `u.r` filled by
`uniforms()`, and `u.globals` = time, width, height, time step), a `smp` sampler, one
`texture_2d<f32>` per input name, and the `VertexOutput { pos, uv }` struct. If the result
depends on time, add `fn time_dependent(params) -> bool` returning true; otherwise the node is
only recomputed when its parameters, inputs or resolution change.

### General case: implement `Operator`

For anything that is not a single pass (clear, CPU value, relay, state carried from one frame to
the next, several passes), implement the `Operator` trait
(`crates/projekt-engine/src/operator.rs`): `evaluate` returns an `OpResult` (`Image`, `Value`,
`Channels`, `Geometry`, `Relay`, `Unchanged`) or an error, which the editor shows on the node.
One instance is created per node and keeps its state (previous frame, decoder, pipeline).
Register it with `operator!("kind", Type)` if `Type` implements `Default`, otherwise with
`operator!("kind", factory = my_function)`.

The channels returned by `OpResult::Channels(vec![(name, value)])` are read downstream with
`ctx.channel(port, name)`. When their names are fixed, also declare them with `with_channel`:
this is the list that the reference publishes.

## 3. The description in the interface and in the reference

The Library panel of the application shows a description for each type. It lives in the
translation catalog (`crates/projekt-i18n/locales/fr/graph.toml` and
`crates/projekt-i18n/locales/en/graph.toml`, key `node.<kind>.description`). A type
without an entry gets a description deduced from its ports (`crates/projekt-app/src/catalog.rs`):
add your own, along with the label of the node and those of its parameters.

The site reference comes from the same registry. Regenerate it with:

```sh
sh site/scripts/catalogue.sh
```

This script runs `projekt --catalog-json`, without a window or a GPU, and writes the catalog files
in `site/src/data/`. These files are versioned: commit them with the node. The category page is
built when the site is built.

## 4. Check

```sh
sh scripts/check-rust.sh
```

Add a targeted test in the node file (the `tests` module of the file) if the behavior calls for
it. To see the render, `projekt --snapshot project.projekt output.png` renders a project without
opening a window (see [Testing](../essais/)).

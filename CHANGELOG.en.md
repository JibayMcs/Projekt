# Changelog

Format: one `## [X.Y.Z] - YYYY-MM-DD` section per version, the same versions as in
`CHANGELOG.md` (French). The `scripts/release.sh` script refuses to publish a version that has no
section in both files, and the CI uses both sections as the release notes (English first, then
French).

## [0.16.0] - 2026-12-31

This version brings surface mapping, calibration with a phone or a camera, 3D alignment of a projector and depth estimated by AI, as well as expressions on settings, simulations and 3D particles on the graphics card, new picture sources, and fixes the cases where a project, a scene or an export could be lost.

### New features
- **Surfaces**: a single node holds every mapping surface of an output (quads, triangles, ellipses, polygons, grids), each with its source, region, opacity, edge feather and blend mode. They are edited with the mouse, with snapping, and a starting layout creates the windows of a facade.
- **Calibrate with a camera** (Projection menu): Projekt projects patterns, filmed by a phone (QR code, no application to install, also over a USB cable or a hotspot), a webcam or a video file, and measures where each pixel of the projector lands. The projection flashes: a warning says so before it starts.
- **Surfaces on the photo**: after the measurement, place the surfaces on the photo of the facade, with proposals to check, and move them back if the projector moved.
- **Straighten the image**: the image looks straight from where the camera is, with one or several projectors, fades included.
- **3D alignment**: the **Aligned Projector** node finds the position and optics of a projector from points of a 3D model, placed with the mouse or clicked on the photo. The 3D cameras have a lens shift (`shift_x`, `shift_y`).
- **AI Depth**: a node estimates a **relative** depth (not in meters) of a camera or video live (11 to 13 per second on an RTX 4070 laptop), and **Compute depth** writes it for a file. The model is downloaded on demand, after you agree.
- Calibration and 3D alignment have only been checked by simulation: not yet with a real projector, a real phone or on Windows.
- **Expressions**: a setting can be computed by a formula (link icon, **Compute with an expression**, or `=` in a number field) from time, the Ableton tempo, channels of another node or cells of a table, with completion and errors shown under the field. Claude can also set them over MCP.
- **Table**: a node reads a CSV or TSV, typed or from a file, publishes the number columns as channels and supplies texts to expressions.
- **Compute**: a node runs a WGSL compute shader with a memory kept from one frame to the next.
- **Fluid** and **Reaction-Diffusion**: two simulations on the graphics card, for smoke, ink and living patterns.
- **3D Particles**: up to a million particles, with **Particle Force** and **Particle Collider** (including a force written in WGSL), rendered as points, sprites, trails or meshes, with shadows for meshes and sorting of transparent sprites.
- **Photoshop Layers**: a node reads a PSD file and outputs the merged picture, a layer or a group, reloaded on every save.
- **Depth camera** and **Depth points**: **simulated** depth or depth played back from a recording, as a texture and a point cloud. No real sensor is supported.
- **Screen capture on Wayland** (`portal` source) through the sharing window of the system. It has not been tried on a real Wayland session yet.
- **Antialias** (FXAA) and **Points to texture**: smooth edges, and read the points of a geometry in a shader.
- **Guarded shaders**: an endless loop stops after an iteration budget and the node warns you, instead of freezing the graphics card.
- **Align with the mouse**: the Corner Pin, Grid Warp, Drawn Mask and Edge Blend nodes have an **Align with the mouse** button in their settings. It starts mapping mode on the output the node is connected to.

### Fixes
- **Closing Projekt** with unsaved changes now asks: Save, Don't save or Cancel. The question names the project and the scene concerned, and the window stays open if the save fails.
- **What you are still typing** (code, note, node name) is taken into account before saving, closing or switching projects.
- **Notes and frames**: closing the edit window with its cross or Escape keeps your text. Ctrl+Z takes it back, **Cancel** drops it.
- **After an abrupt stop**, unsaved work is reloaded and reported as such, without touching your file. Work from another project or from a second window is set aside and offered back.
- **Scenes**: their changes are copied aside and offered back after an abrupt stop. A scene can no longer overwrite the main project, and a scene requested by one project no longer lands in the next one.
- **Several Projekt windows** no longer overwrite each other's automatic copy.
- **File explorer**: a path chosen after the project changed is no longer used.
- **Export**: an existing video is only replaced after you confirm it in the window, and only once the new export is complete. A new image sequence goes to a new folder instead of mixing with the old one. A canceled or failed export no longer deletes anything that existed.
- **Live recording**: two recordings started within the same second no longer overwrite each other. "Saved" shows once the file is really finished, an error is reported, and quitting Projekt closes the files first.

## [0.15.0] - 2026-12-19

This version gets Projekt ready for the stage: video mapping on the output window, MIDI learn, control panels and a performance view. The interface has also been reviewed from end to end.

### New features
- **Mapping mode**: press M in the output window (or use the viewer button) to align the image right on the projection. It targets the Corner Pin, Grid Warp, Drawn Mask and Edge Blend nodes upstream of the output; Tab changes the target, the arrows move by one pixel (Shift: a tenth), G shows a test pattern, Ctrl+Z undoes, Escape leaves. The handles never show in the render, NDI, Spout or exports.
- **Multi-projector wizard** (right click on a texture): 2 to 8 projectors side by side or stacked, with adjustable overlap; creates in a single undo step a component with, for each projector, a crop, a blend, an alignment and a screen output.
- **New nodes**: **Edge Blend** (soft seam between two projectors, curve, gamma, black level), **Drawn Mask** (outline of points, polygon or curve, soft edge, invert) and **Grid Warp** (grid of 2 to 17 columns and rows, linear or smooth).
- **Learn MIDI**: right-click the link icon of a setting, then move a fader or a knob on your controller: the setting follows it. Projekt creates or reuses one MIDI In node per device, and a single Ctrl+Z undoes it. A color is learned component by component.
- **Control panels** (View > Panels): faders, knobs, buttons, toggles, XY pads, preset pads, GO and previous cue, text. Edit mode to build, play mode to play; preset pads and cue buttons can be learned in MIDI too. Right click on a setting: **Add to panel**.
- **Performance view** (F10): the panels full screen, a bar with current and next cue, GO and Back, fade to black, output choice and indicators (MIDI, Ableton, GPU, frame rate), and a collapsible output preview. The project structure is locked during the show. Without a panel, the view offers to build one from your presets and cues. Shortcuts: Space (GO), Backspace, 1 to 9 (presets), B (black).

### Improvements
- **Reviewed interface**: margins, borders, alignment and labels made consistent across every window, menu and panel, checked by an automatic audit bench at two screen sizes.
- **Binding to a channel**: a link icon at the end of each setting replaces the "Bind to a channel" button. Its menu picks the source and the channel, then sets scale, offset and clamping. The bound state shows in green under the setting name. A Channels wire dropped on a color asks which component to bind.
- **Menus**: keyboard shortcuts aligned on the right, new **Projection** menu.
- **Toolbar**: state of the Ableton link (waiting, connected with the tempo, port in use, unavailable).
- **Status bar**: an "N nodes in error" indicator takes you to the faulty node in one click.
- **Parameters panel**: the pin and **Expose on component** become icons at the end of the rows.
- Guide: new **Playing live** page, **Projection** page rewritten as a video mapping guide, Interface, Nodes and links and Shader pages updated for the new interface.

## [0.14.0] - 2026-12-11

Projekt now speaks English: the interface, the Projekt Link plugin, the guide and the release notes exist in French and in English.

### New features
- **English interface**: on first launch, Projekt shows up in French if your system is in French, in English otherwise. The **Help > Language** menu offers **Automatic (system)**, **Français** or **English**; the choice applies after a restart.
- **Command line**: `--lang fr` or `--lang en` (and the `PROJEKT_LANG` variable) force the language of one launch, `--help`, `--snapshot` and `--catalog-json` included.
- **Projekt Link plugin**: its windows follow the system language.
- **English documentation**: the whole guide, the Music, Claude and MCP and Contributing pages, the node reference, downloads and what's new are available under `/en/`, with a language picker in the top bar. French addresses do not change.
- **Bilingual release notes**: the What's new page exists in both languages, the GitHub release gives the notes in English then French, and the update banner shows them in the interface language, with the link to the right page.

### Improvements
- Website: a link to the GitHub repository, with its star count, in the top bar of the documentation and the home page.

## [0.13.0] - 2026-12-11

This version makes wiring simpler: types that can be converted connect on their own, compatible ports light up while you drag, and a Channels wire dropped on a setting binds it to the channel.

### New features
- **Automatic converters**: connecting a Texture output to a Channels input (or the reverse), or a Geometry output to a Texture input, inserts the converter node on its own (Texture to Channels, Channels to Texture, 3D Render), and a single Ctrl+Z undoes it. Other pairs are still refused, with a message that tells you what to do instead.
- **Highlighted ports**: while you drag a wire, the ports that can receive it (converters included) stay bright, and the others fade out.
- **Binding with a wire**: dropping a Channels wire on a setting of the parameter panel binds it to the channel. If the source has several channels, a **Channel to bind** menu asks which one to use.

### Improvements
- **Port tooltips**: hovering a port shows its type, and the converters it triggers if you connect a wire to it.
- **Refusal messages**: a refused wire names the types (Texture, Channels, Geometry, Value) instead of their internal name, and suggests a solution.
- Guide: the Nodes and links page describes automatic conversions, refusals, highlighted ports, tooltips and binding with a wire.

## [0.12.0] - 2026-12-08

This version lets you place the 3D camera by moving through the scene, and replaces typing file paths with the file browser of your system.

### New features
- **Framing window**: place the camera of a 3D Render, a 3D Relief, a Lidar or a 3D Camera by moving through the scene. A gizmo at the top right of the view (axis ball, look, move, zoom, roll) is used with the mouse. In fly mode (a left click captures the cursor, Esc to leave; W A S D, Space and Shift to go up and down, Q / E to roll), movement starts slowly then speeds up, the mouse wheel sets the speed and Ctrl slows down. In orbit mode (middle click or Alt + left click, Shift to pan, mouse wheel to zoom), F centers back on the origin. A single Ctrl+Z undoes a whole gesture.
- **Viewpoints**: save the camera position under a name, then go back to it with an adjustable fade (0: instant).
- **3D Camera keyframes**: place the camera at several moments of the project to animate it. As long as no keyframe is set, navigating is only a preview.
- **3D Camera roll**: new `roll` channel to tilt the horizon, which can be modulated or animated like the other settings.
- **Ableton scenes**: the slots window lists the scenes (`.projekt` files) with a **Browse…** button for each one.
- **Projekt Link Master**: **Browse…** button to point to the Projekt executable, used by the **Launch Projekt** button.
- **System file browser**: every file or folder path has a **Browse…** button (fonts, recording folder, subtitle file, audio files, export output file). **File > Open**, **Save as** and importing a component use the file browser too. On Linux, xdg-desktop-portal or zenity is required; without one of them, you type the path by hand. A path inside the project folder stays relative.
- **Drop on a node**: a file dropped on a node that accepts it fills its file parameter, instead of creating a new node. A font dropped on a Text node is applied.

### Improvements
- **Fine adjustment**: hold Shift while dragging a number field to adjust it ten times more finely. A number that is not an integer shows at least three decimals.
- Guide: new **3D camera and framing** page; the Interface, Nodes and links, Text and shapes, Subtitles, Record and export, and Ableton Live with Projekt Link pages describe the **Browse…** button, dropping on a node and fine adjustment.

## [0.11.2] - 2026-12-08

### Fixes
- **Image** node: `.exr` files compressed with DWAA or DWAB can be read, including the environment HDRIs shipped with Blender.

## [0.11.1] - 2026-12-08

### Fixes
- **Leap Motion**: Projekt no longer closes as soon as a hand appears above the sensor. Tested on an original Leap Motion Controller with the Ultraleap 5.17 service on Linux (95 frames per second).
- **Hands and gestures** guide: udev rule to add when the Linux webcam driver claims the sensor at the same time as the Ultraleap service.

## [0.11.0] - 2026-12-08

This version opens Projekt to show control (cues, lights, gamepads, network), expands 3D, and adds nodes for channels, images and project structure. Each topic has its own page in the guide.

### Shows and control
- **Presets and cues**: store the settings of a set of nodes, recall them with a fade and chain them with **GO** (**View** menu, **Presets and cues**). The **Cues** node triggers them from a MIDI controller or a channel. A single undo goes back to the previous state.
- **Lights**: the **DMX Out** node drives spotlights and LEDs over Art-Net or sACN, and **Pixel Map** copies the colors of the image to LED bars or matrices.
- **Gamepad**: sticks, triggers and buttons usable as channels.
- **Network**: **WebSocket In** and **WebSocket Out** exchange values with a server, and **HTTP In** lets you control Projekt from a phone or a script.
- Assistant (MCP): it can create presets and play the cue list.

### 3D
- New **Spotlight** light type and **cast shadows** for directional lights and spotlights, to be enabled on the light.
- **Environment lighting**: a panoramic image (including `.hdr` and `.exr`) lights the scene, is reflected in it and can be used as the sky. Materials have a **Metalness** setting.
- **Domes and VR**: 3D Render can output a 360, fisheye or cubemap image, and the **360 Projection** node converts a video from one of these formats to another.

### Images
- **Screen Capture**: a live screen or window as an image (on Linux, with an X11 session; under Wayland, only XWayland applications).
- **Image Grid**: up to 16 images side by side.
- **Lens Distortion**: straighten a camera image or prepare the image for a projector.
- **Blob Tracking**: follow the bright areas of an image and turn them into channels.
- The **Image** node reads `.hdr` and `.exr` files.

### Channels
- New **Timer**, **Speed**, **Lag**, **Hold** and **Wave** nodes to count, accumulate, delay, hold and oscillate over time.
- New **Select Channels**, **Rename Channels** and **Channel Trail** nodes (history as an image, minimum, maximum and average).
- **Script** node: compute channels with a few lines of Rhai code.

### Project structure
- **Replicator**: up to 64 copies of a component, each with its own number, without duplicating them in the file.

## [0.10.0] - 2026-12-08

This version makes Projekt lighter on the processor, without changing the images it produces. The figures come from a real clip of about 130 nodes, on a laptop with an RTX 4070; they vary with the project and the machine.

### Performance
- Live rendering: the CPU time of each frame drops by about 30% on this clip with all previews animated, and by more than 80% on a test scene full of animation curves. The GPU time does not change.
- Projector and frozen previews: geometry nodes that do not move are no longer recomputed every frame, and the rotating preview of a geometry is only drawn if someone is looking at it. When only the outputs are computed, the processor works about 2.5 times less on this clip.
- Video: stutters caused by waiting for the video are gone in live mode, when opening, on cuts and when going backwards while the video is synced to the project clock or to the Ableton transport. If the new frame is not ready yet, the previous one stays on screen for a moment. Export still waits for the exact frame.
- Node editor: the interface costs one third to two thirds less depending on the zoom, especially on large projects.
- Node preview requested by an assistant (MCP): it no longer freezes the display while the image is being retrieved.

### Previews
- **Frozen** mode: only the outputs (projector, sharing) and pinned previews are computed. Output thumbnails no longer move unless they are pinned, moving or resizing a node no longer refreshes all thumbnails, and `get_errors` (MCP) no longer recomputes the whole project.
- A file modified on disk (image, 3D model, font, subtitles) is reloaded in less than half a second.

### New features
- Performance measurement: `projekt --bench <project>` measures the compute time of a project without a window, to compare two versions or two settings. The project is only read.

## [0.9.0] - 2026-12-08

### New features
- glTF models: **glTF Import** accepts `mesh_filter` (mesh or node names) and `material_filter` (material names) to keep only part of a file, for example the screen of a monitor. The filters accept several names separated by commas and `*` as a wildcard. The part you keep retains its UVs, texture, color and emitted light. The node info lists the available names.
- Shader Material: stable contract for textures, with `color_tex`, `emission_tex` and `displacement_tex` (empty if their input is not connected), `tex1` to `tex4`, and the `sample_tex(t, uv)` function. The `color`, `emission` and `displacement` inputs accept textures, and `tex1` to `tex4` accept additional images.
- 3D Render: more than 16 objects, with a new `object17`, `object18`... input as soon as the previous ones are taken.
- Instances: each copy can have its own position (`layout` on Points, with a geometry connected to `points`), its own time (`time_step`, `times` input) and its own value (`value`, `values` input). Point data can drive them (`point_value`, `point_time`). The shader material reads the copy number (`s.instance_index`), its time (`s.instance_time`) and its value (`s.instance_value`).
- Texture shader (`texture.shader`): 16 parameters `p1` to `p16`, 4 inputs (`a`, `b`, `c`, `d`), and the `c1` and `c2` colors bind to a channel component by component (R, G, B, A). Existing projects do not change.
- Mesh deformation (`geometry.deform`): **Wave** mode, radial (rings spreading from a center) or planar (sine along an axis). It sets the wavelength, phase, speed, amplitude, attenuation, a single ring (Pulse) and the direction of the displacement.
- Video (`texture.video`): reverse playback with a negative `speed`, **Ableton transport** mode (the video follows Live's playhead, with `offset_unit` in seconds or in bars), and a frame cache adjustable with `cache_mb` (256 MB by default) for fast back-and-forth.
- Channel math (`channels.math`): the `association` parameter chooses how the channels of `a` and `b` are paired: **By name** (default), **By position**, or **One channel of b for all**.
- Offline export and capture (`--export`, `--snapshot`): `--bpm` sets the tempo, `--link-slot` simulates the channels of a Projekt Link FX plugin (a stem or values typed by hand), `--warmup` replays the preceding seconds for particles, feedback and smoothing, and `--position` makes audio players start at the given time. These options are also in the `snapshot_at` MCP tool. See the "Record and export video" page of the guide.
- **Warning, rendering change**: `--snapshot` and `snapshot_at` now warm up stateful scenes (feedback, particles, smoothing...) for 4 s by default (at 30 frames per second, about 120 evaluations of the scene). An existing command on such a scene therefore gives a different image and takes longer, without any option being added. To get the old rendering back, add `--warmup 0` (or `warmup: 0` in `snapshot_at`).
- **Warning, rendering change**: `--snapshot-position`, `--export --position` and `snapshot_at` no longer assume a tempo of 120 BPM. They use the tempo written in the scene (audio player, clock, keyframes, pattern), otherwise 120. On a scene set to another tempo, a position in beats therefore falls at a different time than in 0.8.1. To get the old time back, pass `--bpm 120` (or `bpm: 120` in `snapshot_at`).
- MCP: `get_performance` reports the CPU cost of the frame (`cpu.evaluation_ms`, `cpu.frame_ms`) and of each node (`cpu.nodes`, with the average, the maximum and the number of recomputations).

### Fixes
- Materials: changing a texture no longer reevaluates the whole geometry.
- MCP: relative paths are no longer lost after `open_project`.
- Export with `--position`: an audio player with a speed other than 1 starts at the right place (its starting point takes its speed into account). The sound of such exports therefore differs from 0.8.1.

## [0.8.1] - 2026-12-07

### New features
- Performance: the `get_performance` MCP tool and the Performance panel show an **estimate of the graphics memory** in use (node outputs, video planes, 3D buffers, reserve), with the nodes that use the most.

### Fixes
- Graphics memory full: Projekt no longer closes. The affected node shows an error ("Not enough graphics memory") and the others keep being rendered.
- Switch: nodes connected only to its inactive inputs are no longer computed (a video that is not selected is no longer decoded or loaded into graphics memory). The chosen input appears on the very frame of the change, and the outgoing input is still computed during the fade.

## [0.8.0] - 2026-12-06

### New features
- Subtitles: **Subtitles** node (`texture.subtitles`) that reads a `.srt` or `.lrc` file (synced lyrics), displays the current line with the style of the Text node (case, fade in and fade out) and publishes event channels (`line`, `trigger`, `progress`, `age`, `active`, `count`) to trigger other nodes on each line. Playback follows the project time, the Ableton transport or a channel (audio player), with an offset. See the "Subtitles and synced lyrics" page of the guide.
- Subtitles: **line editor** opened from the inspector of the Subtitles node ("Edit lines" button) to retime lyrics by ear: a list with editable start, end and text, a timeline where you move blocks and drag their edges (snapping to beats, zoom), "Start here" and "End here" buttons at the playhead, end offset (±10 ms, ±100 ms) and global offset, **tap mode** to mark lines live during playback (T: start, Y: end), undo/redo (Ctrl+Z) and saving to the `.srt` or `.lrc` file with a `.bak` backup. New `subtitles` MCP tool to read and retime lines.

## [0.7.0] - 2026-12-06

### New features
- Point clouds: **Import Point Cloud** (PLY, XYZ/PTS/TXT/CSV, LAS/LAZ), textured **Import OBJ** (Meshroom exports), **Mesh to Points**, **Decimate Points**, **Crop Points** (box, sphere, cylinder, plane, soft edge), **Point Color** (solid, gradient by height, distance or axis, projected texture), **Point Noise**, **Scatter Points** and **Lidar Sweep**.
- Gaussian splats: **Import Gaussian Splats** (.ply, .splat, .spz) with automatic up axis detection and normalized size, sorted splat rendering in **3D Render**, preview of the cloud in the node.
- Deformations on the GPU: Point Noise, Scatter Points and Point Color are applied during rendering, to points as well as splats, without recomputing the cloud every frame. An animated cloud of one million points stays smooth.
- Hands: **Leap Motion** (Ultraleap) and camera-based **Hand Tracking** (local AI), with shared channels (positions, openness, pinch, gestures) and a skeleton you can display. A demo mode works without a sensor.
- MIDI: **MIDI Out** node (virtual port or existing port) to drive software or an instrument from Projekt channels.
- Ableton: **Ableton Control** node and Projekt Link Control plugin, to drive Live parameters from Projekt (MIDI Map mapping, adjustable rate and dead zone).
- Image: **CRT Screen** node (curvature, scanlines, mask, rounded corners).

### Changes
- Examples: only the `demo.projekt` project is shipped. The other examples are removed.

### Fixes
- Points: no more crashes on very large clouds (rendering keeps one point out of N beyond the limit of the graphics card), and rendering and previews of animated clouds are about 3 times faster.

## [0.6.1] - 2026-12-03

Bug fix release.

### Fixes
- Node header: the colored banner stays inside the node frame, and a title that is too long ends with "…" instead of widening the header.
- Code icon of Shader and GLSL nodes: the size of the title, aligned with its line and readable, without making the header bigger.
- Node size: the preview is no longer squashed when the chosen height leaves little room (many modulations): the node grows taller instead.

## [0.6.0] - 2026-12-03

### Improvements
- Recent projects: the File > Open recent project menu lists the last 10 projects opened or saved. The red cross that appears when you hover a line removes it from the list (the file stays where it is), "Clear list" empties it, and the welcome screen offers the same list. A file that cannot be found is grayed out.
- Code editor of Shader and GLSL nodes: syntax highlighting, line numbers, compile errors underlined live (mark in the margin, message on hover and clickable list), completion with Ctrl+Space (keywords, types, functions, node variables), comments with Ctrl+/, search with Ctrl+F, indentation and matching brackets.
- Rectangle selection: holding the right mouse button on the background draws a rectangle, and the nodes it touches (even partly) are selected on release. Shift adds to the selection, Ctrl removes from it.
- Tab or Shift+A opens the node search. Its last lines offer paste, select all, arrange, frame all, note and frame, like the Edit and View menus (frame all).
- Node size: a handle at the bottom right corner resizes the node body (one drag = one undo step), a double-click restores the automatic size.
- Code window: WGSL Shader, GLSL and geometry material nodes open their code in a window, through the code icon in their header. Docked to the editing area (about 60% of its size, movable by its title bar, resizable, size and position kept during the session), it can be detached into a separate window, to put on another screen, and docked again. Several nodes can have their window open, and keys typed in the code do not trigger graph shortcuts.
- Icons: buttons use the Phosphor icon set (MIT license, see `THIRD_PARTY.md`) instead of characters.

### Changes
- The right panel no longer shows the code editor of code nodes: it keeps the "Open code editor" button and the compile status.
- Right-clicking the editor background no longer opens a menu: it is used for rectangle selection. The actions of the old menu are in the node search (Tab, Shift+A) and in the Edit menu.

### Fixes
- Margins: menu entries (menu bar and context menus) and the text of input fields no longer stick to the edges.
- Wires: a wire deleted while dragging a pin with a modifier key no longer comes back at the end of the gesture.
- Wires: a wire picked up and plugged into an input that is already connected now replaces the old link, and a wire dropped back on its own input is no longer deleted.
- Previews: each thumbnail is computed at the size of its node, an enlarged node no longer makes all the others bigger.
- Code editor: fewer computations repeated every frame on large shaders, and a long line scrolls inside the editor instead of widening the panel.
- Node size: the whole frame follows the requested size (the header no longer keeps the largest width reached) and the handle follows the mouse at any zoom level.

## [0.5.2] - 2026-12-02

### Improvements
- Node search: it also finds keywords. Typing "export", "enregistrer" or "mp4" suggests "Video File Output"; "projecteur", "obs" or "partage" suggest the other outputs.

### Fixes
- An empty text file with a wrong name is removed from the catalog.

## [0.5.1] - 2026-12-02

Bug fix release.

### Fixes
- Video export: on Linux, the only HEVC encoder of the bundled ffmpeg (libkvazaar) only encodes sizes that are multiples of 8. It is now rejected with a clear message ("the size must be a multiple of 8") instead of an obscure error.
- Deus Ex Solaris examples: the skull hidden in the plasma is removed.

### Documentation
- Top bar always visible while scrolling (search one click away), narrower "On this page" column.
- New illustrations taken from BEYOND MATTER.

## [0.5.0] - 2026-12-02

The P2 nodes release: advanced image, channels, 3D, camera, video sharing and video export.

### Fixes
- Audio: an xrun (buffer overrun, frequent with WASAPI loopback) no longer closes the stream or reopens it every 2 s; only fatal errors do. Same rule for the audio player output.

### Additions
- Image: `texture.tile` (tiles), `texture.remap` (deformation by map), `texture.channel_mix`, `texture.math`, `texture.luma_blur` (blur by luminance), `texture.convolve` and `texture.optical_flow` (optical flow, with preview and motion channels).
- Channels: `channels.pattern`, `channels.keyframes`, `channels.to_texture`, `channels.spring`, `channels.delay`, `channels.limit`, `channels.switch`, `channels.merge`, `channels.fan`, `channels.keyboard` and `channels.mouse`.
- 3D: `geometry.line`, `geometry.circle`, `geometry.sweep`, `geometry.extrude`, `geometry.text` (3D text) and `geometry.shader_material`; Wireframe and Points render modes of the material; `depth` output of `texture.render3d` and `texture.ssao` (ambient occlusion).
- Camera and HDMI capture cards: `texture.camera` (V4L2 on Linux, Media Foundation on Windows).
- Video sharing: `output.ndi` and `texture.ndi`, `output.spout` and `texture.spout` (Windows), `output.v4l2loopback` (virtual webcam on Linux).
- Video: `output.file` (live recording) and offline frame by frame export (`projekt --export`, File > Export video... menu), with the sound of the audio player and the available hardware and software codecs (`projekt --codecs`).
- Example `examples/v3/p2-showcase.projekt` (3D wireframe text, SSAO, tiles, convolution, keyframes synced to an audio player, optical flow) and its capture.
- Documentation: six new guide pages (Advanced image, Advanced channels, 3D: shapes, text and materials, Camera and HDMI card, Video sharing, Record and export video), node catalog regenerated, `projekt-vj` skill updated, MCP test of all the new nodes.
- Rotating `projekt.log` log (5 files of 2 MB) in the configuration folder, level set with `PROJEKT_LOG`, without sensitive data; detailed audio diagnostics (hosts, devices, formats, xruns, long silence in loopback with an explanation of the ASIO case).
- Help menu: "Open log" and "Copy audio diagnostics".
- MCP: `describe_node` on an `audio.analysis` or an `audio.player` lists the sources with the exact value of `device`.
- Audio analysis in Ableton: the Projekt Link FX plugin analyzes the sound of its track (same code as the local analysis, new `projekt-dsp` crate) and sends it with the new `/projekt/analysis` message (Projekt Link contract version 4, backward compatible; "Audio analysis" parameter, on by default). The `audio.analysis` node gains the "Ableton (Projekt Link)" source (`source` = 2, `slot` parameter), offered in "Sound to analyze" and by the silence alert when Ableton is connected: the solution when Ableton plays through an ASIO driver. Reinstall the plugin (Projekt Link checkbox of the Windows installer).

## [0.4.0] - 2026-12-01

**Breaking release**: the code and all the contracts of Projekt switch to English. Interface texts and documentation stay in French.

### Breaking changes
- Technical names in English: node types (`texture.flou` becomes `texture.blur`, `audio.lecteur` becomes `audio.player`, `sortie.ecran` becomes `output.screen`...), parameters, ports (`entree` and `sortie` become `input` and `output`), channels (`basses`, `mediums`, `aigus` become `bass`, `mids`, `treble`), port types (`Canaux`, `Geometrie`, `Valeur` become `Channels`, `Geometry`, `Value`) and JSON fields of `.projekt` files.
- MCP server: tools, `apply_commands` operations, fields and responses renamed (`get_canaux` becomes `get_channels`, `ajouter_noeud` becomes `add_node`, `relier` becomes `connect`, `noeud`, `de` and `vers` become `node`, `from` and `to`). The `projekt-vj` skill and the Claude folder of the Windows package are updated: reinstall them.
- Command line and environment: `--sans-mcp`, `--sans-mise-a-jour` and `--catalogue-json` become `--no-mcp`, `--no-update` and `--catalog-json`; `PROJEKT_SANS_GPU`, `PROJEKT_EXEMPLES`, `PROJEKT_MISE_A_JOUR`... become `PROJEKT_NO_GPU`, `PROJEKT_EXAMPLES`, `PROJEKT_UPDATE`...; `PROJEKT_MCP=non` becomes `PROJEKT_MCP=no`.
- Shaders: `echantillon` becomes `sample_texture`, `u.globales` becomes `u.globals`, the `materiau` function (material of `geometry.material` and `texture.render3d`) becomes `material`, and `effet` (old default code of `texture.shader`) becomes `effect`.
- Data values: the device of `audio.analysis` is named `system output` (instead of `sortie système`) and `output: <name>` (instead of `sortie : <nom>`) in files; the interface still shows the labels in French.
- No more compatibility with the old format: version 0.3 files are refused with a message that explains how to convert them.

### Migration
- Old projects (`.projekt` and `.projekt-comp`) are converted once with `python3 scripts/migrate-projekt.py --in-place file.projekt` (`--check` option to simulate, `--rename-shader-api` for shader code). The content (node names, texts, shaders) is not touched; only the audio device names listed above are converted. See the "Migrate an old project" page of the documentation.
- The shipped example projects are already converted.

### New features
- Interface translation table (`projekt-i18n`): all displayed texts are in a French catalog, the code only contains English keys.
- Documentation, `projekt-vj` skill and Windows package updated with the new names.
- 17 new nodes coming from TouchDesigner:
  - Image: `texture.bloom` (glow), `texture.hsv` (hue and saturation), `texture.mirror` (symmetries and kaleidoscope), `texture.text` (text with outline and shadow), `texture.shape` (circle, rectangle, polygon, star, ring), `texture.switch` (switch between eight textures with a fade), `texture.time_cache` (time cache, delay and slit-scan).
  - Projection and analysis: `texture.corner_pin` (4-point corner pin), `texture.to_channels` (texture to channels).
  - Channels: `channels.envelope` (ADSR), `channels.counter` (counter), `channels.logic` (logic), `channels.beat` (tempo without Ableton), `channels.midi_in` (MIDI controllers), `channels.osc_in` and `channels.osc_out` (OSC).
  - Geometry: `geometry.deform` (noise, twist, bend).
- New `p1-showcase.projekt` example and guide pages: Light and glow, Text and shapes, Time and switching, Projection, Logic and tempo, MIDI controllers and OSC. The node reference of the site is regenerated.

## [0.3.1] - 2026-12-01

First version published on https://projekt.jibaymcs.fr.

### New features
- Automatic updates: Projekt checks at startup whether there is a new version (can be turned off
  in the Help menu), downloads it, checks its hash and signature, replaces its files and restarts
  on the same project. "Check for updates" in the Help menu, and `--version`.
- Online documentation: getting started, music and Ableton, Claude and MCP, node reference
  generated from the application, one documentation per version.
- `projekt --catalogue-json`: catalog of all node types as JSON.
- Releases built and signed by the CI: Windows (with the Claude folder and Projekt Link) and
  Linux (`projekt.sh` launcher, LGPL ffmpeg included).

## [0.3.0] - 2026-11-29

First published state of v3 (complete rewrite in native Rust).

### New features
- Audio: capture the sound played to any output, including an external sound card.
- Audio analysis: `audio.analyse` accepts a File source (playback, loop, mute), without Ableton.
- Interface: clearly choose what you are listening to (system output, device or file).
- MCP server built into the application: reading Channels, capturing any node, safe undo,
  saving, new tools.
- Windows package (cross-compiled from Linux, LGPL ffmpeg as separate DLLs), Claude Desktop
  guide, PowerShell installer for the MCP and `projekt-vj` skill.
- Nodes: 3D scene (rendering, materials, lights, camera), 3D geometries (primitives,
  instances, glTF), GPU particles, displacement, relief and lidar, keying, edges, colors,
  datamoshing, video playback (UHD, 10-bit, ProRes, motion vectors).
- Real GPU cost, total and per node; effects independent of the frame rate, and a frame rate limit.
- Interface redesign: sharp and smooth zoom, editor at 60 fps, new node design, automatic
  arrangement, preview modes and animation pause.
- Examples: 3D solar system with an audio player, Deus Ex Solaris (including a version driven
  live by Ableton through Projekt Link).

### Fixes
- Review: external sound card and file source.
- Review: GPU performance, sharpness and smoothness of the editor, MCP fixes.

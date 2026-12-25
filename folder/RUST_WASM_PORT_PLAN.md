# PortedOpenRails — Rust + WebAssembly restart plan

**Repository:** `geofss/PortedOpenRails`  
**Implementation branch:** `main` only  
**Target:** A real browser port of Open Rails  
**Implementation:** Rust compiled to WebAssembly  
**Native reference:** [openrails/openrails](https://github.com/openrails/openrails)  
**Native source revision inspected:** `72d111cf6250a8554400f5bfe8339345d4979fd5`  
**Date of audit:** 2026-12-20

## 1. Non-negotiable architecture

- Rust owns the application, simulator, parsers, route/content system, simulation state, renderer, input/control state, and UI behaviour.
- Compile Rust to `wasm32-unknown-unknown` (or another justified browser WASM target).
- No .NET, C#, Blazor, or JavaScript application layer.
- No JavaScript/TypeScript simulator, route parser, renderer, physics, signalling, or application state.
- A tiny browser bootstrap/interop boundary is acceptable only for browser APIs that cannot reasonably be called directly from Rust. It must contain no simulator logic.
- HTML/CSS are presentation assets; Rust/WASM owns interactive state and control behaviour.
- No prototypes, fake route data, fake trains, placeholder geometry, scripted train movement, or incomplete systems marked complete.
- Do not create branches. Commit only to the existing `main`.

## 2. Verified repository baseline

At audit time:
- Default branch: `main`.
- Current main commit: `a64e6280e630e5c212dae26fe1820cb212aa6960`.
- Main tree contains exactly `README.md` and `Important_Work.txt`.
- No Cargo workspace, Rust source, WebAssembly application, browser test, or workflow file is present on main.
- Branch search currently returns only `main`.
- The repository is public and writable by the connected GitHub identity.
- The Demo Model 1 release `demorouteassets` remains available. Asset: `DemoModel1.zip`, 272,422,379 bytes; SHA-256: `5e4a64e1cd44e23ee7833230348b6b76c43fc555060b152f6c6547e832a5189b`.
- Release attribution states: `Demo Model 1 © Making Tracks Ltd. Used and distributed with permission from the Open Rails Management Team.`
- Current main has no CI status checks reported.
- Pages configuration could not be confirmed through the available repository connection. Do not assume deployment is disabled.

The README on main previously claimed the app used .NET 10 Blazor WebAssembly. That statement is obsolete and is replaced by the Rust/WASM-only direction.

## 3. Native source mapping

The following original Open Rails files were fetched from the upstream repository at the inspected revision. Their SHA values are recorded to make the reference snapshot reproducible.

| Native subsystem | Native reference path | Source blob SHA |
|---|---|---|
| STF parser | `Source/Orts.Parsers.Msts/STFReader.cs` | `db5a97745e692b29e8fa28594b22a199093fdd15` |
| Track database | `Source/Orts.Formats.Msts/TrackDatabaseFile.cs` | `5ab0d0216fcff996c9eccbda9497c4e66d91832c` |
| Terrain format | `Source/Orts.Formats.Msts/TerrainFile.cs` | `e2baead1d5f7ce98efb0f64620b1302f70fa6e35` |
| World tile format | `Source/Orts.Formats.Msts/WorldFile.cs` | `feeaa93b340cf456acded785f2969089c6043b09` |
| Shape format | `Source/Orts.Formats.Msts/ShapeFile.cs` | `bc66996e9df6fcf98ea664449320d412a0742692` |
| Activity format | `Source/Orts.Formats.Msts/ActivityFile.cs` | `4605e184a90d394e6eb0641732224cf09a93fbeb` |
| Simulation lifecycle | `Source/Orts.Simulation/Simulation/Simulator.cs` | `1691984bbc357005733c9dea1fe25063e612c344` |
| Locomotive behaviour | `Source/Orts.Simulation/Simulation/RollingStocks/MSTSLocomotive.cs` | `c684e80c0b911bc3c343feacb569abd8cbc2c0b8` |
| Wagon/train-car behaviour | `Source/Orts.Simulation/Simulation/RollingStocks/MSTSWagon.cs` | `38713f2ccd97800cf6008c333f8220b2f81bd6d4` |
| Signals/interlocking | `Source/Orts.Simulation/Simulation/Signalling/SignalObject.cs` | `d86967be16353c1865fad27c32dc4af367094f4c` |
| Scenery rendering | `Source/RunActivity/Viewer3D/Scenery.cs` | `818979d7b636e7850e13df3e812f7c15bd6d5393` |
| Train rendering | `Source/RunActivity/Viewer3D/Trains.cs` | `0d969591982a640ee4310c76d78540374f0b7668` |
| Architecture overview | `Docs/Architecture.md` | `2e1045b409de2a5f959daccdf39ee94071410d63` |

These files are a starting source map, not the complete native dependency graph. Each file imports other native classes, parsers, math, shared types, and data models. Before porting a subsystem, recursively inspect its dependencies and relevant tests. The source revision and blob SHAs must be refreshed if upstream changes.

## 4. Rust workspace boundaries to derive

Do not create empty placeholder crates. Derive crate boundaries from the native dependency graph and keep each crate independently testable. Expected responsibility areas include:

1. Common numeric types, units, coordinate conventions, errors, diagnostics.
2. MSTS/Open Rails text and binary format parsing.
3. Route package access, virtual paths, archive validation, persistent browser storage.
4. Route configuration, nested STF includes, dependency resolution, track database and path topology.
5. Terrain, WORLD scenery, shapes, materials and texture asset decoding.
6. Rolling stock definitions, consist assembly, cab data and animation state.
7. Simulation clock, session lifecycle, train physics and controls.
8. Signals, circuits, interlocking, junction reservations and dispatching.
9. Activities, Explore, timetables, AI services and events.
10. Rendering scene graph, camera, materials, GPU resources and render loop.
11. Browser platform adapter, input, audio, persistence and lifecycle.
12. UI state and accessible monochrome presentation.

These are responsibilities, not an instruction to create twelve empty crates. Choose the actual workspace layout after the native dependency and cycle audit.

## 5. Porting rules

For every native class/function being ported, record:
- Upstream path and source revision.
- Native class/function and its callers.
- Native dependencies and shared data types.
- Units, coordinate conventions, ordering, precision and numerical semantics.
- Rust module and public API.
- Browser-specific adaptation and why it is necessary.
- Unit tests and native-reference test cases.
- Real Demo Model 1 validation evidence.
- Known unsupported behaviour and its status.

Use typed errors and diagnostics. Do not silently replace missing route assets or malformed data with fake content. Recover only where native Open Rails behaviour does so or where the browser environment requires a documented equivalent.

## 6. Dependency order

1. Confirm source revision, licence obligations, source map and reproducible Rust/WASM toolchain.
2. Define shared types, units, coordinate systems, diagnostics and deterministic test fixtures from native semantics.
3. Port STF parsing and required binary primitives.
4. Port route package indexing, virtual paths, nested includes and persistent storage.
5. Port route configuration, track database, paths and topology.
6. Port terrain, WORLD, shape, texture and material formats.
7. Port rolling stock, consist construction and train placement.
8. Port simulation lifecycle and physics.
9. Port signalling, interlocking, reservations and dispatching.
10. Port activities, Explore, timetable and AI.
11. Integrate the Rust renderer with real route/train data.
12. Port cameras, controls, UI state, audio and environment.
13. Add browser compatibility, performance, lifecycle, recovery and end-to-end tests.
14. Complete real Demo Model 1 acceptance before any release.

The exact order between renderer and parsers may be adjusted only when dependency evidence supports it. No visual prototype is an acceptable substitute for route-backed rendering.

## 7. Build and test contract

The build must:
- Use stable Rust with a committed toolchain policy.
- Compile native host tests and the browser WASM target.
- Run formatter and lints with warnings treated according to an explicit policy.
- Test parsers with valid, malformed, boundary and large real-format fixtures.
- Run browser tests against the actual WASM build.
- Stage Demo Model 1 from the preserved release asset and verify its recorded SHA-256 before use.
- Import and index the route, discover real activities/consists, start a real session, render route-derived terrain/track/scenery and actual rolling stock, and exercise physics-driven controls.
- Capture logs, stage timings, diagnostics, screenshots and test artifacts.
- Fail the workflow when required acceptance stages are skipped.

Do not require .NET or Blazor. JavaScript/Node must not be an application build dependency; if a browser automation harness needs Node, isolate it as test infrastructure only.

## 8. Confirmed historical CI failure

Old run #3631 (run ID `50599244739`) checked out the deleted/old branch `rebuild/monochrome-rust-wasm`, then failed at the .NET toolchain setup. The exact log says:

`ln: failed to create symbolic link '.../.tools/dotnet/dotnet': No such file or directory`

The workflow did not create the parent directory `.tools/dotnet` before creating the symlink. The build, route staging and Chromium smoke test were skipped. This root cause is confirmed for that historical run. Do not repair the obsolete .NET workflow as the new solution; replace it with a Rust/WASM pipeline after the Rust build exists.

## 9. Licensing and route attribution

The original Open Rails repository declares GPL-3.0. Ported or adapted Open Rails code must retain required copyright and licence notices and comply with GPL-3.0 distribution requirements. Review every dependency and asset separately.

Demo Model 1 is a separately permissioned route. Preserve the release attribution and Making Tracks Ltd. copyright acknowledgement. Do not conflate route permission with the simulator source licence.

## 10. First implementation gate

Before writing application code:
- Complete the transitive native dependency map for the first subsystem.
- Confirm the current Rust compiler, Cargo, WASM target and browser toolchain versions.
- Choose the first vertical slice based on real dependencies and tests, not visual convenience.
- Define exact expected native behaviour and test vectors.
- Confirm that no active process or collaborator is editing the same files.

The first port should be a real foundational subsystem with meaningful native-format tests, not an empty workspace, mock parser, fake route, or renderer demo.

## 11. Acceptance ledger

Track every workstream using only:
- NOT STARTED
- IN PROGRESS
- BLOCKED
- VERIFIED COMPLETE

A system becomes VERIFIED COMPLETE only after implementation, integration, unit tests, browser tests and relevant Demo Model 1 validation all pass with evidence. Do not report completion percentages as a substitute.


## 12. Current Rust implementation milestones — IN PROGRESS

Nine Rust crates now form the parser, route package, topology, shape, terrain and world-tile foundations. All nine remain IN PROGRESS. The implementation has not yet been validated against the authorized Demo Model 1 package end-to-end; browser rendering, simulation and UI integration remain outstanding.

### 12.1 STF token stream, typed readers and tree — IN PROGRESS

Crate: `crates/openrails-stf`

Implemented:
- Tokenization with source locations, stable EOF, quoted strings, concatenation, escapes and parenthesis tokens.
- Comment, skip-block and nested include preprocessing.
- Include-cycle detection and bounded include depth.
- Typed integer, unsigned, hexadecimal, float, double and boolean readers.
- Native unit families and suffix conversion, including rates, areas, volumes, forces, power, pressure, temperature, energy and angles.
- Scalar, vector2/vector3/vector4, hexadecimal and packed-color block readers.
- Peek, one-token step-back, end-of-block, ParseFile and ParseBlock dispatch.
- Schema-neutral nested STF tree that preserves unknown blocks and scalar order.
- SIMIS text document header splitting and route-root-safe include handling.

Remaining:
- Differential compatibility checks against native STFReader across real route files and edge-case fixtures.
- Any native parser behaviours not yet covered by the current fixture suite.

### 12.2 Route virtual filesystem and ZIP package importer — IN PROGRESS

Crate: `crates/openrails-routefs`

Implemented:
- Case-insensitive route-relative path index with original path preservation.
- Duplicate case-collision rejection, file count and indexed byte accounting.
- Safe path normalization; absolute, drive-prefixed, NUL-containing and root-escaping paths are rejected.
- UTF-8, UTF-8 BOM, UTF-16LE BOM and UTF-16BE BOM text decoding.
- STF document loading and nested include resolution through the route index.
- SBR, TrackDB, TSECTION, track-geometry, shape, terrain and world-tile loading through the shared route index.
- ZIP central-directory importer for stored and DEFLATE entries.
- CRC-32 verification, local/central header consistency checks and bounded decompression.
- Rejects encrypted entries, symlinks, ZIP64, unsupported compression methods, unsafe paths and legacy non-UTF-8 filenames.
- Limits archive import to 2 GiB total uncompressed data, 512 MiB per entry and 100,000 directory entries.
- Terrain tile loading follows native Open Rails sidecar naming: required `_y.raw` height buffer and optional `_f.raw` vertex-flag buffer, alongside the `.t` file.
- World tile loading accepts explicit tile coordinates and parses from shared indexed buffers.

Remaining:
- ZIP64 and legacy code-page filename support if required by target route packages.
- Streaming extraction and cancellation for large packages.
- OPFS persistence, storage quotas, browser recovery and retry diagnostics.
- Full route dependency indexing and real Demo Model 1 package validation.

### 12.3 SIMISA structured binary reader — IN PROGRESS

Crate: `crates/openrails-sbr`

Implemented from the native Open Rails `SBR.cs` structure:
- ASCII and UTF-16 SIMISA header/subheader parsing.
- Text versus binary content classification.
- World-file token offset handling.
- Bounded binary block records with token IDs, flags, labels and nested readers.
- Little-endian integer, unsigned, flags, float, string and Vector3 readers.
- Record-boundary validation and trailing-byte accounting.
- Shared Arc-backed route data.
- Pure Rust DEFLATE decompression for compressed `SIMISA@F` files with ASCII and UTF-16 headers.

Remaining:
- Differential comparison against native Open Rails SBR fixtures.
- Real compressed and uncompressed Demo Model 1 files.
- Malformed, oversized and adversarial binary-file fixtures.

### 12.4 Track database — IN PROGRESS

Crate: `crates/openrails-trackdb`

Implemented:
- One-based TrackNode table with index/order validation.
- End, vector and junction node records.
- World-file UiD records and junction lookup by tile/world UID.
- Track pins, directions and link validation diagnostics.
- TrackVectorSection records and TrackItemRefs.
- Common TrackItem ID, RData, PData and SData fields.
- Typed item categories with derived item-specific blocks retained for subsequent native-field ports.

Remaining:
- Full typed parsing of every derived signal, platform, siding, speed-post, pickup and sound-region field.
- Differential tests against native TDB fixtures and real Demo Model 1 TDB files.

### 12.5 Global and route TSECTION data — IN PROGRESS

Crate: `crates/openrails-tsection`

Implemented:
- Global TrackSections and TrackShapes.
- Straight section sizes and curved section radius/angle data.
- Route-specific straight and curved section conversion.
- TrackShape path indices, offsets, clearance distance and shape flags.
- Route dynamic TrackPath expansion data.
- Route sections override global definitions with diagnostics for duplicates.

Remaining:
- Differential tests against native TSECTION fixtures.
- Validation of all referenced section/shape IDs in real Demo Model 1 files.

### 12.6 Track topology and section geometry resolution — IN PROGRESS

Crate: `crates/openrails-trackgeometry`

Implemented:
- Resolve TrackVectorSection IDs to static TSECTION records or route dynamic paths.
- Expand dynamic paths into their static section chains.
- Compute straight lengths and curved arc lengths.
- Resolve junction TrackShape paths and their section chains.
- Build directed graph edges from TrackNode pins.
- Emit diagnostics for missing sections, shapes and linked nodes.
- RouteFileIndex can load TDB + global TSECTION + optional route TSECTION and return the resolved geometry data.

This is route topology and section-metric resolution, not yet 3D mesh generation.

### 12.7 MSTS binary shape parser — IN PROGRESS

Crate: `crates/openrails-shape`

Implemented:
- SIMISA binary shape-file opening from shared route buffers.
- Shape header flags, bounding spheres, shader names and texture-filter names.
- Points, UV points, normals, matrices and image names.
- Textures, vertex colors and light-material records.
- Vertex-state and primitive-state records, including texture indices and shader references.
- LOD controls, distance levels and matrix hierarchy.
- Sub-object vertex arrays, vertex sets and indexed triangle lists.
- Reference diagnostics for matrices, materials, shaders, textures, vertex states, points, normals, UVs and triangle indices.
- RouteFileIndex shape-file loading.

Remaining:
- Full light-model UV operation records, sort vectors, animations and other optional shape metadata.
- Complete sub-object geometry-node mapping and native validation parity.
- Real Demo Model 1 `.s` fixture validation.
- Material assembly, mesh transformation and GPU-ready mesh generation.

### 12.8 MSTS terrain tile and sample parser — IN PROGRESS

Crate: `crates/openrails-terrain`

Implemented:
- Terrain root metadata, sample count, rotation, floor, scale, sample size and named Y/E/N buffers.
- Terrain shaders, texture slots and UV calculation records.
- Terrain patch sets, patch counts, patch metadata, water flags and draw-enable flags.
- Little-endian elevation-grid and vertex-hidden flag-grid readers.
- Tile-name generation and tile-coordinate snapping.
- Raw height sample conversion to world elevation using native `raw * resolution + floor` semantics.
- Missing F-buffer behaviour defaults vertices to visible, matching Open Rails.
- RouteFileIndex terrain tile loading from `.t`, required `_y.raw` and optional `_f.raw` sibling files.

Remaining:
- N-buffer and other terrain sample sidecar semantics.
- Real Demo Model 1 terrain fixture validation.
- Patch LOD selection, terrain normals, texture/material assembly and terrain mesh generation.

### 12.9 MSTS world tile and scenery placement parser — IN PROGRESS

Crate: `crates/openrails-world`

Implemented:
- World-file binary token-offset handling for `JINX0w` files.
- World tile coordinates supplied by the route caller.
- Watermark/detail-level changes.
- Common object placement fields: UiD, FileName, Position, QDirection, Matrix3x3, VDbId and StaticFlags.
- Common object categories: Static, Collision, Track, Forest, Signal, SpeedPost, LevelCrossing, Platform, Siding, CarSpawner, DynamicTrack, Transfer, Gantry, Pickup and Hazard.
- Unsupported object-specific fields are retained as diagnostics while the common placement record is loaded.
- Bounded world block/object counts and per-tile warnings.
- RouteFileIndex world-tile loading from shared route buffers.

Remaining:
- Native specialized payloads for signals, track objects, forests, platforms, level crossings, dynamic track and other world objects.
- Full world-file object ordering and detail-level semantics verified against real route fixtures.
- Resolving model filenames to route/global shape assets and loading their dependencies.
- Real Demo Model 1 world-tile validation and scenery instantiation.

### 12.10 MSTS rolling-stock definitions — IN PROGRESS

Crate: `crates/openrails-rollingstock`

Implemented from native `WagonFile.cs` and `EngineFile.cs` field definitions:
- Wagon/locomotive kind detection and STF-root validation.
- Wagon name/type, mass, dimensions, centre of gravity and inertia tensor.
- Wheel count, axle count and wheel radius.
- Brake system and equipment type, maximum brake force and handbrake force.
- Native coupling spring break-strength selection, preferring ORTSBreak over Break.
- Engine type, maximum power, tractive force, continuous force, dynamic brake force and maximum speed.
- Engine transmission efficiency clamped to the native 0.001–1.0 range.
- Drive axle and wheel counts, fuel capacity, RPM, description and cab-view reference.
- Bogie shape/pivot records and diagnostics for missing or incomplete data.
- RouteFileIndex `.eng`/`.wag` loading using the shared STF include resolver.

Remaining:
- Differential validation against real `.eng` and `.wag` files.
- Complete native locomotive subsystem parameters and all optional wagon/engine tokens.
- Full shape, cab, sound, freight-animation and dependency resolution.
- Native defaults and edge-case semantics verified field by field.

### 12.11 Train consist definitions — IN PROGRESS

Crate: `crates/openrails-consist`

Implemented from native `ConsistFile.cs` and `ActivityFile.cs` Train_Config/TrainCfg/Wagon structures:
- `Train` and `TrainCfg` root validation.
- Consist name, serial, max velocity, next wagon UID, durability and TCS parameter filename.
- Ordered Engine, Wagon and ORTSEOT vehicle entries.
- Vehicle UiD, EngineData/WagonData/EOTData name and folder references.
- Flip flags and repeated LoadData entries (name, folder, position and state).
- Duplicate/missing UiD and incomplete vehicle-reference diagnostics.
- Native TrainCfg defaults for serial, next UID and durability.
- RouteFileIndex `.con` loading through the shared STF include resolver.

Remaining:
- Native duplicate-check options and every optional consist token.
- Resolve consist vehicle references to actual rolling-stock definitions and shape assets.
- Validate consist ordering, orientation and loading against real route trainsets.

### 12.12 Service and traffic definitions — IN PROGRESS

Crate: `crates/openrails-service`

Implemented from native `ServiceFile.cs` and `TrafficFile.cs`:
- Service serial, name, train-config and path references.
- Maximum wheel acceleration and efficiency.
- Timetable initial speed.
- Traffic definition name and serial.
- Ordered traffic service entries, start times and repeated stop/platform records.
- Arrival/departure times, skip counts, distance-down-path and platform-start IDs.
- RouteFileIndex `.srv` and `.trf` loading through the shared STF include resolver.

Remaining:
- Exact `UNITS.Any` suffix semantics and all native defaults.
- Service-to-consist/path resolution and timetable execution.
- Real route service/traffic fixture validation and activity integration.

### 12.13 Activity metadata and player-service parsing — IN PROGRESS

Crate: `crates/openrails-activity`

Implemented from native `ActivityFile.cs` structures:
- `Tr_Activity`, serial and required `Tr_Activity_Header` parsing.
- Route ID, activity name, description, briefing and completion/type/mode values.
- Start time, season, weather, path ID, starting speed, duration and difficulty.
- Animal, worker and fuel percentage fields with native header defaults.
- Load-station population file reference.
- Activity-file next-service and next-activity-object identifiers.
- Player service definition and player traffic schedule parsing.
- Ordered arrival/departure, skip count, distance and platform-start records.
- Presence diagnostics for activity objects/events and the referenced traffic definition.
- RouteFileIndex `.act` loading through the shared STF include resolver.

Remaining:
- Full activity event category/action/time/location parsing and trigger execution.
- Activity object instantiation, failed signals, restricted speed zones and ORTS extension data.
- Activity-to-service, consist, path, traffic and route asset resolution.
- Real Demo Model 1 activity validation and end-to-end activity-mode execution.

### 12.14 Verified CI evidence

Latest verified workflow run: [51734795409](https://github.com/geofss/PortedOpenRails/actions/runs/51734795409), commit `c13d5d6bc3129371f601d097c1e47b655e7679dc`.

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --all-targets --locked`: passed, **113 tests** across all 13 crates.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- `cargo check --workspace --target wasm32-unknown-unknown --locked`: passed for all 13 crates.

The 113 tests cover STF (32), route filesystem (23), SBR (10), rolling stock (4), consist (4), service/traffic (3), activity (4), shape (6), terrain (8), TrackDB (6), TSECTION (5), track geometry (5), and world tiles (3).

These checks verify compilation, static analysis and synthetic/unit fixture behaviour. They do **not** establish successful loading of Demo Model 1, browser rendering, physics, signalling, full activity execution, multiplayer or overall project completion.

### 12.15 Consist and service dependency resolution — IN PROGRESS

The route-file index now has explicit dependency-resolution operations:

- `resolve_consist` reads a consist, resolves EngineData/WagonData references using the conventional `TRAINS/TRAINSET/{folder}/{name}.eng|wag` layout, parses the matching rolling-stock definitions and checks the main and bogie shape references.
- Missing vehicle definitions, missing folders/names, kind mismatches and unsupported EOT resolution are returned as per-vehicle diagnostics. A missing vehicle does not discard successfully resolved vehicles.
- `ResolvedConsist` retains source consist order, resolved definitions and shape dependency paths/existence.
- `resolve_service` reads a service, resolves its train configuration under `TRAINS/CONSISTS`, delegates consist resolution, and checks the referenced path under `PATHS`.
- Missing train configurations and path files are returned as service diagnostics rather than causing a panic.
- Asset references are normalized and reject absolute/drive-prefixed/NUL-containing paths and traversal beyond the route root.
- Synthetic tests cover mixed resolved/missing vehicles, shape presence, service-to-consist-to-rolling-stock linking, path lookup and unsafe references.

This is dependency discovery and parsing, not full native Open Rails service/consist runtime semantics. Real route package validation, EOT device support, path parsing and service execution remain incomplete.

### 12.16 Next acceptance gates

- Differential-test all 13 crates against native Open Rails and genuine route fixtures.
- Validate every indexed asset dependency and real Demo Model 1 package loading.
- Complete derived TrackItem fields and specialized world-object payloads.
- Complete rolling-stock parameters, consist references and service/path/traffic/activity integration.
- Port full activity event systems and activity object execution.
- Implement OPFS persistence, storage recovery, package cancellation and diagnostics.
- Complete shape metadata, terrain sidecars, material assembly and asset dependency resolution.
- Generate actual track, scenery and terrain meshes from real route data.
- Integrate the Rust/WASM renderer, camera, train physics, braking, traction and simulator lifecycle.
- Port signals, junction reservations, deadlock handling and AI traffic.
- Add browser smoke tests and real-route session acceptance.
### 12.15 Next acceptance gates

- Differential-test all 13 crates against native Open Rails and genuine route fixtures.
- Validate every indexed asset dependency and real Demo Model 1 package loading.
- Complete derived TrackItem fields and specialized world-object payloads.
- Complete rolling-stock parameters, consist references and service/path/traffic/activity integration.
- Port full activity event systems and activity object execution.
- Implement OPFS persistence, storage recovery, package cancellation and diagnostics.
- Complete shape metadata, terrain sidecars, material assembly and asset dependency resolution.
- Generate actual track, scenery and terrain meshes from real route data.
- Integrate the Rust/WASM renderer, camera, train physics, braking, traction and simulator lifecycle.
- Port signals, junction reservations, deadlock handling and AI traffic.
- Add browser smoke tests and real-route session acceptance.

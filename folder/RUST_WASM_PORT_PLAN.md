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

Three Rust crates now form the first route-format foundation. None is marked VERIFIED COMPLETE; browser storage, real route fixtures, full native parity and browser integration remain outstanding.

### 12.1 STF token stream and reader — IN PROGRESS

Crate: `crates/openrails-stf`

Implemented:
- Tokenization with source locations, stable EOF, quoted strings, concatenation, escapes and parenthesis tokens.
- Comment, skip-block and nested include preprocessing.
- Include-cycle detection and bounded include depth.
- Typed integer, unsigned, hexadecimal, float, double and boolean readers.
- Native unit families and suffix conversion, including rates, areas, volumes, forces, power, pressure, temperature, energy and angles.
- Scalar, vector2/vector3/vector4, hexadecimal and packed-color block readers.
- Peek, one-token step-back, end-of-block, ParseFile and ParseBlock dispatch.
- SIMIS text document header splitting.
- Memory include resolver with absolute-path and virtual-root traversal rejection.

### 12.2 Route virtual filesystem — IN PROGRESS

Crate: `crates/openrails-routefs`

Implemented:
- Case-insensitive route-relative path index with original path preservation.
- Duplicate case-collision rejection.
- File count and indexed byte accounting.
- Safe path normalization; absolute, drive-prefixed, NUL-containing and root-escaping paths are rejected.
- UTF-8, UTF-8 BOM, UTF-16LE BOM and UTF-16BE BOM text decoding.
- STF document loading and nested include resolution through the route index.
- SBR file opening directly from shared indexed byte buffers without copying the route-file allocation.

Not yet implemented:
- ZIP archive streaming/import.
- OPFS persistence and browser storage recovery.
- Large-package cancellation, quotas, retry and diagnostics.
- Full route dependency indexing and real Demo Model 1 validation.

### 12.3 SIMISA structured binary reader — IN PROGRESS

Crate: `crates/openrails-sbr`

Implemented from the native Open Rails `SBR.cs` structure:
- ASCII and UTF-16 SIMISA header/subheader parsing.
- Text versus binary content classification.
- World-file token offset handling.
- Bounded binary block records with token IDs, flags, labels and nested readers.
- Little-endian integer, unsigned, flags, float, string and Vector3 readers.
- Record-boundary validation and trailing-byte accounting.
- Shared Arc-backed route data to avoid copying large file buffers.
- Pure Rust DEFLATE decompression for compressed `SIMISA@F` files, including ASCII and UTF-16 headers.

Remaining validation:
- Differential comparison against native Open Rails SBR fixtures.
- Real compressed and uncompressed Demo Model 1 files.
- Malformed, oversized and adversarial binary-file fixtures.

### 12.4 Verified CI evidence

Latest verified workflow run: [51110597517](https://github.com/geofss/PortedOpenRails/actions/runs/51110597517), commit `a00173a2afb7167b5fc61632a3cdffcb9bbcd516`.

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --all-targets`: passed, 46 tests total (29 STF, 7 route filesystem, 10 SBR).
- `cargo clippy --workspace --all-targets -- -D warnings`: passed.
- `cargo check --workspace --target wasm32-unknown-unknown`: passed for all workspace crates.
- Cargo.lock now pins the pure Rust DEFLATE dependency chain.

The workflow compiles the entire Rust workspace to WebAssembly. It does not yet build or run the browser simulator.

### 12.5 Remaining acceptance gates

- Complete native STFReader and SBR semantics with differential tests against native fixtures.
- Add ZIP import and a browser OPFS-backed route provider in Rust/WASM.
- Validate all parsers against genuine Demo Model 1 files.
- Port track database and route configuration readers.
- Build the terrain, track, WORLD scenery and rolling-stock dependency pipeline.
- Integrate the actual Rust/WASM renderer and simulator lifecycle.
- Add browser smoke tests and real-route session acceptance.

All three crates remain IN PROGRESS. A green parser CI run does not establish route-load, renderer, simulator or overall project completion.

# Remaining upstream port gaps — 2026-11-27

This is a source-and-feature inventory for the browser port at branch `port/axle-drive-state-hardening`. It separates implemented prototype slices from actual upstream parity. A parser, renderer, or test with a similar name is not counted as a full port unless the corresponding Open Rails behavior is consumed and verified.

## 1. Original UI / MainForm

See [ORIGINAL_UI_PORT_AUDIT.md](ORIGINAL_UI_PORT_AUDIT.md) for the control-by-control comparison with upstream `Source/Menu/MainForm.Designer.cs` and `MainForm.cs`.

Ported: MainForm two-column shell, Activity/Timetable mode switch, Explore path selectors, locomotive/consist selectors, native timetable-set grouping and train-column selection, ten Options tab surfaces, Tools/Documents dropdowns, Logging preference, and an explicit disabled Multiplayer panel. Browser preference persistence and Start eligibility checks are wired.

Remaining: multiple isolated installation profiles; exact upstream activity selection dependencies and environment overrides; timetable day/season/weather/weather-file selection and runnable train resolution; true Start/Resume/Replay save lifecycle; actual native Options settings model and application to renderer/simulation/audio/keyboard; TestingForm; live notification feed; localization; full keyboard/accessibility parity; and screenshot/interaction regression tests. See [ORIGINAL_UI_PORT_AUDIT.md](ORIGINAL_UI_PORT_AUDIT.md).

## 2. Route and content pipeline

**CI-validated against authorized Demo Model 1:** SCE route metadata, TDB connectivity, positive route length, terrain tile discovery and mesh generation, track-shape discovery and mesh loading, WORLD tile discovery and scenery loading, and signal-circuit topology assertions.

Remaining:
- Complete browser ZIP-picker import and large-archive end-to-end validation on target desktop browsers.
- Remove/replace the staged ZIP compatibility materialization bottleneck (512 MiB aggregate / 256 MiB per entry) so large uncompressed route packages can be read without expanding the whole route into WASM memory.
- Finish category-aware content resolution to match upstream MSTSPath semantics. Current first-package-wins overlay is explicitly not equivalent to upstream route/trainset/sound lookup.
- Parse TDB `TrItemTable`: signals, platforms, sidings, speed posts, sound regions, and their native position/direction metadata.
- Add road database (`.rdb`) support and route object families not yet covered.
- Validate every relevant SCE terrain/WORLD tile, missing asset diagnostics, texture variants, route boundaries, and malformed-neighbor recovery.
- Complete terrain/track/scenery LOD, material/shader, seasonal texture, forest, and visual placement parity. Terrain viewport streaming now exposes an independent estimated GPU working-set budget in addition to decoded/cache CPU bytes, and camera-generation cancellation is propagated into terrain mesh batches and texture iteration with cancellation checkpoints. This is not preemptive cancellation inside a single synchronous ACE decode; GPU values remain estimates (not browser telemetry), and texture decode peak memory is still not fully bounded before post-decode filtering.
- Run manual desktop browser preview, real consist placement, and end-to-end route driving. CI RouteLoader acceptance is not a playable-session test.

## 3. Signals, track circuits, switches, interlocking

Implemented slices include signal configuration/script parsing, a bounded interpreter subset, vector-node occupancy, consist-wide occupancy, route reservations, junction locking, and AI dispatch integration.

Remaining:
- Native signal-position track circuits and circuit segmentation; vector-node approximations are not equivalent.
- Parse and resolve native signal TrackItems from TDB.
- Implement remaining signal-script externals and semantics. `THIS_SIG_LR/MR`, `NEXT_SIG_LR/MR`, `NEXT_NSIG_LR/MR`, `OPP_SIG_LR/MR`, signal-ID queries, route-set checks, and distance-based multi-signal aspect queries have browser implementations; timing triggers, call-on, train-path queries, and C# signal scripts remain open and require upstream-reference tests.
- Complete native signal aspect/speed/draw-state semantics and route-wide evaluation.
- Complete switch state/throw behavior, route locking, release rules, overlap/approach locking, and interlocking edge cases.
- Validate signal placement and behavior across the actual SCE route, not just parser/topology fixtures.

## 4. Train simulation and controls

Implemented prototype slices include fixed-step browser scheduling, consist motion, traction metadata, resistance, prototype pneumatic brake response, coupler forces, adhesion ceilings, route-aligned vehicle motion, and browser throttle/brake/reverser controls.

Remaining:
- Port native locomotive-specific power and control systems, independent/dynamic brakes, train brake valves, brake pipe propagation, reservoirs, distributors, brake fade, and vehicle equipment.
- Port adhesion and wheel-slip dynamics, sanding, wheels/axles, motors, transmission, power supply, steam/diesel/electric-specific behavior, and locomotive control state machines.
- Replace prototype defaults for coupler slack/spring/damping with native parsed parameters and validated behavior.
- Complete train control/protection systems and full Open Rails input command map.
- Add desktop-reference regression scenarios for force, braking, stopping distance, grades, coupler behavior, and control state.

## 5. Rolling stock, cab, audio

Implemented slices include ENG/WAG/consist metadata, original shape mesh loading, supported ACE texture decoding, vehicle placement, original CVF cab artwork, and a subset of cab control bindings.

Remaining: complete shape hierarchy/LOD/material/animation parity; all texture variants; multi-controller ControlID mapping; animated cab gauges and indicators; native engine, traction, brake, horn, bell, wheel, track, and environment sounds; audio mixing and state transitions.

## 6. Activity, timetable, AI traffic

Implemented slices include activity metadata/events, selected native event execution, passenger stop timing/session pieces, service/path parsing, timetable row parsing, and initial AI dispatch/interlocking integration.

Remaining: full activity event/action catalog and side effects; activity train assembly/pickup/drop-off; complete station and passenger operations; native timetable selection/runtime; multi-service scheduling; AI train acceleration/braking/path progression, waits, station stops, traffic conflicts, following, deadlock recovery and dispatch priorities; player/AI interaction and completion semantics.

## 7. Rendering and browser platform

Implemented: WebGL2 route preview, terrain patch meshes, track overlays, supported track/WORLD/rolling-stock meshes, camera interaction, quality presets, browser package storage, keyboard/pointer/gamepad controls, and optional synthesized prototype audio.

Remaining: full Open Rails 3D viewer/render pipeline, complete material/shader/weather/lighting/sky/fog/season behavior, cab camera/viewpoint behavior, route-wide streaming and culling, GPU memory/performance profiling on desktop browsers, robust recovery from device/context loss, and full native sound parity.

## 8. Multiplayer

Not implemented. Upstream uses raw TCP client/server transport and thread-based receive loops, which browser pages cannot directly use. A WebSocket relay/translator and validated protocol subset would be a separate project after single-player parity; do not expose nonfunctional Multiplayer controls.

## 9. Upstream-source integration (project-wide blocker)

The upstream port audit explicitly states that migration is not complete. The current repository has a small set of upstream-derived parser files, while many route, terrain, shape, simulation, and rendering components are browser-specific adapters/prototype implementations. Continue the pinned-source audit and migrate portable upstream implementations with original notices, browser-safe IO abstractions, and parity tests. Do not equate similarly named browser classes with a port of the upstream subsystem.

## 10. Deployment and acceptance

- Latest completed CI checkpoint: test-and-build passed on commit `d2d8d2c`.
- The current UI stylesheet commit `7fd01d6` has a build/test run in progress; verify its final result before distributing that artifact.
- The working branch remains a draft PR; do not merge to `main` without review.
- GitHub Pages deployment is not established by a successful PR preview artifact. Production deployment remains a separate acceptance gate.
- Required final acceptance: browser ZIP import, full real-route diagnostics, visual route review, real consist placement, playable single-player activity/timetable, original UI workflow, and sustained desktop browser performance.

## Current bulk-port checkpoint\n\n- Signal interlocking wait-for cycle detection: implemented in this checkpoint; cycle and chain regression tests added. Native deadlock recovery integration remains open.\n- Terrain viewport working set: added independent estimated GPU-byte cap and usage reporting. CPU cache budget remains separate; peak texture decoding and actual GPU resource telemetry are not yet bounded/verified.\n- AI timetable dispatcher: pending departures retry when reservations free, stable same-time order, service lifecycle tracking, route conflict/following controls exist; full native dispatcher parity and multi-service route acceptance remain open.\n- Latest checkpoint before this bulk-port wave: route regressions and Demo Model 1 acceptance passed, controller regressions passed, and WebAssembly build/publish passed on `ccbe2f7`. The new GPU budget and deadlock-cycle changes are pending CI.\n\n## Integrated browser-port checkpoint — 2026-11-28

The following connected improvements are now implemented on the working branch and covered by CI:

- WebGL water-patch selection now initializes the scene collection before filtering it; the previous declaration order could throw before any route frame was drawn.
- Animated track/world shape geometry and rolling-stock poses can be refreshed without rebuilding terrain geometry or re-uploading unchanged terrain textures. The route viewer schedules these animated-scene refreshes at a bounded 0.2-second cadence; live consist placement continues to use the higher-frequency motion update path.
- Browser simulation advances on a 16 ms host cadence while the fixed-step scheduler retains its 1/60-second physics step; UI state is published every other tick and display interpolation remains render-only.
- Cab gauge controls now render a live meter using the CVF control's minimum/maximum range and update from interpolated speed, throttle, train-brake, brake-pipe, and brake-cylinder state where those bindings are supported.
- MainForm General autosave now writes the active driver/simulation snapshot to browser storage at the selected 15/30/60-minute interval; restore remains a manual action and snapshots are bound to the imported route/consist.
- MainForm Audio volume now propagates to the active browser sound engine and persists with browser preferences. This controls the existing synthesized prototype audio only; native Open Rails sound-script/WAV playback and mixer parity remain open.
- MainForm Video Options now controls browser WebGL quality (low/medium/high), including render scale and terrain/scenery streaming budgets. Other native video controls remain unported.
- Cab instruments, route animation, driving telemetry and browser options share the same simulation/render state rather than maintaining independent display values.

This checkpoint is not a claim of full upstream parity. The browser renderer still lacks complete native materials/shaders, weather/lighting/sky/fog, all LOD and shape hierarchy behavior, native audio asset playback, the complete locomotive equipment/control model, full activity/timetable start lifecycle, and the remaining native Options behaviors. A desktop browser visual/playability acceptance run against Demo Model 1 is still required before deployment.

## Primary evidence

- [Upstream port audit](UPSTREAM_PORT_AUDIT.md)
- [Upstream source provenance](UPSTREAM_SOURCE_PROVENANCE.md)
- [Browser support matrix](WEB_SUPPORT_MATRIX.md)
- [Real-route validation checklist](REAL_ROUTE_VALIDATION.md)
- [Original UI parity audit](ORIGINAL_UI_PORT_AUDIT.md)
- [Multiplayer compatibility investigation](MULTIPLAYER_COMPATIBILITY_INVESTIGATION.md)


## MainForm integration checkpoint — 2026-11-29

The following browser workflows are now connected on `port/axle-drive-state-hardening`:

- **Timetable player launch:** native timetable train columns resolve their .pat path and .con consist references; the first TrackPDP is checked against a TDB vector endpoint (25 m maximum); the route start/direction is applied; path waypoints are mapped to the connected route; the selected consist simulation setup is built; Start is enabled only after all references resolve. Remaining: native direction token semantics, departure clock/runtime, dwell/station dispatch and full timetable/AI service lifecycle.
- **Activity environment:** season/weather overrides are exposed. Season selects seasonal terrain assets; rain/snow apply an approximate adhesion reduction to the browser traction model. Remaining: native precipitation visuals, weather randomness, time-of-day lighting and full MSTS environment simulation.
- **Resume / Replay:** MainForm Resume restores a saved browser physics/driver snapshot and starts the session; Replay resets the controller, resets the Activity event/station-stop evaluator and clears the prior save. Snapshot identity is scoped to profile, route, consist, mode/session, start, and relevant environment/adhesion settings. Remaining: Activity event/evaluation state is not serialized in the physics snapshot; native save formats and dispatcher/AI state migration remain open.
- **Options:** browser speed units, viewing radius, adhesion scale, gamepad sensitivity, telemetry CSV logger, Activity evaluation detail visibility and weather-adhesion experiment control are functional. Audio volume, graphics quality, autosave and keyboard bindings remain connected. Remaining: native FOV/LOD/shadow/AA/VSync controls, RailDriver hardware support, full native logging/evaluation formats, TCS/alerter/braking controls, localization/update controls and the rest of the upstream options model.
- **Browser profiles:** named profiles have independent preferences and save-state namespaces. Content packages are still shared in the browser rather than isolated into independent per-profile installation roots.
- **Main menu:** Logging toggles the browser telemetry logger; Tools includes route validation. Multiplayer and notification feed remain unavailable because their browser transport/feed backends are not implemented.

No merge, branch deletion, main-branch cleanup or production deployment is part of this checkpoint. The latest branch head must still pass CI and desktop-browser acceptance against the authorized Demo Model 1 route before deployment.


## Timetable native-format addendum — 2026-11-29

Additional timetable support completed after the previous checkpoint:

- `.timetable-or` discovery and `.timetablelist-or` group-file expansion.
- Native consist expression resolution for combined consists, angle-bracketed names and per-component `$reverse`; unique vehicle IDs and asset references are rebuilt for the combined player consist.
- Player start clock validation for HH:mm and `$next`; static, activated and pool-start commands are explicitly rejected rather than silently misinterpreted.
- Timetable season/static-weather selection, profile persistence, seasonal terrain assets, approximate adhesion integration and departure-clock animation offset.

Still open: full timetable dispatcher and multi-train AI lifecycle, pool placement, activation triggers, other native #start commands, scheduled weather-file changes, timetable direction/stop dwell semantics, and native day/night lighting.


## 2026-11-29 scope update: multiplayer excluded

Multiplayer is **not a required feature** for this browser port and is removed from the deployment blocker list. Do not spend porting effort on multiplayer or notifications as a blocker for the desktop-browser single-player release.

The following requested systems remain release blockers until implemented, integrated, and validated against upstream behavior. They are not satisfied by UI controls, placeholders, approximate prototypes, or source-level assertions alone:

### Timetable runtime parity
- Dispatcher/service lifecycle and timetable event scheduling.
- AI train control with route reservations, signals, speed limits, and conflict handling; avoid unsafe or contradictory movement.
- Native activation/deactivation and pool semantics for timetable trains.
- Station stop matching, arrival/departure timing, dwell, missed-stop handling, and timetable evaluation.
- Weather-file/time progression and scene clock integration.
- Tests for simultaneous services, conflicting routes, activation boundaries, pool re-entry, stop dwell, and end-of-service.

### Activity resume parity
- Snapshot the complete Activity execution/evaluation state (event triggers, station stop state, score/evaluation counters, timing, completion/failure flags, and applicable environment state).
- Restore this state atomically with the train physics/controller snapshot; reject incompatible or corrupt snapshots with a clear user-visible reason.
- Resume must not re-fire completed events, lose pending events, reset evaluation, or silently start a fresh Activity. Replay must intentionally clear all state.
- Validate through save/resume at event boundaries and station dwell checkpoints.

### Weather and lighting
- Full precipitation effects (rain/snow rendering, surface/visibility effects, weather transitions) rather than only adhesion multipliers.
- Time-of-day sun position, ambient/directional lighting, sky, shadows, and transitions; timetable start clock must drive the lighting clock.
- Native season/weather file semantics and reproducible Activity/timetable overrides.

### Options parity
- Advanced graphics settings: native-equivalent detail/quality controls, terrain/world distance, shadows, shaders, and performance tradeoffs with actual renderer effects.
- Physics/simulation options mapped to controller/runtime behavior, validated rather than cosmetic.
- Dedicated RailDriver device discovery, calibration, mapping, input handling, and graceful unavailable-device behavior. Gamepad sensitivity is not RailDriver parity.
- Native option defaults, persistence, and profile isolation.

### Profile content-root isolation
- Each browser installation profile must own its package/import registry and package stack, route/consist/activity/timetable catalogs, staged content, and persisted import state.
- Switching profile must rehydrate only its packages, never leak or overwrite other profiles' content, and must invalidate route-bound state safely.
- Import/export, remove/reorder package operations, and quota/error recovery must be profile-scoped.
- Browser storage is not a filesystem; implementation must provide a durable, quota-aware storage abstraction and document browser limitations. Large route packages may require IndexedDB rather than localStorage.

### Release validation rule

No item above should be marked complete until the real code is integrated, automated tests cover key edge cases, the .NET build and tests run successfully, and authorized Demo Model 1 is exercised in a desktop browser. Multiplayer is excluded from this gate. Deployment/merge/branch cleanup remain separate explicit steps and must not be performed automatically.

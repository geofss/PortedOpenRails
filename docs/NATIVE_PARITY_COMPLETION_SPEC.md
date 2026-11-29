# Native parity completion specification

This document defines the acceptance gates for completing the browser port. It is a verification plan, not a claim that parity is already implemented.

## Scope and constraints

- Preserve the upstream Open Rails UI and interaction behavior; do not redesign it.
- Use real, authorized route and rolling-stock assets. Demo Model 1 permission and the required Making Tracks Ltd. acknowledgement remain applicable.
- Keep browser-specific adaptations isolated behind compatibility layers where practical.
- Keep the desktop-browser target. Do not raise the expanded route-package limit or imply support for very large packages until lazy content loading is integrated through parsers and asset consumers.
- Do not merge or deploy without explicit user approval.

## Completion gates

### 1. Materials, shaders, and scene rendering

- [ ] Native material definitions are parsed with supported options and defaults.
- [ ] Material-to-shader selection is deterministic and tested.
- [ ] Texture formats, alpha modes, mipmaps, filtering, wrap modes, and seasonal substitutions are verified.
- [ ] Lighting, fog, water, transparency, depth, and shadow behavior have parity tests or documented browser limitations.
- [ ] Terrain, scenery, track shapes, vegetation, and rolling stock use consistent material binding.
- [ ] Animated shape transforms and LOD transitions are visually validated in a desktop browser against upstream reference captures.
- [ ] WebGL context-loss and resource lifecycle tests pass.

### 2. Locomotive and consist game simulation

- [ ] Equipment definitions are parsed and connected to the simulation: engine/motor, transmission, electrical supply, thermal limits, traction/adhesion, braking, and relevant locomotive-specific equipment.
- [ ] Equipment interactions are integrated in the fixed-step simulation rather than render callbacks.
- [ ] Locomotive and consist state is deterministic for fixed input/state snapshots.
- [ ] Multiple locomotives, powered/unpowered cars, different equipment configurations, coupler forces, and brake propagation are covered by tests.
- [ ] Native reference scenarios and tolerances are documented and tested.
- [ ] Simulation limitations are visible; no parity claims without scenario validation.

### 3. Sound scripts and WAV playback

- [ ] Sound-script syntax is parsed with safe handling for malformed or unsupported blocks.
- [ ] Script triggers, state conditions, timing, looping, and event transitions are mapped to game-state events.
- [ ] WAV assets are loaded from route/stock packages through the content-store abstraction.
- [ ] Browser audio decoding, channel scheduling, gain, panning, pitch where supported, and cleanup are tested.
- [ ] Audio activation follows browser autoplay policy and user gesture requirements.
- [ ] Mixer routing and volume controls in Options affect the actual audio graph.
- [ ] Sound-script compatibility fixtures and listening validation are completed.

### 4. Cab view and control graphics

- [ ] CVF definitions and referenced assets are parsed and resolved.
- [ ] Native cab graphics, overlays, needles, dials, animations, and control states are rendered.
- [ ] Control bindings use native identifiers and state mappings.
- [ ] Gauge values, animation frames, and transitions use simulation snapshots and interpolation without mutating physics.
- [ ] Missing/unsupported assets have useful diagnostics.
- [ ] Reference-cab visual comparison and interaction checks pass.

### 5. Native Options and MainForm behavior

- [ ] All native Options tabs and controls are catalogued against upstream behavior.
- [ ] Every supported control is connected to a real setting or subsystem; no inert placeholders.
- [ ] Settings persist, migrate from older browser preference schema, and restore defaults correctly.
- [ ] Apply/Cancel behavior is verified for settings that require staging.
- [ ] Keyboard, video, audio, simulation, content, and system settings have functional desktop-browser equivalents or clearly documented unavailable capabilities.
- [ ] Original MainForm navigation, dialogs, validation, and accessibility behavior are preserved where applicable.

## Evidence required before calling the port complete

- CI green on the completion branch.
- Unit/integration coverage for parser, runtime, asset, and settings behaviors.
- Desktop-browser acceptance run with authorized Demo Model 1 and representative rolling stock.
- Screenshots/video and issue log comparing upstream and browser behavior.
- No known high-severity parity gaps hidden by prototype labels.
- Explicit user approval before merge or deployment.

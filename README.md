# PortedOpenRails — Rust + WebAssembly rebuild

**A direct browser port of Open Rails.**

This port runs in **Rust + WebAssembly**.

**Current state:** the Rust workspace and first STF token-stream subsystem are now on `main`. Its 10 native tests, Clippy checks, formatting check, and WebAssembly target compilation pass in CI. The STF subsystem remains IN PROGRESS; this is not yet a route loader or simulator.

## Original project and licensing

Open Rails source: https://github.com/openrails/openrails

Open Rails is licensed under **GNU GPL-3.0**. Ported or adapted source must preserve applicable copyright and licence notices and comply with GPL-3.0 distribution requirements. Dependencies and assets must be reviewed separately.

## Demo Model 1 permission and attribution

The Open Rails Management Team granted permission to use and distribute Demo Model 1 for this project, subject to acknowledging the copyright of **Making Tracks Ltd.** The preserved release asset is published under the `demorouteassets` release. The release description contains the required attribution.

Demo Model 1 © Making Tracks Ltd. Used and distributed with permission from the Open Rails Management Team.

## Contributors

- **ChatGPT** — assisted with project planning, source analysis, and implementation work.
- **geofss** — project owner and tester.

See [Important_Work.txt](Important_Work.txt) for the complete project specification and [RUST_WASM_PORT_PLAN.md](RUST_WASM_PORT_PLAN.md) for the current restart audit and source map.

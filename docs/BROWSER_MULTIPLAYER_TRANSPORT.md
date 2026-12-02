# Open Rails multiplayer browser port

## Implemented transport and protocol foundation

- Browser-compatible WebSocket/WSS transport (WebMultiplayerClient), including an authenticated relay subprotocol option.
- Incremental native Open Rails UTF-16LE framing (OpenRailsMessageFrameCodec). The length prefix counts UTF-16 code units, matching upstream .NET string.Length, not payload bytes.
- Fragmented/coalesced TCP stream decoding, bounded frame sizes, strict UTF-16 decoding, and Unicode/surrogate-pair regression tests.
- Native command-envelope parser (OpenRailsProtocol) covering all 31 command keywords dispatched by upstream Message.Decode. It preserves command payloads for simulation-layer handlers rather than pretending to implement those handlers.
- Native MOVE payload parser for the upstream 13-field train-position records, including multiple trains per update, invariant-culture numeric validation and finite-value/range checks. WebMultiplayerClient exposes parsed movement updates through MovementReceived; simulation/renderer application is still pending.
- Separate OpenRails.MultiplayerRelay ASP.NET Core service bridges WebSocket binary streams to a fixed configured native TCP server. It requires a 32-byte secret, exact origin allow-list, fixed upstream host/port, bounded concurrent sessions, binary-only traffic and message limits. It is not a public hosted service and must be deployed behind HTTPS/WSS in a trusted environment.

## Remaining full multiplayer parity

The browser port is **not yet a usable full multiplayer implementation**. The following upstream simulation and session behavior remains to be ported and integrated:

1. Implement and verify typed payload serialization/deserialization for every native message class, not only command-envelope recognition.
2. Port dispatcher/host and client roles, server handshake, version negotiation, player registration, session/lobby lifecycle, duplicate-name handling, disconnect/rejoin and permissions.
3. Integrate player consist construction, remote train creation, train ownership/control handoff and train registration.
4. Integrate authoritative movement replication and reconciliation, missing-train recovery, update cadence and heartbeat/time synchronization.
5. Port switch and signal state synchronization, weather/environment updates, events, text messages, locomotive state, exhaust, pantograph/door/headlight actions, moving tables and dispatcher commands.
6. Port coupling/uncoupling, train merge, remote locomotive control and helper/aider behavior.
7. Integrate every handler with the browser route topology, rolling-stock model, simulation, signalling and activity state.
8. Add end-to-end tests with at least two browser clients and a native desktop Open Rails server, including reconnect, malformed payload, authorization, load and long-session scenarios.

Browsers cannot create arbitrary TCP sockets. Desktop interoperability therefore requires the separate relay service or an equivalent trusted bridge. The relay only forwards native bytes; it does not provide simulation authority, lobby behavior or command handling. Do not advertise full multiplayer or desktop compatibility until the end-to-end interoperability tests pass.

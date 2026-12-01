# Open Rails multiplayer browser port

## Implemented foundation

- Browser-compatible WebSocket/WSS transport (`WebMultiplayerClient`).
- Incremental UTF-16LE length-prefixed message-frame codec isolated from transport (`OpenRailsMessageFrameCodec`).
- Handles fragmented and coalesced network chunks, validates the byte-length prefix, rejects odd UTF-16 payload lengths, and enforces bounded frames.
- Codec regression tests cover encoding, fragmentation, coalescing, malformed prefixes and size limits.

## Full multiplayer parity still required

This is not yet a usable multiplayer port. The following upstream systems remain to be ported and integrated:

1. Verify the frame envelope byte-for-byte against the current upstream `Decoder` and `ClientComm` implementation, then add captured upstream fixtures.
2. Port the complete typed `Message` command set and exact serialization semantics.
3. Implement the browser-to-desktop TCP relay/bridge and a compatible server transport.
4. Port host/client roles, lobby, player registration, permissions and session lifecycle.
5. Port authoritative train ownership/control, train registration, movement replication, coupling/uncoupling, switch/signal/weather/world synchronization, and update scheduling.
6. Integrate multiplayer commands with the actual browser simulation, signalling and route state.
7. Add protocol compatibility, multi-client integration, reconnect, malformed-input, load and security tests.

Browsers cannot create arbitrary TCP sockets. Desktop Open Rails interoperability therefore requires a separately hosted WebSocket-to-TCP bridge or equivalent server-side adapter. Do not expose an unauthenticated public relay. Do not advertise full multiplayer or desktop compatibility until the complete command set and end-to-end interoperability are tested.

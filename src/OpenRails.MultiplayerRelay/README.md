# Open Rails Multiplayer TCP/WebSocket Relay

This service is the transport bridge between a browser WebSocket client and an existing native Open Rails multiplayer TCP server. It forwards the native UTF-16LE framed byte stream unchanged; it does not emulate the Open Rails simulation or replace the native authoritative server.

## Required configuration

- `OR_MP_RELAY_TOKEN`: shared secret with at least 32 UTF-8 bytes.
- `OR_MP_UPSTREAM_HOST`: fixed hostname/IP of the trusted Open Rails server.
- `OR_MP_UPSTREAM_PORT`: native server port (10000–65535; commonly 30000).
- `OR_MP_ALLOWED_ORIGINS`: comma-separated exact HTTPS origins allowed to open browser sessions. Wildcards are rejected.

The upstream target is server configuration, never a browser-supplied URL, preventing clients from using the relay as a general TCP proxy. The service rejects unauthenticated sessions, unknown origins, non-binary WebSocket messages, and sessions beyond 16 concurrent connections. It uses a fixed-time token comparison and caps each WebSocket message at 1 MiB.

## Run

Configure the four environment variables, then run:

```sh
dotnet run --project src/OpenRails.MultiplayerRelay
```

Health endpoint: `/health`. WebSocket endpoint: `/ws`.

Browser clients must negotiate subprotocols `openrails.v1` and `bearer.<OR_MP_RELAY_TOKEN>`, then send binary messages containing the native Open Rails framed stream. Deploy behind HTTPS/WSS. Never expose the relay or native multiplayer port without a trusted network boundary and access controls.

## Compatibility boundary

This relay provides native TCP transport reachability only. Full browser multiplayer still requires the browser simulation to implement the upstream command handlers, player/train registration, ownership and control rules, movement replication, switches/signals, weather, coupling/uncoupling, dispatcher functions, and lifecycle behavior. The relay does not claim those simulation features are complete.

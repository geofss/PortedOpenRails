# Browser Multiplayer Transport Foundation

Added a browser-compatible WebSocket client transport.

- WebSocket/WSS transport
- Asynchronous connect/send/receive/disconnect lifecycle
- UTF-8 text messages and JSON send helper
- 1 MiB message size cap
- Send serialization and status/message events

Compatibility status: this is transport infrastructure, not the full Open Rails multiplayer protocol. Desktop TCP interoperability, server/relay, command protocol, player/train replication, synchronization, permissions, lobby UI and session lifecycle remain unimplemented. A separately deployed relay/protocol adapter is required for desktop interoperability. Use TLS (WSS) and trusted server endpoints.

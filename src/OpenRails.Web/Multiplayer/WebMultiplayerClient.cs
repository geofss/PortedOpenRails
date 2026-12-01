using System.Net.WebSockets;
using System.Text;
using System.Text.Json;

namespace OpenRails.Web.Multiplayer;

/// <summary>Browser-compatible WebSocket transport foundation; not desktop TCP-compatible by itself.</summary>
public sealed class WebMultiplayerClient : IAsyncDisposable
{
    private const int MaxMessageBytes = 1024 * 1024;
    private readonly ClientWebSocket socket = new();
    private readonly SemaphoreSlim sendLock = new(1, 1);
    private readonly OpenRailsMessageFrameCodec openRailsDecoder = new();
    private CancellationTokenSource? receiveCancellation;
    private Task? receiveTask;

    public event Action<string>? MessageReceived;
    public event Action<OpenRailsProtocolMessage>? NativeMessageReceived;
    public event Action<string>? StatusChanged;
    public bool IsConnected => socket.State == WebSocketState.Open;

    public async Task ConnectAsync(Uri endpoint, CancellationToken cancellationToken = default)
    {
        if (endpoint.Scheme is not ("ws" or "wss"))
            throw new ArgumentException("Endpoint must use ws:// or wss://.", nameof(endpoint));
        if (socket.State != WebSocketState.None && socket.State != WebSocketState.Closed)
            throw new InvalidOperationException("Already connected or connecting.");
        StatusChanged?.Invoke("Connecting");
        await socket.ConnectAsync(endpoint, cancellationToken);
        receiveCancellation = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
        receiveTask = ReceiveLoopAsync(receiveCancellation.Token);
        StatusChanged?.Invoke("Connected");
    }

    public async Task SendAsync(string message, CancellationToken cancellationToken = default)
    {
        if (!IsConnected) throw new InvalidOperationException("Multiplayer is not connected.");
        var payload = Encoding.UTF8.GetBytes(message);
        if (payload.Length > MaxMessageBytes) throw new ArgumentOutOfRangeException(nameof(message), "Message exceeds 1 MiB.");
        await sendLock.WaitAsync(cancellationToken);
        try { await socket.SendAsync(payload, WebSocketMessageType.Text, true, cancellationToken); }
        finally { sendLock.Release(); }
    }

    public Task SendJsonAsync<T>(T value, CancellationToken cancellationToken = default)
        => SendAsync(JsonSerializer.Serialize(value), cancellationToken);

    /// <summary>Send one native Open Rails UTF-16LE framed message as a WebSocket binary message.</summary>
    public async Task SendOpenRailsMessageAsync(string message, CancellationToken cancellationToken = default)
    {
        if (!IsConnected) throw new InvalidOperationException("Multiplayer is not connected.");
        _ = OpenRailsProtocol.Parse(message);
        var payload = OpenRailsMessageFrameCodec.Encode(message);
        await sendLock.WaitAsync(cancellationToken);
        try { await socket.SendAsync(payload, WebSocketMessageType.Binary, true, cancellationToken); }
        finally { sendLock.Release(); }
    }

    private async Task ReceiveLoopAsync(CancellationToken cancellationToken)
    {
        var buffer = new byte[8192];
        using var message = new MemoryStream();
        try
        {
            while (!cancellationToken.IsCancellationRequested && socket.State == WebSocketState.Open)
            {
                var result = await socket.ReceiveAsync(buffer, cancellationToken);
                if (result.MessageType == WebSocketMessageType.Close) break;
                if (result.MessageType is not (WebSocketMessageType.Text or WebSocketMessageType.Binary))
                    throw new InvalidDataException("Unsupported WebSocket message type.");
                if (message.Length + result.Count > MaxMessageBytes)
                    throw new InvalidDataException("Message exceeds 1 MiB.");
                message.Write(buffer, 0, result.Count);
                if (!result.EndOfMessage) continue;
                var received = message.ToArray();
                if (result.MessageType == WebSocketMessageType.Text)
                    MessageReceived?.Invoke(Encoding.UTF8.GetString(received));
                else
                {
                    foreach (var nativeMessage in openRailsDecoder.Append(received))
                    {
                        var parsed = OpenRailsProtocol.Parse(nativeMessage);
                        NativeMessageReceived?.Invoke(parsed);
                        MessageReceived?.Invoke(nativeMessage);
                    }
                }
                message.SetLength(0);
            }
        }
        catch (OperationCanceledException) { }
        catch (Exception ex) { StatusChanged?.Invoke($"Receive error: {ex.Message}"); }
        finally { StatusChanged?.Invoke("Disconnected"); }
    }

    public async Task DisconnectAsync()
    {
        receiveCancellation?.Cancel();
        if (socket.State is WebSocketState.Open or WebSocketState.CloseReceived)
        {
            try { await socket.CloseAsync(WebSocketCloseStatus.NormalClosure, "Disconnect", CancellationToken.None); }
            catch { socket.Abort(); }
        }
        if (receiveTask is not null) { try { await receiveTask; } catch { } }
        StatusChanged?.Invoke("Disconnected");
    }

    public async ValueTask DisposeAsync()
    {
        await DisconnectAsync();
        receiveCancellation?.Dispose();
        sendLock.Dispose();
        socket.Dispose();
    }
}

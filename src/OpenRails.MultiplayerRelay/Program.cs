using System.Net;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Security.Cryptography;
using System.Text;

const int MaxSessions = 16;
const int MaxWebSocketMessageBytes = 1024 * 1024;
var token = Environment.GetEnvironmentVariable("OR_MP_RELAY_TOKEN");
var upstreamHost = Environment.GetEnvironmentVariable("OR_MP_UPSTREAM_HOST");
var upstreamPortText = Environment.GetEnvironmentVariable("OR_MP_UPSTREAM_PORT");
var origins = (Environment.GetEnvironmentVariable("OR_MP_ALLOWED_ORIGINS") ?? "")
    .Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries)
    .ToHashSet(StringComparer.OrdinalIgnoreCase);

if (string.IsNullOrWhiteSpace(token) || Encoding.UTF8.GetByteCount(token) < 32)
    throw new InvalidOperationException("OR_MP_RELAY_TOKEN must be configured with at least 32 UTF-8 bytes.");
if (string.IsNullOrWhiteSpace(upstreamHost))
    throw new InvalidOperationException("OR_MP_UPSTREAM_HOST must be configured.");
if (!int.TryParse(upstreamPortText, out var upstreamPort) || upstreamPort is < 10000 or > 65535)
    throw new InvalidOperationException("OR_MP_UPSTREAM_PORT must be between 10000 and 65535.");
if (origins.Count == 0 || origins.Contains("*"))
    throw new InvalidOperationException("OR_MP_ALLOWED_ORIGINS must contain explicit HTTPS origins; wildcards are forbidden.");

var sessions = new SemaphoreSlim(MaxSessions, MaxSessions);
var builder = WebApplication.CreateBuilder(args);
var app = builder.Build();
app.UseWebSockets(new WebSocketOptions { KeepAliveInterval = TimeSpan.FromSeconds(20) });

app.MapGet("/health", () => Results.Ok(new { status = "ready", transport = "Open Rails TCP/WebSocket relay" }));

app.Map("/ws", async context =>
{
    if (!context.WebSockets.IsWebSocketRequest)
    {
        context.Response.StatusCode = StatusCodes.Status400BadRequest;
        return;
    }

    var origin = context.Request.Headers["Origin"].ToString();
    if (!origins.Contains(origin))
    {
        context.Response.StatusCode = StatusCodes.Status403Forbidden;
        return;
    }

    var offered = context.Request.Headers["Sec-WebSocket-Protocol"]
        .ToString().Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
    var suppliedToken = offered.FirstOrDefault(value => value.StartsWith("bearer.", StringComparison.Ordinal));
    if (!offered.Contains("openrails.v1", StringComparer.Ordinal) || suppliedToken is null
        || !FixedTimeEquals(suppliedToken["bearer.".Length..], token))
    {
        context.Response.StatusCode = StatusCodes.Status401Unauthorized;
        return;
    }

    if (!await sessions.WaitAsync(0, context.RequestAborted))
    {
        context.Response.StatusCode = StatusCodes.Status503ServiceUnavailable;
        return;
    }

    try
    {
        using var tcp = new TcpClient { NoDelay = true };
        using var connectTimeout = CancellationTokenSource.CreateLinkedTokenSource(context.RequestAborted);
        connectTimeout.CancelAfter(TimeSpan.FromSeconds(8));
        await tcp.ConnectAsync(upstreamHost, upstreamPort, connectTimeout.Token);

        using var webSocket = await context.WebSockets.AcceptWebSocketAsync("openrails.v1");
        using var sessionCts = CancellationTokenSource.CreateLinkedTokenSource(context.RequestAborted);
        var network = tcp.GetStream();
        var browserToDesktop = CopyBrowserToTcpAsync(webSocket, network, sessionCts.Token);
        var desktopToBrowser = CopyTcpToBrowserAsync(network, webSocket, sessionCts.Token);
        await Task.WhenAny(browserToDesktop, desktopToBrowser);
        sessionCts.Cancel();
        try { await Task.WhenAll(browserToDesktop, desktopToBrowser); }
        catch (OperationCanceledException) { }
        catch (IOException) { }
        if (webSocket.State is WebSocketState.Open or WebSocketState.CloseReceived)
        {
            try { await webSocket.CloseAsync(WebSocketCloseStatus.NormalClosure, "Session ended", CancellationToken.None); }
            catch { webSocket.Abort(); }
        }
    }
    catch (OperationCanceledException) when (context.RequestAborted.IsCancellationRequested) { }
    catch (Exception ex)
    {
        app.Logger.LogWarning("Multiplayer relay session ended: {Reason}", ex.GetType().Name);
        if (!context.Response.HasStarted) context.Response.StatusCode = StatusCodes.Status502BadGateway;
    }
    finally { sessions.Release(); }
});

app.Run();

static bool FixedTimeEquals(string candidate, string expected)
{
    var left = Encoding.UTF8.GetBytes(candidate);
    var right = Encoding.UTF8.GetBytes(expected);
    return left.Length == right.Length && CryptographicOperations.FixedTimeEquals(left, right);
}

static async Task CopyBrowserToTcpAsync(WebSocket socket, NetworkStream stream, CancellationToken cancellationToken)
{
    var buffer = new byte[8192];
    var messageBytes = 0;
    while (!cancellationToken.IsCancellationRequested && socket.State == WebSocketState.Open)
    {
        var result = await socket.ReceiveAsync(buffer, cancellationToken);
        if (result.MessageType == WebSocketMessageType.Close) break;
        if (result.MessageType != WebSocketMessageType.Binary)
            throw new InvalidDataException("Only binary native Open Rails frames are accepted.");
        messageBytes = checked(messageBytes + result.Count);
        if (messageBytes > MaxWebSocketMessageBytes)
            throw new InvalidDataException("Browser multiplayer message exceeds 1 MiB.");
        await stream.WriteAsync(buffer.AsMemory(0, result.Count), cancellationToken);
        if (result.EndOfMessage) messageBytes = 0;
    }
}

static async Task CopyTcpToBrowserAsync(NetworkStream stream, WebSocket socket, CancellationToken cancellationToken)
{
    var buffer = new byte[8192];
    while (!cancellationToken.IsCancellationRequested && socket.State == WebSocketState.Open)
    {
        var read = await stream.ReadAsync(buffer, cancellationToken);
        if (read == 0) break;
        await socket.SendAsync(buffer.AsMemory(0, read), WebSocketMessageType.Binary, true, cancellationToken);
    }
}

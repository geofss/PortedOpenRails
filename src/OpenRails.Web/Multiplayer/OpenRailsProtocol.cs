namespace OpenRails.Web.Multiplayer;

/// <summary>One native Open Rails command and its unmodified command payload.</summary>
public readonly record struct OpenRailsProtocolMessage(string Command, string Payload);

/// <summary>
/// Parses the command envelope used by upstream Orts.MultiPlayer.Message.Decode.
/// Payloads remain intact because their individual handlers belong to the simulation layer.
/// </summary>
public static class OpenRailsProtocol
{
    private static readonly HashSet<string> Commands = new(StringComparer.Ordinal)
    {
        "MOVE", "SWITCHSTATES", "SIGNALSTATES", "TEXT", "LOCOINFO", "ALIVE",
        "TRAIN", "PLAYER", "PLAYERTRAINSW", "ORGSWITCH", "SWITCH", "RESETSIGNAL",
        "REMOVETRAIN", "SERVER", "MESSAGE", "EVENT", "UNCOUPLE", "COUPLE",
        "GETTRAIN", "UPDATETRAIN", "CONTROL", "LOCCHANGE", "QUIT", "LOST",
        "AVATAR", "WEATHER", "AIDER", "SIGNALCHANGE", "EXHAUST", "FLIP", "MOVINGTBL"
    };

    public static IReadOnlySet<string> SupportedCommands => Commands;

    public static OpenRailsProtocolMessage Parse(string message)
    {
        ArgumentNullException.ThrowIfNull(message);
        if (message.Length is 0 or > 1_000_000)
            throw new InvalidDataException("Open Rails multiplayer message length is invalid.");

        var separator = message.IndexOf(' ');
        if (separator <= 0 || separator == message.Length - 1)
            throw new InvalidDataException("Open Rails multiplayer message must contain a command and payload.");

        var command = message[..separator];
        if (!Commands.Contains(command))
            throw new InvalidDataException($"Unsupported Open Rails multiplayer command '{command}'.");

        var payload = message[(separator + 1)..];
        if (payload.Any(char.IsControl) && command is not ("TEXT" or "MESSAGE"))
            throw new InvalidDataException("Control characters are not permitted in this multiplayer payload.");

        return new OpenRailsProtocolMessage(command, payload);
    }

    public static string Compose(string command, string payload)
    {
        ArgumentNullException.ThrowIfNull(command);
        ArgumentNullException.ThrowIfNull(payload);
        if (!Commands.Contains(command))
            throw new ArgumentException($"Unsupported Open Rails multiplayer command '{command}'.", nameof(command));
        if (payload.Length == 0 || payload.Length > 999_990)
            throw new ArgumentOutOfRangeException(nameof(payload));
        return command + " " + payload;
    }
}

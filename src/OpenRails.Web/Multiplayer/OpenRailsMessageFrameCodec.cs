using System.Globalization;
using System.Text;

namespace OpenRails.Web.Multiplayer;

/// <summary>
/// Incremental codec for the native Open Rails multiplayer envelope.
/// The prefix length is a UTF-16 character count, not a byte count.
/// Payload bytes are UTF-16 little-endian, matching Encoding.Unicode upstream.
/// </summary>
public sealed class OpenRailsMessageFrameCodec
{
    public const int DefaultMaximumFrameBytes = 1024 * 1024;
    private static readonly Encoding WireEncoding = new UnicodeEncoding(false, false, true);
    private readonly int maximumFrameBytes;
    private readonly List<byte> pending = [];

    public OpenRailsMessageFrameCodec(int maximumFrameBytes = DefaultMaximumFrameBytes)
    {
        if (maximumFrameBytes < 2 || maximumFrameBytes > 16 * 1024 * 1024)
            throw new ArgumentOutOfRangeException(nameof(maximumFrameBytes));
        this.maximumFrameBytes = maximumFrameBytes;
    }

    public static byte[] Encode(string message, int maximumFrameBytes = DefaultMaximumFrameBytes)
    {
        ArgumentNullException.ThrowIfNull(message);
        var payload = WireEncoding.GetBytes(message);
        if (payload.Length > maximumFrameBytes)
            throw new InvalidDataException($"Multiplayer frame exceeds {maximumFrameBytes} bytes.");
        // Native Message.ToString() prefixes string.Length; in .NET this is UTF-16 code units.
        var prefix = Encoding.ASCII.GetBytes(" " + message.Length.ToString(CultureInfo.InvariantCulture) + ": ");
        var frame = new byte[prefix.Length + payload.Length];
        Buffer.BlockCopy(prefix, 0, frame, 0, prefix.Length);
        Buffer.BlockCopy(payload, 0, frame, prefix.Length, payload.Length);
        return frame;
    }

    public IReadOnlyList<string> Append(ReadOnlySpan<byte> chunk)
    {
        if (pending.Count + chunk.Length > maximumFrameBytes + 16)
            throw new InvalidDataException("Multiplayer receive buffer exceeded its frame bound.");
        foreach (var value in chunk) pending.Add(value);

        var messages = new List<string>();
        while (true)
        {
            var delimiter = FindDelimiter();
            if (delimiter < 0)
            {
                var pendingPrefixStart = pending.Count > 0 && pending[0] == (byte)' ' ? 1 : 0;
                var prefixEnd = pending.Count > 0 && pending[^1] == (byte)':' ? pending.Count - 1 : pending.Count;
                var prefixDigits = pending.Skip(pendingPrefixStart).Take(Math.Max(0, prefixEnd - pendingPrefixStart));
                if (pending.Count > 13 || prefixDigits.Any(value => value < (byte)'0' || value > (byte)'9')
                    || prefixDigits.Contains((byte)':'))
                    throw new InvalidDataException("Invalid or oversized multiplayer frame length prefix.");
                break;
            }

            var prefixStart = pending.Count > 0 && pending[0] == (byte)' ' ? 1 : 0;
            if (delimiter - prefixStart is < 1 or > 10)
                throw new InvalidDataException("Invalid multiplayer frame length prefix.");
            var lengthText = Encoding.ASCII.GetString(pending.Skip(prefixStart).Take(delimiter - prefixStart).ToArray());
            if (!int.TryParse(lengthText, NumberStyles.None, CultureInfo.InvariantCulture, out var characterLength)
                || characterLength < 0 || characterLength > maximumFrameBytes / 2)
                throw new InvalidDataException("Invalid multiplayer frame character length.");

            var payloadBytes = checked(characterLength * 2);
            var frameStart = delimiter + 2;
            if (pending.Count - frameStart < payloadBytes) break;
            var payload = pending.GetRange(frameStart, payloadBytes).ToArray();
            messages.Add(WireEncoding.GetString(payload));
            pending.RemoveRange(0, frameStart + payloadBytes);
        }
        return messages;
    }

    public void Reset() => pending.Clear();

    private int FindDelimiter()
    {
        for (var i = 0; i + 1 < pending.Count; i++)
            if (pending[i] == (byte)':' && pending[i + 1] == (byte)' ') return i;
        return -1;
    }
}

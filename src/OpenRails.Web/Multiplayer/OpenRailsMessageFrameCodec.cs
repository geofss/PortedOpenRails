using System.Globalization;
using System.Text;

namespace OpenRails.Web.Multiplayer;

/// <summary>
/// Incremental codec for the Open Rails multiplayer UTF-16LE length-prefixed
/// message envelope. Isolated from transport for reuse by a TCP relay adapter.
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
        var prefix = Encoding.ASCII.GetBytes(payload.Length.ToString(CultureInfo.InvariantCulture) + ": ");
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
                var prefixLength = pending.Count > 0 && pending[^1] == (byte)':' ? pending.Count - 1 : pending.Count;
                if (pending.Count > 12 || pending.Take(prefixLength).Any(value => value < (byte)'0' || value > (byte)'9')
                    || pending.Take(prefixLength).Contains((byte)':'))
                    throw new InvalidDataException("Invalid or oversized multiplayer frame length prefix.");
                break;
            }

            if (delimiter == 0 || delimiter > 10)
                throw new InvalidDataException("Invalid multiplayer frame length prefix.");
            var lengthText = Encoding.ASCII.GetString(pending.Take(delimiter).ToArray());
            if (!int.TryParse(lengthText, NumberStyles.None, CultureInfo.InvariantCulture, out var length)
                || length < 0 || length > maximumFrameBytes || (length & 1) != 0)
                throw new InvalidDataException("Invalid multiplayer frame payload length.");

            var frameStart = delimiter + 2;
            if (pending.Count - frameStart < length) break;
            var payload = pending.GetRange(frameStart, length).ToArray();
            messages.Add(WireEncoding.GetString(payload));
            pending.RemoveRange(0, frameStart + length);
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

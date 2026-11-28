namespace OpenRails.Web.Content;

/// <summary>
/// Copies a browser-provided archive into a seekable buffer without reserving the entire upload size up front.
/// ZIP readers need a seekable stream, but browser file streams are not guaranteed to provide one.
/// </summary>
public static class BoundedArchiveBuffer
{
    /// <summary>Maximum initial reservation; larger archives grow only as bytes are actually read.</summary>
    public const int InitialCapacityBytes = 1024 * 1024;

    public static async Task<MemoryStream> CopyAsync(
        Stream source,
        long declaredSize,
        long maximumBytes,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(source);
        if (!source.CanRead)
            throw new ArgumentException("The archive source must be readable.", nameof(source));
        if (maximumBytes <= 0)
            throw new ArgumentOutOfRangeException(nameof(maximumBytes));
        if (declaredSize <= 0)
            throw new InvalidDataException("The selected package is empty.");
        if (declaredSize > maximumBytes)
            throw new InvalidDataException($"The selected package exceeds the {maximumBytes}-byte upload limit.");

        // Do not allocate file.Size bytes here: a browser-reported upload can be hundreds of MiB.
        // MemoryStream will grow as data arrives, while this bounded initial reservation avoids
        // an immediate large allocation if a package is rejected or the browser is memory-limited.
        var memory = new MemoryStream(capacity: (int)Math.Min(declaredSize, InitialCapacityBytes));
        var buffer = new byte[81920];
        try
        {
            long totalRead = 0;
            while (true)
            {
                var read = await source.ReadAsync(buffer.AsMemory(0, buffer.Length), cancellationToken);
                if (read == 0)
                    break;

                if (read > maximumBytes - totalRead)
                    throw new InvalidDataException($"The selected package exceeds the {maximumBytes}-byte upload limit.");

                totalRead += read;
                await memory.WriteAsync(buffer.AsMemory(0, read), cancellationToken);
            }

            if (totalRead == 0)
                throw new InvalidDataException("The selected package is empty.");

            memory.Position = 0;
            return memory;
        }
        catch
        {
            await memory.DisposeAsync();
            throw;
        }
    }
}

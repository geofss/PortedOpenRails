using Microsoft.AspNetCore.Components.Forms;

namespace OpenRails.Web.Content;

/// <summary>
/// Bridges a user-selected browser file to the ZIP-backed virtual content store.
/// Browser file streams are copied to a bounded, seekable buffer because browser file streams
/// are not guaranteed to be seekable. The buffer grows as bytes are read rather than reserving
/// the entire (potentially 300 MiB) upload size immediately.
/// </summary>
public static class BrowserZipPackageLoader
{
    public const long DefaultMaxArchiveBytes = ZipContentStore.DefaultMaxBrowserArchiveBytes;

    public static async Task<ZipContentStore> LoadAsync(
        IBrowserFile file,
        long maxArchiveBytes = DefaultMaxArchiveBytes,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(file);

        if (maxArchiveBytes <= 0)
            throw new ArgumentOutOfRangeException(nameof(maxArchiveBytes));

        await using var source = file.OpenReadStream(maxArchiveBytes, cancellationToken);
        var memory = await BoundedArchiveBuffer.CopyAsync(source, file.Size, maxArchiveBytes, cancellationToken);
        try
        {
            return new ZipContentStore(memory);
        }
        catch
        {
            await memory.DisposeAsync();
            throw;
        }
    }
}

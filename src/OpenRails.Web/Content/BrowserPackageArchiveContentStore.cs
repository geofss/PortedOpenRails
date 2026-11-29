using Microsoft.JSInterop;

namespace OpenRails.Web.Content;

/// <summary>
/// Asynchronous, disk-backed access to individual files inside a staged ZIP.
/// Entries are returned through Blazor's optimized byte-array interop, not
/// JSStreamReference, which is unreliable in some WebAssembly browser runtimes.
/// </summary>
public static class BrowserPackageArchiveContentStore
{
    private const string IndexerModule = "./js/route-package-indexer.js?v=bf47fe0";

    public static async Task<IReadOnlyList<string>> ListPathsAsync(
        IJSRuntime js,
        string archiveId,
        string profileId = "default")
    {
        ArgumentNullException.ThrowIfNull(js);
        ArgumentException.ThrowIfNullOrWhiteSpace(archiveId);
        var module = await js.InvokeAsync<IJSObjectReference>("import", IndexerModule);
        try
        {
            return await module.InvokeAsync<string[]>("listEntries", archiveId, profileId);
        }
        finally
        {
            await module.DisposeAsync();
        }
    }

    public static async Task<byte[]> ReadBytesAsync(
        IJSRuntime js,
        string archiveId,
        string virtualPath,
        long maximumEntryBytes = BrowserPackageArchiveLimits.MaxArchiveBytes,
        CancellationToken cancellationToken = default,
        string profileId = "default")
    {
        ArgumentNullException.ThrowIfNull(js);
        ArgumentException.ThrowIfNullOrWhiteSpace(archiveId);
        ArgumentException.ThrowIfNullOrWhiteSpace(virtualPath);
        if (maximumEntryBytes <= 0 || maximumEntryBytes > BrowserPackageArchiveLimits.MaxArchiveBytes)
            throw new ArgumentOutOfRangeException(nameof(maximumEntryBytes));

        var module = await js.InvokeAsync<IJSObjectReference>(
            "import", cancellationToken, IndexerModule);
        try
        {
            return await module.InvokeAsync<byte[]>(
                "readEntryBytes", cancellationToken, archiveId, virtualPath, profileId, maximumEntryBytes);
        }
        finally
        {
            await module.DisposeAsync();
        }
    }
}

using Microsoft.JSInterop;

namespace OpenRails.Web.Content;

/// <summary>
/// Materializes a staged OPFS archive entry-by-entry into a bounded virtual store.
/// This is the compatibility bridge for the current synchronous upstream route readers.
/// It never copies the compressed ZIP as one giant buffer, and it refuses packages whose
/// expanded content would exceed the explicit desktop-memory budget.
/// </summary>
public sealed class BrowserPackageVirtualContentStore : IVirtualContentStore, IDisposable
{
    public const long MaximumExpandedPackageBytes = 512L * 1024 * 1024;
    public const long MaximumEntryBytes = 256L * 1024 * 1024;

    private readonly Dictionary<string, (byte[] Buffer, int Length)> entries;
    private bool disposed;

    public IReadOnlyCollection<string> Paths { get; }

    private BrowserPackageVirtualContentStore(Dictionary<string, (byte[] Buffer, int Length)> entries)
    {
        this.entries = entries;
        Paths = Array.AsReadOnly(entries.Keys.OrderBy(path => path, StringComparer.OrdinalIgnoreCase).ToArray());
    }

    public static async Task<BrowserPackageVirtualContentStore> LoadAsync(
        IJSRuntime js,
        string archiveId,
        IProgress<(int Completed, int Total)>? progress = null,
        CancellationToken cancellationToken = default,
        string profileId = "default")
    {
        ArgumentNullException.ThrowIfNull(js);
        ArgumentException.ThrowIfNullOrWhiteSpace(archiveId);

        var module = await js.InvokeAsync<IJSObjectReference>(
            "import", cancellationToken, "./js/route-package-indexer.js?v=post-index-cache-v1");
        var loaded = new Dictionary<string, (byte[] Buffer, int Length)>(StringComparer.OrdinalIgnoreCase);
        long totalBytes = 0;
        try
        {
            var descriptors = await module.InvokeAsync<BrowserPackageEntryDescriptor[]>(
                "listEntryDescriptors", cancellationToken, archiveId, profileId);
            foreach (var descriptor in descriptors)
            {
                cancellationToken.ThrowIfCancellationRequested();
                var path = VirtualPath.Normalize(descriptor.Path);
                if (descriptor.UncompressedSize < 0 || descriptor.UncompressedSize > MaximumEntryBytes)
                    throw new InvalidDataException($"Route package entry exceeds the supported size: {path}");
                if (descriptor.UncompressedSize > MaximumExpandedPackageBytes - totalBytes)
                    throw new InvalidDataException(
                        $"Expanded route package exceeds the {MaximumExpandedPackageBytes / (1024d * 1024 * 1024):N0} GiB browser compatibility budget.");

                // Use Blazor's optimized byte[] interop instead of JSStreamReference.
                // The latter fails in some WebAssembly browser runtimes when the JS
                // stream marker crosses the module boundary ("not a typed array or blob").
                // readEntryBytes returns a native Uint8Array, which Blazor maps directly
                // to byte[] without DotNet.createJSStreamReference.
                var bytes = await module.InvokeAsync<byte[]>(
                    "readEntryBytes", cancellationToken, archiveId, path, profileId, MaximumEntryBytes);
                if (bytes.LongLength != descriptor.UncompressedSize)
                    throw new InvalidDataException($"Route package entry size did not match its indexed size: {path}");
                totalBytes = checked(totalBytes + bytes.LongLength);
                if (!loaded.TryAdd(path, (bytes, bytes.Length)))
                    throw new InvalidDataException($"Duplicate virtual content path in staged archive: {path}");
                progress?.Report((loaded.Count, descriptors.Length));
            }

            if (loaded.Count == 0)
                throw new InvalidDataException("The staged archive contains no files.");
            return new BrowserPackageVirtualContentStore(loaded);
        }
        catch
        {
            loaded.Clear();
            throw;
        }
        finally
        {
            await module.DisposeAsync();
        }
    }

    public bool Contains(string path)
    {
        ThrowIfDisposed();
        return entries.ContainsKey(VirtualPath.Normalize(path));
    }

    public Stream OpenRead(string path)
    {
        ThrowIfDisposed();
        var normalized = VirtualPath.Normalize(path);
        return entries.TryGetValue(normalized, out var entry)
            ? new MemoryStream(entry.Buffer, 0, entry.Length, writable: false, publiclyVisible: false)
            : throw new FileNotFoundException($"Virtual content file not found: {normalized}", normalized);
    }

    public bool TryOpenRead(string path, out Stream? stream)
    {
        ThrowIfDisposed();
        if (entries.TryGetValue(VirtualPath.Normalize(path), out var entry))
        {
            stream = new MemoryStream(entry.Buffer, 0, entry.Length, writable: false, publiclyVisible: false);
            return true;
        }
        stream = null;
        return false;
    }

    public void Dispose()
    {
        if (disposed)
            return;
        disposed = true;
        entries.Clear();
    }

    private void ThrowIfDisposed() => ObjectDisposedException.ThrowIf(disposed, this);
}

public sealed record BrowserPackageEntryDescriptor(string Path, long UncompressedSize);

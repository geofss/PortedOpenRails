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
            "import", cancellationToken, "./js/route-package-indexer.js?v=route-entry-worker-v4");
        var loaded = new Dictionary<string, (byte[] Buffer, int Length)>(StringComparer.OrdinalIgnoreCase);
        long totalBytes = 0;
        try
        {
            var descriptors = await module.InvokeAsync<BrowserPackageEntryDescriptor[]>(
                "listEntryDescriptors", cancellationToken, archiveId, profileId);
            // Thousands of individual JS/.NET calls made Demo Model 1 appear to
            // freeze after indexing. Read bounded batches through Blazor's optimized
            // byte[] interop path instead: 8 MiB per batch (or one larger entry),
            // at most 32 entries per call. This preserves per-entry CRC/size checks
            // in the JS archive reader while cutting thousands of interop calls to
            // a few dozen and returning control to the renderer between batches.
            const int maximumBatchBytes = 8 * 1024 * 1024;
            var descriptorIndex = 0;
            while (descriptorIndex < descriptors.Length)
            {
                cancellationToken.ThrowIfCancellationRequested();
                var batch = new List<BrowserPackageEntryDescriptor>(32);
                long batchBytes = 0;
                while (descriptorIndex < descriptors.Length && batch.Count < 32)
                {
                    var candidate = descriptors[descriptorIndex];
                    var path = VirtualPath.Normalize(candidate.Path);
                    if (candidate.UncompressedSize < 0 || candidate.UncompressedSize > MaximumEntryBytes)
                        throw new InvalidDataException($"Route package entry exceeds the supported size: {path}");
                    if (candidate.UncompressedSize > MaximumExpandedPackageBytes - totalBytes)
                        throw new InvalidDataException(
                            $"Expanded route package exceeds the {MaximumExpandedPackageBytes / (1024d * 1024 * 1024):N0} GiB browser compatibility budget.");

                    var candidateTransferBytes = checked(candidate.UncompressedSize + sizeof(int));
                    if (batch.Count > 0 && batchBytes + candidateTransferBytes > maximumBatchBytes)
                        break;
                    batch.Add(candidate);
                    batchBytes = checked(batchBytes + candidateTransferBytes);
                    descriptorIndex++;
                    // A single entry may exceed the normal batch target, but it is
                    // still bounded by MaximumEntryBytes and handled alone.
                    if (batchBytes > maximumBatchBytes)
                        break;
                }

                if (batch.Count == 0)
                    throw new InvalidDataException("The route archive index contains an entry that cannot be batched safely.");

                var paths = batch.Select(item => VirtualPath.Normalize(item.Path)).ToArray();
                var packed = await module.InvokeAsync<byte[]>(
                    "readEntryBatchBytes", cancellationToken, archiveId, paths, profileId,
                    MaximumEntryBytes, maximumBatchBytes);
                var offset = 0;
                foreach (var descriptor in batch)
                {
                    if (packed.Length - offset < sizeof(int))
                        throw new InvalidDataException("The route-entry batch ended before its length header.");
                    var length = System.Buffers.Binary.BinaryPrimitives.ReadInt32LittleEndian(
                        packed.AsSpan(offset, sizeof(int)));
                    offset += sizeof(int);
                    if (length < 0 || length != descriptor.UncompressedSize || length > packed.Length - offset)
                        throw new InvalidDataException($"Route package entry size did not match its indexed size: {descriptor.Path}");

                    var path = VirtualPath.Normalize(descriptor.Path);
                    var bytes = packed.AsSpan(offset, length).ToArray();
                    offset += length;
                    totalBytes = checked(totalBytes + bytes.LongLength);
                    if (!loaded.TryAdd(path, (bytes, bytes.Length)))
                        throw new InvalidDataException($"Duplicate virtual content path in staged archive: {path}");
                    progress?.Report((loaded.Count, descriptors.Length));
                }

                if (offset != packed.Length)
                    throw new InvalidDataException("The route-entry batch contained unexpected trailing bytes.");
                // Explicitly yield between batches so the browser can paint progress
                // and process input even while a large route is being materialized.
                await Task.Yield();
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

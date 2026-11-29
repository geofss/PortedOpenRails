using Microsoft.JSInterop;
using OpenRails.Web.Content;

namespace OpenRails.Web.Simulation;

/// <summary>
/// Exposes bounded reads from the active virtual route/package namespace to the browser audio decoder.
/// No host filesystem paths are accepted or exposed.
/// </summary>
public sealed class BrowserSoundAssetReader
{
    public const int MaximumAssetBytes = 64 * 1024 * 1024;
    private readonly IVirtualContentStore store;

    public BrowserSoundAssetReader(IVirtualContentStore store) =>
        this.store = store ?? throw new ArgumentNullException(nameof(store));

    [JSInvokable]
    public async Task<byte[]?> ReadAssetAsync(string path)
    {
        string normalized;
        try
        {
            normalized = VirtualPath.Normalize(path);
        }
        catch (ArgumentException)
        {
            return null;
        }

        if (!store.TryOpenRead(normalized, out var source) || source is null)
            return null;

        await using (source)
        using (var destination = new MemoryStream())
        {
            var buffer = new byte[64 * 1024];
            while (true)
            {
                var read = await source.ReadAsync(buffer);
                if (read == 0)
                    break;
                if (destination.Length + read > MaximumAssetBytes)
                    throw new InvalidDataException($"Sound asset exceeds the {MaximumAssetBytes}-byte browser decode limit: {normalized}");
                await destination.WriteAsync(buffer.AsMemory(0, read));
            }
            return destination.ToArray();
        }
    }
}

using OpenRails.Web.Content;

namespace OpenRails.Web.Parsing;

public sealed record LocomotiveSoundScriptAssetReference(
    string FileName,
    string AssetPath,
    bool Found,
    string? SourcePackage);

/// <summary>Resolves locomotive sound scripts using the upstream trainset-local then global sound lookup order.</summary>
public sealed class LocomotiveSoundScriptAssetLocator
{
    public IReadOnlyList<LocomotiveSoundScriptAssetReference> Locate(
        IVirtualContentStore store,
        string rollingStockPath,
        IReadOnlyList<string>? fileNames)
    {
        ArgumentNullException.ThrowIfNull(store);
        var sourcePath = VirtualPath.Normalize(rollingStockPath);
        var separator = sourcePath.LastIndexOf('/');
        var rollingStockDirectory = separator < 0 ? string.Empty : sourcePath[..separator];
        var result = new List<LocomotiveSoundScriptAssetReference>();

        foreach (var fileName in fileNames ?? Array.Empty<string>())
        {
            if (!TryNormalizeFileName(fileName, out var safeFileName))
                continue;

            var candidates = new[]
            {
                string.IsNullOrEmpty(rollingStockDirectory)
                    ? $"SOUND/{safeFileName}"
                    : $"{rollingStockDirectory}/SOUND/{safeFileName}",
                $"SOUND/{safeFileName}"
            };

            var resolved = candidates.Select(VirtualPath.Normalize).FirstOrDefault(store.Contains);
            var found = resolved is not null;
            var path = resolved ?? VirtualPath.Normalize(candidates[0]);
            var package = found && store is CompositeContentStore composite
                ? composite.GetSourcePackage(path)
                : null;
            result.Add(new LocomotiveSoundScriptAssetReference(safeFileName, path, found, package));
        }

        return Array.AsReadOnly(result.ToArray());
    }

    private static bool TryNormalizeFileName(string? value, out string normalized)
    {
        normalized = string.Empty;
        if (string.IsNullOrWhiteSpace(value))
            return false;

        var candidate = value.Trim().Replace('\\', '/');
        if (candidate.StartsWith('/') || candidate.Contains(':'))
            return false;
        var segments = candidate.Split('/');
        if (segments.Any(segment => string.IsNullOrWhiteSpace(segment) || segment is "." or ".."))
            return false;
        if (!candidate.EndsWith(".sms", StringComparison.OrdinalIgnoreCase))
            return false;

        normalized = string.Join('/', segments);
        return true;
    }
}

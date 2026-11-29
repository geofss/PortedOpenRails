using OpenRails.Web.Parsing;

namespace OpenRails.Web.Simulation;

public sealed record TimetableConsistResolutionResult(
    ConsistMetadata? Consist,
    IReadOnlyList<ConsistCarAssetReference> CarAssets,
    IReadOnlyList<string> Diagnostics)
{
    public bool IsRunnable => Consist is not null && Consist.Cars.Count > 0 &&
        Diagnostics.Count == 0;
}

/// <summary>
/// Resolves the native timetable #consist expression. Each '+'-separated component
/// references a .con consist; '$reverse' reverses only that component.
/// </summary>
public sealed class TimetableConsistResolver
{
    public TimetableConsistResolutionResult Resolve(
        string expression,
        IReadOnlyList<ConsistMetadata> catalog,
        IReadOnlyList<ConsistCarAssetReference> assets)
    {
        ArgumentNullException.ThrowIfNull(catalog);
        ArgumentNullException.ThrowIfNull(assets);
        var diagnostics = new List<string>();
        if (string.IsNullOrWhiteSpace(expression))
            return new(null, Array.Empty<ConsistCarAssetReference>(),
                new[] { "The timetable #consist value is empty." });

        var components = SplitComponents(expression);
        if (components.Count == 0)
            return new(null, Array.Empty<ConsistCarAssetReference>(),
                new[] { $"The timetable #consist expression '{expression}' contains no components." });

        var resolved = new List<(ConsistMetadata Source, bool Reverse)>();
        foreach (var component in components)
        {
            var token = component.Trim();
            var reverse = token.EndsWith("$reverse", StringComparison.OrdinalIgnoreCase);
            if (reverse)
                token = token[..^"$reverse".Length].Trim();
            if (token.Length >= 2 && token[0] == '<' && token[^1] == '>')
                token = token[1..^1].Trim();
            if (token.Length == 0)
            {
                diagnostics.Add($"The timetable #consist expression '{expression}' contains an empty consist component.");
                continue;
            }

            var fileToken = Path.GetFileNameWithoutExtension(token);
            var source = catalog.FirstOrDefault(consist =>
                string.Equals(consist.Name, token, StringComparison.OrdinalIgnoreCase) ||
                string.Equals(Path.GetFileNameWithoutExtension(consist.SourcePath), fileToken,
                    StringComparison.OrdinalIgnoreCase));
            if (source is null)
                diagnostics.Add($"Timetable consist component '{token}' was not found in the imported .con catalog.");
            else
                resolved.Add((source, reverse));
        }

        if (diagnostics.Count > 0 || resolved.Count == 0)
            return new(null, Array.Empty<ConsistCarAssetReference>(), Array.AsReadOnly(diagnostics.ToArray()));

        var combinedName = expression.Trim();
        var combinedCars = new List<ConsistCar>();
        var combinedAssets = new List<ConsistCarAssetReference>();
        var nextUid = 1;
        foreach (var (source, reverse) in resolved)
        {
            var sourceCars = reverse ? source.Cars.Reverse() : source.Cars;
            foreach (var sourceCar in sourceCars)
            {
                var uid = nextUid++;
                combinedCars.Add(sourceCar with
                {
                    Uid = uid,
                    Flipped = reverse ? !sourceCar.Flipped : sourceCar.Flipped
                });

                var sourceAsset = assets.FirstOrDefault(asset =>
                    string.Equals(asset.ConsistName, source.Name, StringComparison.OrdinalIgnoreCase) &&
                    asset.Uid == sourceCar.Uid &&
                    string.Equals(asset.CarName, sourceCar.Name, StringComparison.OrdinalIgnoreCase));
                if (sourceAsset is not null)
                    combinedAssets.Add(sourceAsset with { ConsistName = combinedName, Uid = uid });
            }
        }

        if (combinedCars.Count == 0)
            return new(null, Array.Empty<ConsistCarAssetReference>(),
                new[] { $"The timetable #consist expression '{expression}' resolved no vehicle entries." });

        var sourceConsists = resolved.Select(item => item.Source).ToArray();
        var combined = new ConsistMetadata(
            combinedName,
            Array.AsReadOnly(combinedCars.ToArray()),
            string.Join(" + ", sourceConsists.Select(source => source.SourcePath)),
            sourceConsists.Min(source => source.Durability),
            sourceConsists.Select(source => source.MaxVelocity).FirstOrDefault(limit => limit is not null),
            sourceConsists.Select(source => source.TrainControlSystemParametersFile)
                .Distinct(StringComparer.OrdinalIgnoreCase).Count() == 1
                    ? sourceConsists[0].TrainControlSystemParametersFile : null,
            Serial: 1,
            NextWagonUid: nextUid);

        return new(combined, Array.AsReadOnly(combinedAssets.ToArray()), Array.Empty<string>());
    }

    private static IReadOnlyList<string> SplitComponents(string expression)
    {
        var result = new List<string>();
        var depth = 0;
        var start = 0;
        for (var index = 0; index < expression.Length; index++)
        {
            if (expression[index] == '<')
                depth++;
            else if (expression[index] == '>' && depth > 0)
                depth--;
            else if (expression[index] == '+' && depth == 0)
            {
                result.Add(expression[start..index]);
                start = index + 1;
            }
        }
        result.Add(expression[start..]);
        return result;
    }
}

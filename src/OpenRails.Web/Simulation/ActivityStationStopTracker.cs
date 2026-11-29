using OpenRails.Web.Parsing;

namespace OpenRails.Web.Simulation;

public sealed record ActivityStationStopProgress(int TotalStops, int VisitedStops,
    bool StationStopReached, bool AllStopsCompleted, bool PathTraceComplete);

/// <summary>Portable station-progress state for activity save/resume.</summary>
public sealed record ActivityStationStopTrackerSnapshot(string PathIdentity, IReadOnlyList<int> VisitedNodeIndices);

public sealed class ActivityStationStopTracker
{
    public const double DefaultStopRadiusMeters = 40;
    public const double StoppedSpeedMetersPerSecond = 0.1;
    private readonly (int NodeIndex, int TileX, int TileZ, double X, double Z)[] stops;
    private readonly HashSet<int> visited = [];
    private readonly bool pathTraceComplete;\n    private readonly string pathIdentity;

    public int TotalStops => stops.Length;
    public int VisitedStops => visited.Count;
    public bool AllStopsCompleted => pathTraceComplete && stops.Length > 0 && visited.Count == stops.Length;
    public bool PathTraceComplete => pathTraceComplete;
    public double StopRadiusMeters { get; }

    public ActivityStationStopTracker(RoutePathDefinition path, double stopRadiusMeters = DefaultStopRadiusMeters)
    {
        ArgumentNullException.ThrowIfNull(path);
        if (!double.IsFinite(stopRadiusMeters) || stopRadiusMeters <= 0)
            throw new ArgumentOutOfRangeException(nameof(stopRadiusMeters));
        StopRadiusMeters = stopRadiusMeters;
        pathIdentity = CreatePathIdentity(path);
        var trace = path.TraceMainRoute();
        pathTraceComplete = trace.IsComplete;
        stops = trace.NodeIndices
            .Where(index => path.Nodes[index].IsWaitingPoint && path.Nodes[index].FromPdpIndex < path.TrackPoints.Count)
            .Select(index =>
            {
                var point = path.TrackPoints[(int)path.Nodes[index].FromPdpIndex];
                return (index, point.TileX, point.TileZ, (double)point.X, (double)point.Z);
            }).ToArray();
    }

    /// <summary>Captures visited stops in stable route-node order.</summary>
    public ActivityStationStopTrackerSnapshot CaptureState() =>
        new(pathIdentity, stops.Where(stop => visited.Contains(stop.NodeIndex))
            .Select(stop => stop.NodeIndex).ToArray());

    /// <summary>Restores progress only when the snapshot belongs to this exact path and its stops are valid.</summary>
    public void RestoreState(ActivityStationStopTrackerSnapshot snapshot)
    {
        ArgumentNullException.ThrowIfNull(snapshot);
        ArgumentNullException.ThrowIfNull(snapshot.VisitedNodeIndices);
        if (!string.Equals(snapshot.PathIdentity, pathIdentity, StringComparison.Ordinal))
            throw new ArgumentException("Activity station progress belongs to a different path.", nameof(snapshot));
        var validNodeIndices = stops.Select(stop => stop.NodeIndex).ToHashSet();
        var requested = snapshot.VisitedNodeIndices;
        if (requested.Any(index => !validNodeIndices.Contains(index)) ||
            requested.Distinct().Count() != requested.Count)
            throw new ArgumentException("Activity station progress contains invalid or duplicate stop indices.", nameof(snapshot));
        // A path-order prefix is required: later stops cannot be restored as visited while an earlier stop is missing.
        var restored = requested.ToHashSet();
        var prefixLength = stops.TakeWhile(stop => restored.Contains(stop.NodeIndex)).Count();
        if (restored.Count != prefixLength)
            throw new ArgumentException("Activity station progress must be a contiguous path-order prefix.", nameof(snapshot));
        visited.Clear();
        foreach (var index in requested)
            visited.Add(index);
    }

    private static string CreatePathIdentity(RoutePathDefinition path)
    {
        var points = string.Join(";", path.TrackPoints.Select(point =>
            $"{point.TileX}:{point.TileZ}:{point.X:R}:{point.Y:R}:{point.Z:R}"));
        var nodes = string.Join(";", path.Nodes.Select(node =>
            $"{node.FromPdpIndex}:{node.NextNodeIndex}:{node.AlternateNodeIndex}"));
        return $"{path.FilePath}|{path.Name}|{path.StartName}|{path.EndName}|{path.Direction}|{nodes}|{points}";
    }

    public ActivityStationStopProgress Advance(int tileX, int tileZ, double x, double z, double speedMetersPerSecond)
    {
        if (!double.IsFinite(x) || !double.IsFinite(z) || !double.IsFinite(speedMetersPerSecond))
            throw new ArgumentOutOfRangeException(nameof(x), "Activity station position and speed must be finite.");
        var reached = false;
        if (Math.Abs(speedMetersPerSecond) <= StoppedSpeedMetersPerSecond)
        {
            // AllStops is a path-order condition, not a set of stations visited
            // in any order. A train cannot satisfy a skipped earlier stop by
            // stopping at a later waiting point first.
            var nextStopIndex = Array.FindIndex(stops, stop => !visited.Contains(stop.NodeIndex));
            if (nextStopIndex >= 0)
            {
                var nextStop = stops[nextStopIndex];
                var dx = x - nextStop.X;
                var dz = z - nextStop.Z;
                if (nextStop.TileX != tileX || nextStop.TileZ != tileZ)
                    return new ActivityStationStopProgress(TotalStops, VisitedStops, false, AllStopsCompleted, PathTraceComplete);
                if (HorizontalDistance(dx, dz) <= StopRadiusMeters)
                {
                    visited.Add(nextStop.NodeIndex);
                    reached = true;
                }
            }
        }
        return new ActivityStationStopProgress(TotalStops, VisitedStops, reached, AllStopsCompleted, PathTraceComplete);
    }

    private static double HorizontalDistance(double x, double z)
    {
        var absoluteX = Math.Abs(x);
        var absoluteZ = Math.Abs(z);
        var maximum = Math.Max(absoluteX, absoluteZ);
        if (maximum == 0)
            return 0;
        if (!double.IsFinite(maximum))
            return double.PositiveInfinity;
        var minimum = Math.Min(absoluteX, absoluteZ);
        var ratio = minimum / maximum;
        return maximum * Math.Sqrt(1 + ratio * ratio);
    }
}

namespace OpenRails.Web.Simulation;

/// <summary>
/// Ranks connected TDB vector paths by proximity to the route's declared MSTS
/// RouteStart coordinate. Both vector endpoints are considered because the
/// route start may point at either end of a stored vector.
/// </summary>
public sealed class RouteStartVectorSelector
{
    public IReadOnlyList<TrackVectorPath> SelectNearest(
        TrackNetwork network,
        OpenRails.Web.Parsing.RouteStartCoordinates routeStart,
        int maximumResults = 100)
    {
        ArgumentNullException.ThrowIfNull(network);
        ArgumentNullException.ThrowIfNull(routeStart);
        if (maximumResults <= 0)
            throw new ArgumentOutOfRangeException(nameof(maximumResults));
        ValidateRouteStart(routeStart);

        var targetX = routeStart.TileX * TrackNetworkBuilder.TileSizeMeters + routeStart.X;
        var targetZ = routeStart.TileZ * TrackNetworkBuilder.TileSizeMeters + routeStart.Z;

        return SelectTopNearest(
            network.VectorPaths,
            path => path.ConnectedNodeIndices.Count == 2,
            path => DistanceToRouteStart(path, targetX, targetZ),
            maximumResults);
    }

    /// <summary>Ranks TDB vectors by proximity to the first point of a native .pat path.</summary>
    public IReadOnlyList<TrackVectorPath> SelectNearest(
        TrackNetwork network,
        OpenRails.Web.Parsing.RoutePathPoint pathStart,
        int maximumResults = 100)
    {
        ArgumentNullException.ThrowIfNull(network);
        ArgumentNullException.ThrowIfNull(pathStart);
        if (maximumResults <= 0)
            throw new ArgumentOutOfRangeException(nameof(maximumResults));
        var (targetX, targetZ) = GetWorldPosition(pathStart);
        return SelectTopNearest(
            network.VectorPaths,
            path => path.ConnectedNodeIndices.Count == 2,
            path => DistanceToStart(path, targetX, targetZ),
            maximumResults);
    }

    private readonly record struct RankedPath(
        TrackVectorPath Path,
        double Distance,
        double Length,
        int OriginalIndex);

    /// <summary>
    /// Keeps only the best K candidates while scanning the network once.
    /// This changes route-start selection from sorting every vector (O(N log N))
    /// to bounded O(N log K) work, with the same distance/length/source-order ranking.
    /// </summary>
    private static IReadOnlyList<TrackVectorPath> SelectTopNearest(
        IReadOnlyList<TrackVectorPath> paths,
        Func<TrackVectorPath, bool> predicate,
        Func<TrackVectorPath, double> distanceSelector,
        int maximumResults)
    {
        var worstFirst = Comparer<RankedPath>.Create(static (left, right) =>
        {
            var comparison = right.Distance.CompareTo(left.Distance);
            if (comparison != 0) return comparison;
            comparison = left.Length.CompareTo(right.Length);
            if (comparison != 0) return comparison;
            return right.OriginalIndex.CompareTo(left.OriginalIndex);
        });
        var candidates = new PriorityQueue<RankedPath, RankedPath>(worstFirst);

        for (var index = 0; index < paths.Count; index++)
        {
            var path = paths[index];
            if (!predicate(path))
                continue;

            var candidate = new RankedPath(path, distanceSelector(path), path.LengthMeters, index);
            candidates.Enqueue(candidate, candidate);
            if (candidates.Count > maximumResults)
                candidates.Dequeue();
        }

        var ordered = candidates.UnorderedItems
            .Select(item => item.Element)
            .OrderBy(candidate => candidate.Distance)
            .ThenByDescending(candidate => candidate.Length)
            .ThenBy(candidate => candidate.OriginalIndex)
            .Select(candidate => candidate.Path)
            .ToArray();
        return Array.AsReadOnly(ordered);
    }

    /// <summary>Determines which TDB endpoint matches a native .pat path start.</summary>
    public bool IsStartReversed(TrackVectorPath path, OpenRails.Web.Parsing.RoutePathPoint pathStart)
    {
        ArgumentNullException.ThrowIfNull(path);
        ArgumentNullException.ThrowIfNull(pathStart);
        var (targetX, targetZ) = GetWorldPosition(pathStart);
        var first = path.Sections.FirstOrDefault()?.Start;
        var end = path.EndPosition;
        if (first is null || end is null)
            return false;
        return HorizontalDistance(end.X, end.Z, targetX, targetZ) <
            HorizontalDistance(first.X, first.Z, targetX, targetZ);
    }

    /// <summary>Returns the nearest endpoint offset from a .pat path start, in metres.</summary>
    public double DistanceToStart(TrackVectorPath path, OpenRails.Web.Parsing.RoutePathPoint pathStart)
    {
        ArgumentNullException.ThrowIfNull(path);
        ArgumentNullException.ThrowIfNull(pathStart);
        var (targetX, targetZ) = GetWorldPosition(pathStart);
        return DistanceToStart(path, targetX, targetZ);
    }

    private static (double X, double Z) GetWorldPosition(OpenRails.Web.Parsing.RoutePathPoint point)
    {
        var x = point.TileX * TrackNetworkBuilder.TileSizeMeters + point.X;
        var z = point.TileZ * TrackNetworkBuilder.TileSizeMeters + point.Z;
        if (!float.IsFinite(point.X) || !float.IsFinite(point.Z) ||
            !double.IsFinite(x) || !double.IsFinite(z))
            throw new ArgumentOutOfRangeException(nameof(point),
                "Path start coordinates must be finite and representable in world space.");
        return (x, z);
    }

    private static double DistanceToStart(TrackVectorPath path, double targetX, double targetZ)
    {
        var first = path.Sections.FirstOrDefault()?.Start;
        var end = path.EndPosition;
        var firstDistance = first is null ? double.PositiveInfinity :
            HorizontalDistance(first.X, first.Z, targetX, targetZ);
        var endDistance = end is null ? double.PositiveInfinity :
            HorizontalDistance(end.X, end.Z, targetX, targetZ);
        return Math.Min(firstDistance, endDistance);
    }

    public bool IsStartReversed(TrackVectorPath path, OpenRails.Web.Parsing.RouteStartCoordinates routeStart)
    {
        ArgumentNullException.ThrowIfNull(path);
        ArgumentNullException.ThrowIfNull(routeStart);
        ValidateRouteStart(routeStart);
        var targetX = routeStart.TileX * TrackNetworkBuilder.TileSizeMeters + routeStart.X;
        var targetZ = routeStart.TileZ * TrackNetworkBuilder.TileSizeMeters + routeStart.Z;
        var first = path.Sections.FirstOrDefault()?.Start;
        var end = path.EndPosition;
        if (first is null || end is null)
            return false;

        return HorizontalDistance(end.X, end.Z, targetX, targetZ) <
            HorizontalDistance(first.X, first.Z, targetX, targetZ);
    }

    private static void ValidateRouteStart(OpenRails.Web.Parsing.RouteStartCoordinates routeStart)
    {
        var targetX = routeStart.TileX * TrackNetworkBuilder.TileSizeMeters + routeStart.X;
        var targetZ = routeStart.TileZ * TrackNetworkBuilder.TileSizeMeters + routeStart.Z;
        if (!double.IsFinite(routeStart.TileX) || !double.IsFinite(routeStart.TileZ) ||
            !double.IsFinite(routeStart.X) || !double.IsFinite(routeStart.Z) ||
            !double.IsFinite(targetX) || !double.IsFinite(targetZ))
            throw new ArgumentOutOfRangeException(nameof(routeStart),
                "RouteStart coordinates must be finite and representable in world space.");
    }

    private static double DistanceToRouteStart(TrackVectorPath path, double targetX, double targetZ)
    {
        var first = path.Sections.FirstOrDefault()?.Start;
        var end = path.EndPosition;
        var firstDistance = first is null
            ? double.PositiveInfinity
            : HorizontalDistance(first.X, first.Z, targetX, targetZ);
        var endDistance = end is null
            ? double.PositiveInfinity
            : HorizontalDistance(end.X, end.Z, targetX, targetZ);
        return Math.Min(firstDistance, endDistance);
    }

    private static double HorizontalDistance(double x1, double z1, double x2, double z2)
    {
        var dx = x1 - x2;
        var dz = z1 - z2;
        return Math.Sqrt(dx * dx + dz * dz);
    }
}

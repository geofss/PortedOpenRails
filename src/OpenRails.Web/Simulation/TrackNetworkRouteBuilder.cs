using System.Runtime.CompilerServices;

namespace OpenRails.Web.Simulation;

/// <summary>
/// A directed view of one original TDB vector node. Forward follows the
/// vector-section order; reverse traverses the same source geometry backwards.
/// </summary>
public sealed record TrackNetworkRouteSegment(TrackVectorPath Path, bool IsReversed)
{
    public int EntryNodeIndex => IsReversed
        ? Path.ConnectedNodeIndices[1]
        : Path.ConnectedNodeIndices[0];

    public int ExitNodeIndex => IsReversed
        ? Path.ConnectedNodeIndices[0]
        : Path.ConnectedNodeIndices[1];

    public double LengthMeters => Path.LengthMeters;
}

public sealed record TrackNetworkRoute(
    IReadOnlyList<TrackNetworkRouteSegment> Segments,
    IReadOnlyList<string> Diagnostics,
    double LengthMeters,
    int? PendingJunctionNodeIndex = null)
{
    /// <summary>
    /// True only when the selected traversal has a usable extent and no unresolved
    /// junction, geometry gap, or traversal safety-limit diagnostic. A previewable
    /// partial route is not automatically safe to expose as a drivable route.
    /// </summary>
    public bool IsDriveReady => Segments.Count > 0 &&
        double.IsFinite(LengthMeters) && LengthMeters > 0 &&
        PendingJunctionNodeIndex is null && Diagnostics.Count == 0;
}

/// <summary>
/// Follows connected vector nodes through TDB pins instead of treating each
/// TrVectorNode as an unrelated route. At junctions, continuation is selected
/// by the closest known endpoint geometry. Optional browser auto-selection resolves
/// geometric ties in favor of the longest equally close continuation.
/// </summary>
public sealed class TrackNetworkRouteBuilder
{
    private const double GeometryTieToleranceMeters = 0.25;

    public TrackNetworkRoute Build(
        TrackNetwork network,
        uint startingTrackNodeIndex,
        int maximumSegments = 100_000,
        bool startReversed = false,
        uint? preferredNextTrackNodeIndex = null,
        IReadOnlyDictionary<int, uint>? preferredNextTrackNodeIndices = null,
        bool autoResolveGeometricJunctionTies = false)
    {
        ArgumentNullException.ThrowIfNull(network);
        if (maximumSegments <= 0)
            throw new ArgumentOutOfRangeException(nameof(maximumSegments));
        // Activity path matching may test several nearby TDB vectors. Rebuilding
        // these maps for every candidate made route resolution O(candidates × network).
        var networkIndex = NetworkIndexes.GetValue(network, static value => new NetworkIndex(value));
        var byNode = networkIndex.ByNode;
        var pathsByConnectedNode = networkIndex.PathsByConnectedNode;
        if (!byNode.TryGetValue(startingTrackNodeIndex, out var first))
            throw new ArgumentException(
                $"TrackNode {startingTrackNodeIndex} is not a vector path in this network.",
                nameof(startingTrackNodeIndex));
        if (first.ConnectedNodeIndices.Count != 2)
            throw new InvalidDataException(
                $"TrackNode {startingTrackNodeIndex} does not have two connected endpoints.");

        var segments = new List<TrackNetworkRouteSegment>
        {
            new(first, IsReversed: startReversed)
        };
        var diagnostics = new List<string>();
        var visited = new HashSet<uint> { first.TrackNodeIndex };
        var currentNode = segments[0].ExitNodeIndex;
        var currentPosition = GetEndPosition(first, startReversed);
        var isFirstJunction = true;
        int? pendingJunctionNodeIndex = null;

        while (segments.Count < maximumSegments)
        {
            IEnumerable<TrackVectorPath> connectedPaths =
                pathsByConnectedNode.TryGetValue(currentNode, out var adjacentPaths)
                    ? adjacentPaths
                    : Array.Empty<TrackVectorPath>();
            var candidates = connectedPaths
                .Where(path => !visited.Contains(path.TrackNodeIndex))
                .Select(path =>
                {
                    var reversed = path.ConnectedNodeIndices[1] == currentNode;
                    var start = GetStartPosition(path, reversed);
                    var gap = currentPosition is null || start is null
                        ? double.PositiveInfinity
                        : Distance(currentPosition, start);
                    return (Path: path, Reversed: reversed, Gap: gap);
                })
                .OrderBy(candidate => candidate.Gap)
                .ThenBy(candidate => candidate.Path.TrackNodeIndex)
                .ToArray();

            if (candidates.Length == 0)
                break;

            var preferredSelectedAtThisJunction = false;
            uint? preferredNodeAtJunction = null;
            if (preferredNextTrackNodeIndices is not null &&
                preferredNextTrackNodeIndices.TryGetValue(currentNode, out var selectedNode))
            {
                preferredNodeAtJunction = selectedNode;
            }
            else if (isFirstJunction)
            {
                preferredNodeAtJunction = preferredNextTrackNodeIndex;
            }

            if (preferredNodeAtJunction is { } preferredNode)
            {
                var preferredIndex = Array.FindIndex(candidates,
                    candidate => candidate.Path.TrackNodeIndex == preferredNode);
                if (preferredIndex < 0)
                {
                    pendingJunctionNodeIndex = currentNode;
                    diagnostics.Add(
                        $"Route traversal stopped at junction node {currentNode}: selected vector " +
                        $"{preferredNode} is not a connected, unvisited continuation.");
                    break;
                }

                var preferred = candidates[preferredIndex];
                candidates = new[] { preferred }
                    .Concat(candidates.Where((_, index) => index != preferredIndex))
                    .ToArray();
                preferredSelectedAtThisJunction = true;
            }
            isFirstJunction = false;

            // Every competing branch must have usable endpoint geometry.
            // Checking only the two nearest candidates would silently ignore a
            // third branch whose distance is unknown.
            var geometryCannotDisambiguate = candidates.Length > 1 &&
                candidates.Any(candidate => !double.IsFinite(candidate.Gap));
            var geometryIsTied = candidates.Length > 1 &&
                double.IsFinite(candidates[0].Gap) &&
                double.IsFinite(candidates[1].Gap) &&
                Math.Abs(candidates[1].Gap - candidates[0].Gap) <= GeometryTieToleranceMeters;

            if (!preferredSelectedAtThisJunction && autoResolveGeometricJunctionTies &&
                !geometryCannotDisambiguate && geometryIsTied)
            {
                // At a geometrically coincident switch, prefer the substantial
                // continuation over a short turnout. Strict mode remains the default.
                var equallyCloseCandidates = candidates
                    .Where(candidate => Math.Abs(candidate.Gap - candidates[0].Gap) <= GeometryTieToleranceMeters)
                    .ToArray();
                var automaticChoice = equallyCloseCandidates
                    .OrderByDescending(candidate => candidate.Path.LengthMeters)
                    .ThenBy(candidate => candidate.Gap)
                    .ThenBy(candidate => candidate.Path.TrackNodeIndex)
                    .First();
                candidates = new[] { automaticChoice }
                    .Concat(candidates.Where(candidate => candidate.Path.TrackNodeIndex != automaticChoice.Path.TrackNodeIndex))
                    .ToArray();
                preferredSelectedAtThisJunction = true;
            }

            if (!preferredSelectedAtThisJunction && (geometryCannotDisambiguate || geometryIsTied))
            {
                pendingJunctionNodeIndex = currentNode;
                var reason = geometryCannotDisambiguate
                    ? "endpoint geometry is unavailable for at least one branch"
                    : "endpoint geometry is equally close";
                diagnostics.Add(
                    $"Route traversal stopped at junction node {currentNode}: " +
                    $"continuation is ambiguous between vector nodes " +
                    $"{candidates[0].Path.TrackNodeIndex} and {candidates[1].Path.TrackNodeIndex} " +
                    $"because {reason}.");
                break;
            }

            var next = candidates[0];
            if (!preferredSelectedAtThisJunction && !double.IsFinite(next.Gap))
            {
                pendingJunctionNodeIndex = currentNode;
                diagnostics.Add(
                    $"Route traversal stopped at junction node {currentNode}: the only available continuation " +
                    $"vector {next.Path.TrackNodeIndex} has no usable endpoint geometry.");
                break;
            }
            if (double.IsFinite(next.Gap) && next.Gap > 25)
            {
                diagnostics.Add(
                    $"Route traversal stopped at node {currentNode}: nearest connected vector " +
                    $"{next.Path.TrackNodeIndex} has a {next.Gap:N1} m geometry gap.");
                break;
            }

            var segment = new TrackNetworkRouteSegment(next.Path, next.Reversed);
            segments.Add(segment);
            visited.Add(next.Path.TrackNodeIndex);
            currentNode = segment.ExitNodeIndex;
            currentPosition = GetEndPosition(next.Path, next.Reversed);
        }

        if (segments.Count == maximumSegments &&
            network.VectorPaths.Any(path => !visited.Contains(path.TrackNodeIndex) &&
                path.ConnectedNodeIndices.Count == 2 &&
                path.ConnectedNodeIndices.Contains(currentNode)))
            diagnostics.Add($"Route traversal reached the safety limit of {maximumSegments} vector nodes.");

        var length = segments.Sum(segment => segment.LengthMeters);
        if (!double.IsFinite(length) || length <= 0)
            throw new InvalidDataException("Connected route length exceeded the finite world-distance range.");
        return new TrackNetworkRoute(
            Array.AsReadOnly(segments.ToArray()),
            Array.AsReadOnly(diagnostics.ToArray()),
            length,
            pendingJunctionNodeIndex);
    }

    private static readonly ConditionalWeakTable<TrackNetwork, NetworkIndex> NetworkIndexes = new();

    private sealed class NetworkIndex
    {
        public IReadOnlyDictionary<uint, TrackVectorPath> ByNode { get; }
        public IReadOnlyDictionary<int, TrackVectorPath[]> PathsByConnectedNode { get; }

        public NetworkIndex(TrackNetwork network)
        {
            var paths = network.VectorPaths;
            if (paths.Any(path => path is null ||
                !double.IsFinite(path.LengthMeters) || path.LengthMeters <= 0))
                throw new InvalidDataException("Track network contains a vector path with invalid length metadata.");

            ByNode = paths.ToDictionary(path => path.TrackNodeIndex);
            PathsByConnectedNode = paths
                .Where(path => path.ConnectedNodeIndices.Count == 2)
                .SelectMany(path => path.ConnectedNodeIndices.Distinct()
                    .Select(nodeIndex => (NodeIndex: nodeIndex, Path: path)))
                .GroupBy(item => item.NodeIndex)
                .ToDictionary(group => group.Key, group => group.Select(item => item.Path).ToArray());
        }
    }

    private static TrackWorldPosition? GetStartPosition(TrackVectorPath path, bool reversed) =>
        reversed ? path.EndPosition : path.Sections.FirstOrDefault()?.Start;

    private static TrackWorldPosition? GetEndPosition(TrackVectorPath path, bool reversed) =>
        reversed ? path.Sections.FirstOrDefault()?.Start : path.EndPosition;

    private static double Distance(TrackWorldPosition a, TrackWorldPosition b)
    {
        var x = a.X - b.X;
        var y = a.Y - b.Y;
        var z = a.Z - b.Z;
        return Math.Sqrt(x * x + y * y + z * z);
    }
}

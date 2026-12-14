using System.Diagnostics;
using OpenRails.Web.Content;
using OpenRails.Web.Simulation;

namespace OpenRails.Web.Parsing;

/// <summary>
/// Loads the connected route-data vertical slice from an imported MSTS/Open Rails
/// content namespace: TRK metadata, TDB topology, TSECTION geometry, and terrain tiles.
/// </summary>
public sealed class RouteLoader
{
    private static T Measure<T>(string stage, Func<T> operation)
    {
        Console.WriteLine($"[route-load] BEGIN {stage}");
        var timer = Stopwatch.StartNew();
        try
        {
            var result = operation();
            timer.Stop();
            Console.WriteLine($"[route-load] {stage}: {timer.Elapsed.TotalMilliseconds:F1} ms");
            return result;
        }
        catch (Exception exception)
        {
            timer.Stop();
            Console.Error.WriteLine($"[route-load] {stage} failed after {timer.Elapsed.TotalMilliseconds:F1} ms: {exception.GetType().Name}");
            throw;
        }
    }

    /// <summary>
    /// Loads structural route data in cooperative browser-sized phases. Each phase
    /// yields back to the WebAssembly event loop so launcher input and painting can
    /// proceed between expensive operations. Cancellation is checked at every phase.
    /// Individual parsers remain synchronous; this is cooperative scheduling, not a
    /// claim that the work runs on a separate CPU thread.
    /// </summary>
    public async Task<RouteLoadResult> LoadAsync(
        IVirtualContentStore store,
        string routeFilePath,
        RouteMetadata metadata,
        RouteLoadOptions? options = null,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(store);
        ArgumentNullException.ThrowIfNull(metadata);
        options ??= RouteLoadOptions.Eager;

        async Task YieldPhaseAsync()
        {
            cancellationToken.ThrowIfCancellationRequested();
            await Task.Yield();
            cancellationToken.ThrowIfCancellationRequested();
        }

        await YieldPhaseAsync();
        var assets = Measure("asset discovery", () => new RouteAssetLocator().Locate(store, routeFilePath, metadata));
        await YieldPhaseAsync();
        var database = Measure("TDB parse and validation", () => new TrackDatabaseReader().Read(store, assets.TrackDatabasePath));
        await YieldPhaseAsync();
        var geometryReader = new TrackSectionGeometryReader();
        var globalSections = Measure("global TSECTION parse", () => geometryReader.ReadGlobal(store, assets.GlobalTrackSectionsPath));
        await YieldPhaseAsync();
        var routeSections = assets.RouteTrackSectionsPath is null
            ? null
            : Measure("route TSECTION parse", () => geometryReader.ReadRouteSections(store, assets.RouteTrackSectionsPath));
        await YieldPhaseAsync();
        var network = Measure("track network build", () => new TrackNetworkBuilder().Build(database, globalSections, routeSections));
        await YieldPhaseAsync();
        var signalConfigurationPath = SignalConfigurationLocator.FindForRoute(store.Paths, assets.RouteRoot);
        var signalConfiguration = signalConfigurationPath is null
            ? null
            : Measure("signal configuration parse", () => new SignalConfigurationReader().Read(store, signalConfigurationPath));
        await YieldPhaseAsync();
        var signalScripts = signalConfiguration is null ? null : Measure("signal script library parse", () => new SignalScriptLibraryReader().Read(store, assets.RouteRoot, signalConfiguration));
        await YieldPhaseAsync();
        var signalling = Measure("signal network build", () => new SignalNetworkBuilder().Build(database, network, signalConfiguration));
        await YieldPhaseAsync();
        var trackItemPlacements = Measure("track item placement build", () => new RouteTrackItemPlacementBuilder().Build(network));
        await YieldPhaseAsync();
        var terrainTiles = Measure("terrain tile discovery", () => new RouteTerrainTileLocator().Locate(store, assets.RouteRoot, network));
        await YieldPhaseAsync();
        var trackShapeAssets = Measure("track shape discovery", () => new TrackShapeAssetLocator().Locate(store, assets.RouteRoot, network));
        await YieldPhaseAsync();
        var trackShapeMeshes = options.LoadTrackShapeMeshes
            ? Measure("track shape mesh and texture loading", () => new RouteTrackShapeMeshLoader().Load(store, assets.RouteRoot, trackShapeAssets, options.MaximumTrackShapeTextureBytes))
            : new RouteTrackShapeMeshLoadResult(
                Array.Empty<TrackShapeAssetMesh>(), trackShapeAssets.Missing,
                Array.Empty<RouteTrackShapeMeshIssue>(),
                new TrackShapeTextureAssetDiscovery(Array.Empty<TrackShapeTextureAssetReference>(), Array.Empty<TrackShapeTextureAssetIssue>()),
                new TrackShapeTextureAssetLoadResult(Array.Empty<LoadedTrackShapeTexture>(), Array.Empty<TrackShapeTextureAssetIssue>(), Array.Empty<TrackShapeTextureLoadIssue>()));
        await YieldPhaseAsync();
        var trackShapePlacements = Measure("track shape placement build", () => new TrackShapePlacementBuilder().Build(network, trackShapeMeshes.LoadedMeshes));
        await YieldPhaseAsync();
        var worldTiles = Measure("WORLD tile discovery", () => new RouteWorldTileLocator().Locate(store, assets.RouteRoot, network));
        await YieldPhaseAsync();
        var terrainMeshes = options.LoadTerrainMeshes
            ? Measure("terrain mesh loading", () => new RouteTerrainMeshLoader().Load(store, terrainTiles))
            : new RouteTerrainMeshLoadResult(Array.Empty<TerrainTileContent>(), Array.Empty<LoadedRouteTerrainTileMesh>(), terrainTiles.Missing, Array.Empty<RouteTerrainTileIssue>());
        await YieldPhaseAsync();
        var terrainTextureAssets = options.LoadTerrainTextures
            ? Measure("terrain texture discovery", () => new TerrainTextureAssetLocator().Locate(store, assets.RouteRoot, terrainMeshes.LoadedTiles))
            : new TerrainTextureAssetDiscovery(Array.Empty<TerrainTextureAssetReference>(), Array.Empty<TerrainTextureAssetIssue>());
        await YieldPhaseAsync();
        var terrainTextures = options.LoadTerrainTextures
            ? Measure("terrain texture loading", () => new TerrainTextureAssetLoader().Load(store, terrainTextureAssets))
            : new TerrainTextureAssetLoadResult(Array.Empty<LoadedTerrainTextureAsset>(), terrainTextureAssets.Missing, Array.Empty<TerrainTextureLoadIssue>());
        await YieldPhaseAsync();
        var worldScenery = options.LoadWorldScenery
            ? Measure("WORLD scenery loading", () => new RouteWorldSceneryLoader().Load(store, assets.RouteRoot, worldTiles))
            : new RouteWorldSceneryLoadResult(Array.Empty<LoadedWorldSceneryTile>(), worldTiles.Missing, Array.Empty<RouteWorldSceneryIssue>());
        await YieldPhaseAsync();
        var validation = Measure("route validation report", () => RouteValidationReport.Build(database, network, terrainTiles, terrainMeshes, trackShapeAssets, trackShapeMeshes, worldTiles, worldScenery, terrainTextures, trackItemPlacements));
        Console.WriteLine($"[route-load] inventory: nodes={database.EnumerateNodes().Count()}, vectorPaths={network.VectorPaths.Count}, signalItems={database.TrackItems.Count(item => item?.Type == "signal")}, terrainTiles={terrainTiles.Found.Count}, worldTiles={worldTiles.Found.Count}, trackShapes={trackShapeAssets.Found.Count}");

        cancellationToken.ThrowIfCancellationRequested();
        return new RouteLoadResult(metadata, assets, database, globalSections, routeSections, network, signalling,
            signalConfiguration, signalScripts, terrainTiles, trackShapeAssets, trackShapeMeshes, trackShapePlacements,
            worldTiles, terrainMeshes, terrainTextureAssets, terrainTextures, worldScenery, validation, trackItemPlacements);
    }

    public RouteLoadResult Load(
        IVirtualContentStore store,
        string routeFilePath,
        RouteMetadata metadata,
        RouteLoadOptions? options = null)
    {
        ArgumentNullException.ThrowIfNull(store);
        ArgumentNullException.ThrowIfNull(metadata);
        options ??= RouteLoadOptions.Eager;

        var assets = Measure("asset discovery", () => new RouteAssetLocator().Locate(store, routeFilePath, metadata));
        var database = Measure("TDB parse and validation", () => new TrackDatabaseReader().Read(store, assets.TrackDatabasePath));

        var geometryReader = new TrackSectionGeometryReader();
        var globalSections = Measure("global TSECTION parse", () => geometryReader.ReadGlobal(store, assets.GlobalTrackSectionsPath));
        var routeSections = assets.RouteTrackSectionsPath is null
            ? null
            : Measure("route TSECTION parse", () => geometryReader.ReadRouteSections(store, assets.RouteTrackSectionsPath));

        var network = Measure("track network build", () => new TrackNetworkBuilder().Build(database, globalSections, routeSections));
        var signalConfigurationPath = SignalConfigurationLocator.FindForRoute(store.Paths, assets.RouteRoot);
        var signalConfiguration = signalConfigurationPath is null
            ? null
            : Measure("signal configuration parse", () => new SignalConfigurationReader().Read(store, signalConfigurationPath));
        var signalScripts = signalConfiguration is null ? null : Measure("signal script library parse", () => new SignalScriptLibraryReader().Read(store, assets.RouteRoot, signalConfiguration));
        var signalling = Measure("signal network build", () => new SignalNetworkBuilder().Build(database, network, signalConfiguration));
        var trackItemPlacements = Measure("track item placement build", () => new RouteTrackItemPlacementBuilder().Build(network));
        var terrainTiles = Measure("terrain tile discovery", () => new RouteTerrainTileLocator().Locate(store, assets.RouteRoot, network));
        var trackShapeAssets = Measure("track shape discovery", () => new TrackShapeAssetLocator().Locate(store, assets.RouteRoot, network));
        var trackShapeMeshes = options.LoadTrackShapeMeshes
            ? Measure("track shape mesh and texture loading", () => new RouteTrackShapeMeshLoader().Load(store, assets.RouteRoot, trackShapeAssets, options.MaximumTrackShapeTextureBytes))
            : new RouteTrackShapeMeshLoadResult(
                Array.Empty<TrackShapeAssetMesh>(),
                trackShapeAssets.Missing,
                Array.Empty<RouteTrackShapeMeshIssue>(),
                new TrackShapeTextureAssetDiscovery(
                    Array.Empty<TrackShapeTextureAssetReference>(),
                    Array.Empty<TrackShapeTextureAssetIssue>()),
                new TrackShapeTextureAssetLoadResult(
                    Array.Empty<LoadedTrackShapeTexture>(),
                    Array.Empty<TrackShapeTextureAssetIssue>(),
                    Array.Empty<TrackShapeTextureLoadIssue>()));
        var trackShapePlacements = Measure("track shape placement build", () => new TrackShapePlacementBuilder().Build(network, trackShapeMeshes.LoadedMeshes));
        var worldTiles = Measure("WORLD tile discovery", () => new RouteWorldTileLocator().Locate(store, assets.RouteRoot, network));
        var terrainMeshes = options.LoadTerrainMeshes
            ? Measure("terrain mesh loading", () => new RouteTerrainMeshLoader().Load(store, terrainTiles))
            : new RouteTerrainMeshLoadResult(
                Array.Empty<TerrainTileContent>(),
                Array.Empty<LoadedRouteTerrainTileMesh>(),
                terrainTiles.Missing,
                Array.Empty<RouteTerrainTileIssue>());
        var terrainTextureAssets = options.LoadTerrainTextures
            ? Measure("terrain texture discovery", () => new TerrainTextureAssetLocator().Locate(store, assets.RouteRoot, terrainMeshes.LoadedTiles))
            : new TerrainTextureAssetDiscovery(
                Array.Empty<TerrainTextureAssetReference>(),
                Array.Empty<TerrainTextureAssetIssue>());
        var terrainTextures = options.LoadTerrainTextures
            ? Measure("terrain texture loading", () => new TerrainTextureAssetLoader().Load(store, terrainTextureAssets))
            : new TerrainTextureAssetLoadResult(
                Array.Empty<LoadedTerrainTextureAsset>(),
                terrainTextureAssets.Missing,
                Array.Empty<TerrainTextureLoadIssue>());
        var worldScenery = options.LoadWorldScenery
            ? Measure("WORLD scenery loading", () => new RouteWorldSceneryLoader().Load(store, assets.RouteRoot, worldTiles))
            : new RouteWorldSceneryLoadResult(
                Array.Empty<LoadedWorldSceneryTile>(),
                worldTiles.Missing,
                Array.Empty<RouteWorldSceneryIssue>());
        var validation = Measure("route validation report", () => RouteValidationReport.Build(database, network, terrainTiles, terrainMeshes, trackShapeAssets, trackShapeMeshes, worldTiles, worldScenery, terrainTextures, trackItemPlacements));
        Console.WriteLine($"[route-load] inventory: nodes={database.EnumerateNodes().Count()}, vectorPaths={network.VectorPaths.Count}, signalItems={database.TrackItems.Count(item => item?.Type == "signal")}, terrainTiles={terrainTiles.Found.Count}, worldTiles={worldTiles.Found.Count}, trackShapes={trackShapeAssets.Found.Count}");

        return new RouteLoadResult(
            metadata,
            assets,
            database,
            globalSections,
            routeSections,
            network,
            signalling,
            signalConfiguration,
            signalScripts,
            terrainTiles,
            trackShapeAssets,
            trackShapeMeshes,
            trackShapePlacements,
            worldTiles,
            terrainMeshes,
            terrainTextureAssets,
            terrainTextures,
            worldScenery,
            validation,
            trackItemPlacements);
    }
}

public sealed record RouteLoadResult(
    RouteMetadata Metadata,
    RouteAssetPaths Assets,
    TrackDatabase TrackDatabase,
    TrackSectionCatalog GlobalTrackSections,
    TrackSectionCatalog? RouteTrackSections,
    TrackNetwork TrackNetwork,
    SignalNetwork Signalling,
    SignalConfigurationDefinition? SignalConfiguration,
    SignalScriptLibrary? SignalScripts,
    RouteTerrainTileDiscovery TerrainTiles,
    TrackShapeAssetDiscovery TrackShapeAssets,
    RouteTrackShapeMeshLoadResult TrackShapeMeshes,
    IReadOnlyList<TrackShapePlacement> TrackShapePlacements,
    RouteWorldTileDiscovery WorldTiles,
    RouteTerrainMeshLoadResult TerrainMeshes,
    TerrainTextureAssetDiscovery TerrainTextureAssets,
    TerrainTextureAssetLoadResult TerrainTextures,
    RouteWorldSceneryLoadResult WorldScenery,
    RouteValidationReport Validation,
    RouteTrackItemPlacementResult? TrackItemPlacements = null);


/// <summary>Loads route scenery chunks independently so malformed tiles do not abort the route.</summary>
public sealed class RouteWorldSceneryLoader
{
    public RouteWorldSceneryLoadResult Load(IVirtualContentStore store, string routeRoot, RouteWorldTileDiscovery discovery)
    {
        ArgumentNullException.ThrowIfNull(store);
        ArgumentNullException.ThrowIfNull(discovery);
        var loaded = new List<LoadedWorldSceneryTile>();
        var failed = new List<RouteWorldSceneryIssue>();
        foreach (var reference in discovery.Found)
        {
            try { loaded.Add(new WorldSceneryTileLoader().Load(store, routeRoot, reference)); }
            catch (Exception exception) { failed.Add(new RouteWorldSceneryIssue(reference.TileX, reference.TileZ, reference.Path, exception.Message)); }
        }
        return new RouteWorldSceneryLoadResult(loaded, discovery.Missing, failed);
    }
}

public sealed record RouteWorldSceneryIssue(int TileX, int TileZ, string Path, string Reason);
public sealed class RouteWorldSceneryLoadResult
{
    public IReadOnlyList<LoadedWorldSceneryTile> Loaded { get; }
    public IReadOnlyList<(int TileX, int TileZ)> Missing { get; }
    public IReadOnlyList<RouteWorldSceneryIssue> Failed { get; }
    public RouteWorldSceneryLoadResult(IEnumerable<LoadedWorldSceneryTile> loaded, IEnumerable<(int TileX, int TileZ)> missing, IEnumerable<RouteWorldSceneryIssue> failed)
    { Loaded = Array.AsReadOnly(loaded.ToArray()); Missing = Array.AsReadOnly(missing.ToArray()); Failed = Array.AsReadOnly(failed.ToArray()); }
}


/// <summary>Loads original track-shape meshes and their referenced route textures.</summary>
public sealed class RouteTrackShapeMeshLoader
{
    public RouteTrackShapeMeshLoadResult Load(
        IVirtualContentStore store,
        string routeRoot,
        TrackShapeAssetDiscovery discovery,
        long maximumTextureBytes = long.MaxValue)
    {
        ArgumentNullException.ThrowIfNull(store);
        ArgumentNullException.ThrowIfNull(discovery);
        if (maximumTextureBytes < 0)
            throw new ArgumentOutOfRangeException(nameof(maximumTextureBytes));
        var meshes = new List<TrackShapeAssetMesh>();
        var failed = new List<RouteTrackShapeMeshIssue>();
        foreach (var reference in discovery.Found)
        {
            try { meshes.Add(new TrackShapeAssetLoader().Load(store, reference)); }
            catch (Exception exception) { failed.Add(new RouteTrackShapeMeshIssue(reference.ShapeIndex, reference.Path, exception.Message)); }
        }
        var textureDiscovery = new TrackShapeTextureAssetLocator().Locate(store, routeRoot, meshes);
        var textures = new TrackShapeTextureAssetLoader().Load(store, textureDiscovery, maximumTextureBytes);
        return new RouteTrackShapeMeshLoadResult(meshes, discovery.Missing, failed, textureDiscovery, textures);
    }
}

public sealed record RouteTrackShapeMeshIssue(uint ShapeIndex, string Path, string Reason);
public sealed class RouteTrackShapeMeshLoadResult
{
    public IReadOnlyList<TrackShapeAssetMesh> LoadedMeshes { get; }
    public IReadOnlyList<TrackShapeAssetIssue> MissingMeshes { get; }
    public IReadOnlyList<RouteTrackShapeMeshIssue> FailedMeshes { get; }
    public TrackShapeTextureAssetDiscovery TextureDiscovery { get; }
    public TrackShapeTextureAssetLoadResult Textures { get; }
    public RouteTrackShapeMeshLoadResult(IEnumerable<TrackShapeAssetMesh> loadedMeshes, IEnumerable<TrackShapeAssetIssue> missingMeshes, IEnumerable<RouteTrackShapeMeshIssue> failedMeshes, TrackShapeTextureAssetDiscovery textureDiscovery, TrackShapeTextureAssetLoadResult textures)
    { LoadedMeshes = Array.AsReadOnly(loadedMeshes.ToArray()); MissingMeshes = Array.AsReadOnly(missingMeshes.ToArray()); FailedMeshes = Array.AsReadOnly(failedMeshes.ToArray()); TextureDiscovery = textureDiscovery; Textures = textures; }
}


/// <summary>
/// Controls whether route-wide visual assets are decoded during structural route
/// loading or deferred to the viewport streaming sessions.
/// </summary>
public sealed record RouteLoadOptions(
    bool LoadTerrainMeshes = true,
    bool LoadTerrainTextures = true,
    bool LoadWorldScenery = true,
    bool LoadTrackShapeMeshes = true)
{
    /// <summary>Maximum decoded route track-shape texture bytes retained by the route load.</summary>
    public long MaximumTrackShapeTextureBytes { get; init; } = 512L * 1024 * 1024;

    public static RouteLoadOptions Eager { get; } = new();
    public static RouteLoadOptions ViewportStreaming { get; } = new(
        LoadTerrainMeshes: false,
        LoadTerrainTextures: false,
        LoadWorldScenery: false,
        LoadTrackShapeMeshes: false)
    {
        // Route topology is structural data; original track-shape meshes and textures
        // are decoded by the camera viewport only after the selected train start is known.
        MaximumTrackShapeTextureBytes = 0
    };
}

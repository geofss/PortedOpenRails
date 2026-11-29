using OpenRails.Web.Parsing;
using OpenRails.Web.Simulation;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class TimetableConsistResolverTests
{
    [Fact]
    public void ResolvesCombinedConsistsAndReversesOnlyMarkedComponents()
    {
        var locomotive = new ConsistMetadata("Loco", new[]
        {
            new ConsistCar("Engine", "Diesel", 1, true, false, false)
        }, "TRAINS/CONSISTS/loco.con");
        var coaches = new ConsistMetadata("Coaches", new[]
        {
            new ConsistCar("CoachA", "Passenger", 1, false, false, false),
            new ConsistCar("CoachB", "Passenger", 2, false, false, true)
        }, "TRAINS/CONSISTS/coaches.con");
        var assets = new[]
        {
            Asset("Loco", 1, "Engine", true),
            Asset("Coaches", 1, "CoachA", false),
            Asset("Coaches", 2, "CoachB", false)
        };

        var result = new TimetableConsistResolver().Resolve(
            "Loco + Coaches $reverse", new[] { locomotive, coaches }, assets);

        Assert.True(result.IsRunnable);
        Assert.NotNull(result.Consist);
        Assert.Equal(new[] { "Engine", "CoachB", "CoachA" },
            result.Consist!.Cars.Select(car => car.Name));
        Assert.Equal(new[] { 1, 2, 3 }, result.Consist.Cars.Select(car => car.Uid));
        Assert.False(result.Consist.Cars[0].Flipped);
        Assert.False(result.Consist.Cars[1].Flipped);
        Assert.True(result.Consist.Cars[2].Flipped);
        Assert.Equal("Loco + Coaches $reverse", result.CarAssets[0].ConsistName);
        Assert.Equal(new[] { 1, 2, 3 }, result.CarAssets.Select(asset => asset.Uid));
    }

    [Fact]
    public void ResolvesConsistFileNameAndBracketedNamesContainingPlus()
    {
        var set = new ConsistMetadata("Set+Name", new[]
        {
            new ConsistCar("Unit", "MultipleUnit", 8, true, false, false)
        }, "TRAINS/CONSISTS/set+name.con");
        var result = new TimetableConsistResolver().Resolve(
            "<Set+Name>", new[] { set }, new[] { Asset("Set+Name", 8, "Unit", true) });

        Assert.True(result.IsRunnable);
        Assert.Equal("Unit", Assert.Single(result.Consist!.Cars).Name);
    }

    [Fact]
    public void ReportsMissingConsistComponentsWithoutProducingPartialRunnableTrain()
    {
        var known = new ConsistMetadata("Known", new[]
        {
            new ConsistCar("Engine", "Diesel", 1, true, false, false)
        }, "known.con");

        var result = new TimetableConsistResolver().Resolve(
            "Known + Missing", new[] { known }, new[] { Asset("Known", 1, "Engine", true) });

        Assert.False(result.IsRunnable);
        Assert.Null(result.Consist);
        Assert.Contains(result.Diagnostics, message => message.Contains("Missing", StringComparison.Ordinal));
    }

    private static ConsistCarAssetReference Asset(string consist, int uid, string name, bool engine)
    {
        var folder = engine ? "Diesel" : "Passenger";
        var assetPath = name + (engine ? ".eng" : ".wag");
        var metadata = new RollingStockMetadata(name, folder, 1_000, 3, 4, 20, 4, 8,
            "air_single_pipe", "distributor", 4_000, assetPath);
        return new ConsistCarAssetReference(consist, uid, name, folder, engine, false,
            assetPath, true, null, metadata, name + ".s", true, null, null);
    }
}

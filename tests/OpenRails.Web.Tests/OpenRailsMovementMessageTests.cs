using OpenRails.Web.Multiplayer;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class OpenRailsMovementMessageTests
{
    [Fact]
    public void ParsesMultipleNativeThirteenFieldTrainRecords()
    {
        var records = OpenRailsMovementMessage.Parse(
            "driverA 12.5 150.25 42 1024 2048 12.5 -7.25 99 8 1 0 180.5 " +
            "driverB -2 99 43 1025 2048 14 -8 100 6 0 1 120");

        Assert.Equal(2, records.Count);
        Assert.Equal("driverA", records[0].User);
        Assert.Equal(12.5f, records[0].SpeedMetresPerSecond);
        Assert.Equal(42, records[0].TrainNumber);
        Assert.Equal(8, records[0].CarCount);
        Assert.Equal(180.5f, records[0].TrainLengthMetres);
        Assert.Equal("driverB", records[1].User);
        Assert.Equal(-2f, records[1].SpeedMetresPerSecond);
    }

    [Fact]
    public void AllowsEmptyMoveSnapshot()
        => Assert.Empty(OpenRailsMovementMessage.Parse(""));

    [Theory]
    [InlineData("driver 1 2")]
    [InlineData("driver NaN 2 3 4 5 6 7 8 9 10 11 12")]
    [InlineData("driver 1 2 3 4 5 6 7 8 10001 10 11 12")]
    public void RejectsIncompleteOrInvalidMoveRecords(string payload)
        => Assert.Throws<InvalidDataException>(() => OpenRailsMovementMessage.Parse(payload));
}

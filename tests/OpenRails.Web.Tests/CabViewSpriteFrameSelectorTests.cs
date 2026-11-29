using OpenRails.Web.Parsing;
using OpenRails.Web.Simulation;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class CabViewSpriteFrameSelectorTests
{
    [Theory]
    [InlineData(0, 0)]
    [InlineData(25, 2)]
    [InlineData(50, 4)]
    [InlineData(100, 7)]
    public void MapsScaledControlValuesAcrossSpriteGrid(double value, int expectedFrame)
    {
        var control = CreateControl(frames: 8, framesX: 4, framesY: 2);
        Assert.Equal(expectedFrame, CabViewSpriteFrameSelector.SelectFrame(control, value));
    }

    [Fact]
    public void UsesNativePositionTableWhenProvided()
    {
        var control = CreateControl(frames: 8, framesX: 4, framesY: 2, positions: [0, 3, 6, 7]);
        Assert.Equal(0, CabViewSpriteFrameSelector.SelectFrame(control, 0));
        Assert.Equal(6, CabViewSpriteFrameSelector.SelectFrame(control, 75));
        Assert.Equal(7, CabViewSpriteFrameSelector.SelectFrame(control, 100));
    }

    [Theory]
    [InlineData(-50, 0)]
    [InlineData(150, 7)]
    [InlineData(double.NaN, 0)]
    [InlineData(double.PositiveInfinity, 0)]
    public void ClampsOutOfRangeAndNonFiniteValues(double value, int expectedFrame)
    {
        var control = CreateControl(frames: 8, framesX: 4, framesY: 2);
        Assert.Equal(expectedFrame, CabViewSpriteFrameSelector.SelectFrame(control, value));
    }

    [Fact]
    public void ClampsInvalidPositionTableFrameToAvailableSpriteCells()
    {
        var control = CreateControl(frames: 5, framesX: 3, framesY: 2, positions: [0, 99]);
        Assert.Equal(4, CabViewSpriteFrameSelector.SelectFrame(control, 100));
    }

    [Fact]
    public void UsesExplicitNativeValueToFrameMapping()
    {
        var control = CreateControl(frames: 8, framesX: 4, framesY: 2,
            positions: [0, 3, 6, 7], values: [0, 25, 80, 100]);
        Assert.Equal(3, CabViewSpriteFrameSelector.SelectFrame(control, 40));
        Assert.Equal(6, CabViewSpriteFrameSelector.SelectFrame(control, 74));
        Assert.Equal(7, CabViewSpriteFrameSelector.SelectFrame(control, 100));
    }

    private static CabViewControlDefinition CreateControl(int frames, int framesX, int framesY,
        IReadOnlyList<int>? positions = null, IReadOnlyList<double>? values = null) =>
        new("dial", "SPEEDOMETER", "Speed", "speed.ace", "", "km/h", "", Array.Empty<string>(),
            0, 0, 100, 100, 0, 100, 1, 0, 0, 0,
            frames, framesX, framesY, positions ?? Array.Empty<int>(),
            values ?? Array.Empty<double>(), Array.Empty<int>(), "", false, 1, 1, 0, 0,
            false, false, false, 0, -1, 0, 0, 0, 0, 0, 0);
}

using OpenRails.Web.Parsing;
using OpenRails.Web.Simulation;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class CabViewControlBindingResolverTests
{
    [Theory]
    [InlineData("throttle", "lever", CabViewControlBinding.ThrottleLever)]
    [InlineData("THROTTLE_DISPLAY", "digital", CabViewControlBinding.ThrottleDisplay)]
    [InlineData("TRAIN_BRAKE", "lever", CabViewControlBinding.TrainBrakeLever)]
    [InlineData("DIRECTION", "lever", CabViewControlBinding.DirectionLever)]
    [InlineData("DIRECTION_DISPLAY", "digital", CabViewControlBinding.DirectionDisplay)]
    [InlineData("SPEEDOMETER", "dial", CabViewControlBinding.Speedometer)]
    [InlineData("BRAKE_PIPE", "digital", CabViewControlBinding.BrakePipe)]
    [InlineData("BRAKE_CYL", "digital", CabViewControlBinding.BrakeCylinder)]
    [InlineData("DOORS_DISPLAY", "multistate", CabViewControlBinding.Doors)]
    [InlineData("EMERGENCY_BRAKE", "twostate", CabViewControlBinding.EmergencyBrake)]
    [InlineData("HANDBRAKE", "lever", CabViewControlBinding.HandbrakeLever)]
    [InlineData("HAND_BRAKE", "dial", CabViewControlBinding.HandbrakeDisplay)]
    [InlineData("DOOR_CONTROL", "lever", CabViewControlBinding.DoorControl)]
    [InlineData("DOORS", "multistate", CabViewControlBinding.Doors)]
    [InlineData("ORTS_HOURDIAL", "dialclock-hours", CabViewControlBinding.ClockHours)]
    [InlineData("ORTS_MINUTEDIAL", "dialclock-minutes", CabViewControlBinding.ClockMinutes)]
    [InlineData("ORTS_SECONDDIAL", "dialclock-seconds", CabViewControlBinding.ClockSeconds)]
    public void ResolvesSupportedNativeCabControlTypes(string controlType, string kind, CabViewControlBinding expected)
    {
        var control = CreateControl(kind, controlType);
        Assert.Equal(expected, CabViewControlBindingResolver.Resolve(control));
    }

    [Theory]
    [InlineData("TRAIN_BRAKE", "dial", CabViewControlBinding.TrainBrakeDisplay)]
    [InlineData("DIRECTION", "digital", CabViewControlBinding.DirectionDisplay)]
    public void MapsNativeReadOnlyBrakeAndDirectionDisplays(string controlType, string kind,
        CabViewControlBinding expected)
    {
        var control = CreateControl(kind, controlType);
        Assert.Equal(expected, CabViewControlBindingResolver.Resolve(control));
    }

    private static CabViewControlDefinition CreateControl(string kind, string controlType) =>
        new(kind, controlType, "", "", "", "", "", Array.Empty<string>(),
            0, 0, 1, 1, 0, 100, 1, 0, 0, 0, 0, 0, 0,
            Array.Empty<int>(), Array.Empty<double>(), Array.Empty<int>(), "", false,
            1, 1, 0, 0, false, false, true, null, -1, 0, 0, 0, 0, 360, 0);

    [Fact]
    public void DoesNotMapIndependentEngineBrakeToTrainBrake()
    {
        var control = CreateControl("lever", "ENGINE_BRAKE");
        Assert.Equal(CabViewControlBinding.NotConnected, CabViewControlBindingResolver.Resolve(control));
    }
}

using OpenRails.Web.Parsing;
using OpenRails.Web.Simulation;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class LocomotiveAxleDriveIntegrationTests
{
    private static LocomotiveAxleDriveConfiguration Configuration() => new(
        new[] { 0.5f, 0.5f }, new[] { 100_000d, 100_000d }, new[] { 0.25d, 0.25d });

    [Fact]
    public void FixedStepSessionUsesPerAxleSlipTargetsAndCapturesThem()
    {
        var locomotive = new LocomotiveTractionMetadata("AxleTest", 20_000, 20_000, 2_000_000, 100, 0, null, "axle.eng");
        var session = new TrainConsistSimulationSession(
            new TrainConsistMotionState(new[] { new TrainCarMotionState(20_000, 0, 0) }),
            new LocomotiveTractionMetadata?[] { locomotive },
            fixedStepSeconds: 0.1, maximumFrameSeconds: 0.5, maximumStepsPerFrame: 8,
            axleDriveConfigurationsByCar: new LocomotiveAxleDriveConfiguration?[] { Configuration() });
        var steps = session.AdvanceWithBrakeCommands(
            0.1, new[] { 100f }, new[] { 0d }, new[] { 0d },
            (_, _) => new TrainCarResistanceForces(0, 0, 0, 0, 0, 0), new[] { 0d },
            axleWheelSpeedProvider: (_, _) => new[] { 8d, 0d });
        Assert.Equal(1, steps);
        var snapshot = session.CaptureState();
        Assert.NotNull(snapshot.AxleDriveStatesByCar![0]);
        Assert.NotNull(snapshot.WheelSlipStatesByCar![0]);
        Assert.True(snapshot.WheelSlipStatesByCar[0]!.SlipActiveByAxle[0]);
        Assert.True(snapshot.AxleDriveStatesByCar[0]!.ForceByAxle[0] <
            snapshot.AxleDriveStatesByCar[0]!.ForceByAxle[1]);
    }

    [Fact]
    public void ConfiguredAxlesRequireWheelSpeedInput()
    {
        var locomotive = new LocomotiveTractionMetadata("AxleTest", 20_000, 20_000, 2_000_000, 100, 0, null, "axle.eng");
        var session = new TrainConsistSimulationSession(
            new TrainConsistMotionState(new[] { new TrainCarMotionState(20_000, 0, 0) }),
            new LocomotiveTractionMetadata?[] { locomotive },
            fixedStepSeconds: 0.1,
            axleDriveConfigurationsByCar: new LocomotiveAxleDriveConfiguration?[] { Configuration() });
        Assert.Throws<InvalidOperationException>(() => session.AdvanceWithBrakeCommands(
            0.1, new[] { 100f }, new[] { 0d }, new[] { 0d },
            (_, _) => new TrainCarResistanceForces(0, 0, 0, 0, 0, 0), new[] { 0d }));
    }
}

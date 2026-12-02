using OpenRails.Web.Simulation;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class LocomotiveWheelSlipControllerTests
{
    [Fact]
    public void LimitsEachAxleToItsOwnAdhesionAndLoad()
    {
        var controller = new LocomotiveWheelSlipController(2);
        var forces = controller.Advance(1d / 60, 10,
            new[] { 10d, 10d }, new[] { 100_000d, 50_000d },
            new[] { 0.2d, 0.1d }, new[] { 50_000f, 50_000f });
        Assert.Equal(20_000f, forces[0], 1);
        Assert.Equal(5_000f, forces[1], 1);
    }

    [Fact]
    public void DetectsSlipAndReducesOnlyAffectedAxle()
    {
        var controller = new LocomotiveWheelSlipController(2);
        var forces = controller.Advance(0.1, 10,
            new[] { 16d, 10d }, new[] { 100_000d, 100_000d },
            new[] { 0.4d, 0.4d }, new[] { 30_000f, 30_000f });
        Assert.True(controller.SlipActiveByAxle[0]);
        Assert.False(controller.SlipActiveByAxle[1]);
        Assert.True(forces[0] < forces[1]);
    }

    [Fact]
    public void ReleasesSlipAndRecoversForceScaleGradually()
    {
        var controller = new LocomotiveWheelSlipController(1);
        _ = controller.Advance(0.1, 10, new[] { 16d }, new[] { 100_000d },
            new[] { 0.4d }, new[] { 30_000f });
        var reduced = controller.ForceScaleByAxle[0];
        _ = controller.Advance(0.1, 10, new[] { 10d }, new[] { 100_000d },
            new[] { 0.4d }, new[] { 30_000f });
        Assert.False(controller.SlipActiveByAxle[0]);
        Assert.True(controller.ForceScaleByAxle[0] > reduced);
        Assert.True(controller.ForceScaleByAxle[0] < 1);
    }

    [Fact]
    public void SandingRaisesAdhesionCeilingWithinPhysicalCoefficientCap()
    {
        var controller = new LocomotiveWheelSlipController(1);
        var dry = controller.Advance(0.01, 5, new[] { 5d }, new[] { 100_000d },
            new[] { 0.2d }, new[] { 50_000f })[0];
        controller.Reset();
        var sanded = controller.Advance(0.01, 5, new[] { 5d }, new[] { 100_000d },
            new[] { 0.2d }, new[] { 50_000f }, sanding: true)[0];
        Assert.True(sanded > dry);
        Assert.Equal(27_000f, sanded, 1);
    }

    [Fact]
    public void SnapshotRestoreIsDeterministicAndResetClearsSlip()
    {
        var first = new LocomotiveWheelSlipController(1);
        _ = first.Advance(0.1, 10, new[] { 16d }, new[] { 100_000d },
            new[] { 0.4d }, new[] { 30_000f });
        var restored = new LocomotiveWheelSlipController(1);
        restored.RestoreState(first.CaptureState());
        var expected = first.Advance(0.1, 10, new[] { 10d }, new[] { 100_000d },
            new[] { 0.4d }, new[] { 30_000f });
        var actual = restored.Advance(0.1, 10, new[] { 10d }, new[] { 100_000d },
            new[] { 0.4d }, new[] { 30_000f });
        Assert.Equal(expected[0], actual[0]);
        restored.Reset();
        Assert.Equal(1, restored.ForceScaleByAxle[0]);
        Assert.False(restored.SlipActiveByAxle[0]);
    }

    [Fact]
    public void RejectsMismatchedAndNonFiniteInputs()
    {
        var controller = new LocomotiveWheelSlipController(1);
        Assert.Throws<ArgumentException>(() => controller.Advance(0.1, 0,
            Array.Empty<double>(), new[] { 1d }, new[] { 0.2d }, new[] { 1f }));
        Assert.Throws<ArgumentOutOfRangeException>(() => controller.Advance(0.1, 0,
            new[] { double.NaN }, new[] { 1d }, new[] { 0.2d }, new[] { 1f }));
    }
}

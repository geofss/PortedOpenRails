namespace OpenRails.Web.Simulation;

/// <summary>
/// Per-locomotive driven-axle data sourced from the actual vehicle topology
/// and mass distribution. The simulator intentionally never guesses axle count.
/// </summary>
public sealed record LocomotiveAxleDriveConfiguration(
    IReadOnlyList<float> TractiveForceFractions,
    IReadOnlyList<double> AxleNormalLoadNewtons,
    IReadOnlyList<double> AdhesionCoefficientByAxle,
    float PowerRampUpWattsPerSecond = 0,
    float PowerRampDownWattsPerSecond = 0,
    float PowerRampDownToZeroWattsPerSecond = 0)
{
    public void Validate()
    {
        ArgumentNullException.ThrowIfNull(TractiveForceFractions);
        ArgumentNullException.ThrowIfNull(AxleNormalLoadNewtons);
        ArgumentNullException.ThrowIfNull(AdhesionCoefficientByAxle);
        var count = TractiveForceFractions.Count;
        if (count == 0 || AxleNormalLoadNewtons.Count != count || AdhesionCoefficientByAxle.Count != count)
            throw new ArgumentException("Axle fractions, normal loads and adhesion values must have the same non-zero length.");
        if (TractiveForceFractions.Any(value => !float.IsFinite(value) || value <= 0) ||
            Math.Abs(TractiveForceFractions.Sum() - 1) > 0.001f)
            throw new ArgumentOutOfRangeException(nameof(TractiveForceFractions));
        if (AxleNormalLoadNewtons.Any(value => !double.IsFinite(value) || value <= 0) ||
            AdhesionCoefficientByAxle.Any(value => !double.IsFinite(value) || value < 0 || value > 1))
            throw new ArgumentOutOfRangeException(nameof(AxleNormalLoadNewtons));
        if (!float.IsFinite(PowerRampUpWattsPerSecond) || PowerRampUpWattsPerSecond < 0 ||
            !float.IsFinite(PowerRampDownWattsPerSecond) || PowerRampDownWattsPerSecond < 0 ||
            !float.IsFinite(PowerRampDownToZeroWattsPerSecond) || PowerRampDownToZeroWattsPerSecond < 0)
            throw new ArgumentOutOfRangeException(nameof(PowerRampUpWattsPerSecond));
    }
}

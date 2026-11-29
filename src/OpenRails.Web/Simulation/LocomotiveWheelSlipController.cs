namespace OpenRails.Web.Simulation;

/// <summary>Persistent per-driven-axle wheel-slip control state.</summary>
public sealed record LocomotiveWheelSlipSnapshot(
    IReadOnlyList<double> SlipRatioByAxle,
    IReadOnlyList<double> ForceScaleByAxle,
    IReadOnlyList<bool> SlipActiveByAxle);

/// <summary>
/// Fixed-step, per-axle adhesion and wheel-slip controller. It produces individual
/// axle force targets for LocomotiveAxleDriveSet; it never changes vehicle motion
/// or render state. This is a browser-port control layer, not a claim of complete
/// MSTS/Open Rails locomotive-specific TCS parity.
/// </summary>
public sealed class LocomotiveWheelSlipController
{
    private readonly double[] slipRatio;
    private readonly double[] forceScale;
    private readonly bool[] slipActive;

    public int AxleCount => slipRatio.Length;
    public IReadOnlyList<double> SlipRatioByAxle => Array.AsReadOnly(slipRatio);
    public IReadOnlyList<double> ForceScaleByAxle => Array.AsReadOnly(forceScale);
    public IReadOnlyList<bool> SlipActiveByAxle => Array.AsReadOnly(slipActive);

    public LocomotiveWheelSlipController(int drivenAxleCount)
    {
        if (drivenAxleCount <= 0 || drivenAxleCount > 256)
            throw new ArgumentOutOfRangeException(nameof(drivenAxleCount));
        slipRatio = new double[drivenAxleCount];
        forceScale = Enumerable.Repeat(1d, drivenAxleCount).ToArray();
        slipActive = new bool[drivenAxleCount];
    }

    /// <summary>
    /// Calculates adhesion-limited force targets. Wheel speeds and train speed
    /// use the same signed longitudinal convention and metres-per-second units.
    /// </summary>
    public IReadOnlyList<float> Advance(
        double elapsedSeconds,
        double vehicleSpeedMetersPerSecond,
        IReadOnlyList<double> wheelSpeedMetersPerSecond,
        IReadOnlyList<double> axleNormalLoadNewtons,
        IReadOnlyList<double> adhesionCoefficientByAxle,
        IReadOnlyList<float> requestedForceNewtonsByAxle,
        bool sanding = false,
        double slipOnsetRatio = 0.035,
        double slipReleaseRatio = 0.015,
        double reductionGain = 8,
        double recoveryPerSecond = 1.5,
        double minimumForceScale = 0.08)
    {
        if (!double.IsFinite(elapsedSeconds) || elapsedSeconds <= 0 ||
            !double.IsFinite(vehicleSpeedMetersPerSecond) ||
            !double.IsFinite(slipOnsetRatio) || !double.IsFinite(slipReleaseRatio) ||
            slipOnsetRatio <= slipReleaseRatio || slipReleaseRatio < 0 ||
            !double.IsFinite(reductionGain) || reductionGain <= 0 ||
            !double.IsFinite(recoveryPerSecond) || recoveryPerSecond < 0 ||
            !double.IsFinite(minimumForceScale) || minimumForceScale < 0 || minimumForceScale > 1)
            throw new ArgumentOutOfRangeException(nameof(elapsedSeconds));
        ArgumentNullException.ThrowIfNull(wheelSpeedMetersPerSecond);
        ArgumentNullException.ThrowIfNull(axleNormalLoadNewtons);
        ArgumentNullException.ThrowIfNull(adhesionCoefficientByAxle);
        ArgumentNullException.ThrowIfNull(requestedForceNewtonsByAxle);
        if (wheelSpeedMetersPerSecond.Count != AxleCount ||
            axleNormalLoadNewtons.Count != AxleCount ||
            adhesionCoefficientByAxle.Count != AxleCount ||
            requestedForceNewtonsByAxle.Count != AxleCount)
            throw new ArgumentException("Every wheel-slip input must contain one value per driven axle.");
        for (var i = 0; i < AxleCount; i++)
        {
            if (!double.IsFinite(wheelSpeedMetersPerSecond[i]) ||
                !double.IsFinite(axleNormalLoadNewtons[i]) || axleNormalLoadNewtons[i] < 0 ||
                !double.IsFinite(adhesionCoefficientByAxle[i]) ||
                adhesionCoefficientByAxle[i] < 0 || adhesionCoefficientByAxle[i] > 1 ||
                !float.IsFinite(requestedForceNewtonsByAxle[i]))
                throw new ArgumentOutOfRangeException(nameof(wheelSpeedMetersPerSecond),
                    "Wheel speed, axle load, adhesion and force inputs must be finite and within their physical ranges.");
        }

        var result = new float[AxleCount];
        var referenceSpeed = Math.Max(Math.Abs(vehicleSpeedMetersPerSecond), 1.0);
        var sandMultiplier = sanding ? 1.35 : 1.0;
        for (var i = 0; i < AxleCount; i++)
        {
            var ratio = Math.Abs(wheelSpeedMetersPerSecond[i] - vehicleSpeedMetersPerSecond) / referenceSpeed;
            slipRatio[i] = ratio;
            if (ratio >= slipOnsetRatio) slipActive[i] = true;
            else if (ratio <= slipReleaseRatio) slipActive[i] = false;

            var targetScale = slipActive[i]
                ? Math.Clamp(1 - (ratio - slipReleaseRatio) * reductionGain, minimumForceScale, 1)
                : 1;
            if (targetScale < forceScale[i])
                forceScale[i] = targetScale;
            else
                forceScale[i] = Math.Min(targetScale, forceScale[i] + recoveryPerSecond * elapsedSeconds);

            var adhesionLimit = adhesionCoefficientByAxle[i] * sandMultiplier * axleNormalLoadNewtons[i];
            var requested = requestedForceNewtonsByAxle[i] * forceScale[i];
            result[i] = (float)Math.Clamp(requested, -adhesionLimit, adhesionLimit);
        }
        return Array.AsReadOnly(result);
    }

    public LocomotiveWheelSlipSnapshot CaptureState() => new(
        Array.AsReadOnly(slipRatio.ToArray()),
        Array.AsReadOnly(forceScale.ToArray()),
        Array.AsReadOnly(slipActive.ToArray()));

    public void RestoreState(LocomotiveWheelSlipSnapshot snapshot)
    {
        ArgumentNullException.ThrowIfNull(snapshot);
        if (snapshot.SlipRatioByAxle is null || snapshot.ForceScaleByAxle is null ||
            snapshot.SlipActiveByAxle is null ||
            snapshot.SlipRatioByAxle.Count != AxleCount ||
            snapshot.ForceScaleByAxle.Count != AxleCount ||
            snapshot.SlipActiveByAxle.Count != AxleCount)
            throw new ArgumentException("Wheel-slip snapshot dimensions must match the driven-axle topology.", nameof(snapshot));
        for (var i = 0; i < AxleCount; i++)
            if (!double.IsFinite(snapshot.SlipRatioByAxle[i]) || snapshot.SlipRatioByAxle[i] < 0 ||
                !double.IsFinite(snapshot.ForceScaleByAxle[i]) ||
                snapshot.ForceScaleByAxle[i] < 0 || snapshot.ForceScaleByAxle[i] > 1)
                throw new ArgumentException("Wheel-slip snapshot contains invalid values.", nameof(snapshot));
        for (var i = 0; i < AxleCount; i++)
        {
            slipRatio[i] = snapshot.SlipRatioByAxle[i];
            forceScale[i] = snapshot.ForceScaleByAxle[i];
            slipActive[i] = snapshot.SlipActiveByAxle[i];
        }
    }

    public void Reset()
    {
        Array.Clear(slipRatio);
        Array.Fill(forceScale, 1d);
        Array.Clear(slipActive);
    }
}

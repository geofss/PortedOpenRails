namespace OpenRails.Web.Simulation;

/// <summary>
/// Fixed-step browser simulation loop for a multi-car consist. The force-frame
/// provider supplies per-car locomotive/gravity/resistance forces and signed
/// coupler forces; the loop owns deterministic timing and state integration.
/// </summary>
public sealed class TrainConsistSimulationLoop
{
    private readonly FixedStepSimulationScheduler scheduler;
    private readonly TrainConsistMotionIntegrator integrator = new();
    private readonly double? routeLengthMeters;

    public TrainConsistMotionState State { get; private set; }
    private TrainConsistMotionState previousState;
    /// <summary>Render-only interpolation between fixed simulation ticks; never feeds back into physics.</summary>
    public TrainConsistMotionState InterpolatedState => TrainConsistMotionInterpolator.Interpolate(
        previousState, State, scheduler.InterpolationAlpha);
    public double SimulationTimeSeconds => scheduler.SimulationTimeSeconds;
    public double InterpolationAlpha => scheduler.InterpolationAlpha;
    public double DroppedTimeSeconds => scheduler.DroppedTimeSeconds;
    public bool IsPaused => scheduler.IsPaused;

    public TrainConsistSimulationLoop(
        TrainConsistMotionState initialState,
        double fixedStepSeconds = 1d / 60d,
        double maximumFrameSeconds = 0.25d,
        int maximumStepsPerFrame = 8,
        double? routeLengthMeters = null)
    {
        State = ValidateState(initialState ?? throw new ArgumentNullException(nameof(initialState)));
        if (routeLengthMeters is not null &&
            (!double.IsFinite(routeLengthMeters.Value) || routeLengthMeters.Value <= 0))
            throw new ArgumentOutOfRangeException(nameof(routeLengthMeters));
        this.routeLengthMeters = routeLengthMeters;
        if (routeLengthMeters is not null)
            State = ClampCarsToRoute(State, routeLengthMeters.Value);
        previousState = State;
        scheduler = new FixedStepSimulationScheduler(
            fixedStepSeconds, maximumFrameSeconds, maximumStepsPerFrame);
    }

    public int Advance(
        double elapsedFrameSeconds,
        Func<TrainConsistMotionState, TrainConsistForceFrame> forceProvider,
        Action<double>? beforeStep = null,
        Action? onStepFailure = null)
    {
        ArgumentNullException.ThrowIfNull(forceProvider);
        return scheduler.Advance(elapsedFrameSeconds, stepSeconds =>
        {
            try
            {
                beforeStep?.Invoke(stepSeconds);
                var frame = forceProvider(State);
                ArgumentNullException.ThrowIfNull(frame);
                var nextState = integrator.Step(
                    State, frame.CarForces, frame.CouplerForcesNewtons, stepSeconds);
                if (routeLengthMeters is not null)
                    nextState = ClampCarsToRoute(nextState, routeLengthMeters.Value);
                previousState = State;
                State = nextState;
            }
            catch (Exception stepException)
            {
                try
                {
                    onStepFailure?.Invoke();
                }
                catch (Exception rollbackException)
                {
                    throw new AggregateException(
                        "A consist fixed step failed and its auxiliary state rollback also failed.",
                        stepException, rollbackException);
                }
                throw;
            }
        });
    }

    public TrainConsistSimulationSnapshot CaptureState() =>
        new(new TrainConsistMotionState(State.Cars.ToArray()), scheduler.CaptureState());

    public void RestoreState(TrainConsistSimulationSnapshot snapshot)
    {
        ArgumentNullException.ThrowIfNull(snapshot);
        // Validate motion before touching either live state component. The scheduler
        // validates its snapshot before mutation, so failed restores stay atomic.
        ArgumentNullException.ThrowIfNull(snapshot.MotionState);
        ArgumentNullException.ThrowIfNull(snapshot.ClockState);
        var restoredMotion = ValidateState(new TrainConsistMotionState(snapshot.MotionState.Cars.ToArray()));
        if (routeLengthMeters is not null)
            restoredMotion = ClampCarsToRoute(restoredMotion, routeLengthMeters.Value);
        scheduler.RestoreState(snapshot.ClockState);
        previousState = restoredMotion;
        State = restoredMotion;
    }

    public void Pause() => scheduler.Pause();

    public void Resume() => scheduler.Resume();

    public void Reset(TrainConsistMotionState initialState)
    {
        var resetState = ValidateState(initialState ?? throw new ArgumentNullException(nameof(initialState)));
        State = routeLengthMeters is null
            ? resetState
            : ClampCarsToRoute(resetState, routeLengthMeters.Value);
        previousState = State;
        scheduler.Reset();
    }

    private static TrainConsistMotionState ClampCarsToRoute(
        TrainConsistMotionState state,
        double routeLengthMeters)
    {
        var cars = state.Cars.Select(car =>
        {
            if (car.DistanceMeters <= 0 && car.SpeedMetersPerSecond < 0)
                return car with { DistanceMeters = 0, SpeedMetersPerSecond = 0 };
            if (car.DistanceMeters >= routeLengthMeters && car.SpeedMetersPerSecond > 0)
                return car with { DistanceMeters = routeLengthMeters, SpeedMetersPerSecond = 0 };
            if (car.DistanceMeters < 0)
                return car with { DistanceMeters = 0 };
            if (car.DistanceMeters > routeLengthMeters)
                return car with { DistanceMeters = routeLengthMeters };
            return car;
        }).ToArray();
        return new TrainConsistMotionState(cars);
    }

    private static TrainConsistMotionState ValidateState(TrainConsistMotionState state)
    {
        ArgumentNullException.ThrowIfNull(state.Cars);
        if (state.Cars.Count == 0)
            throw new ArgumentException("A consist simulation requires at least one car.", nameof(state));
        foreach (var car in state.Cars)
        {
            if (!double.IsFinite(car.MassKg) || car.MassKg <= 0 ||
                !double.IsFinite(car.SpeedMetersPerSecond) || !double.IsFinite(car.DistanceMeters))
                throw new ArgumentException("Initial car mass must be positive and motion state values finite.", nameof(state));
        }
        return state;
    }
}

/// <summary>Interpolates display-only car poses between fixed-step states.</summary>
public static class TrainConsistMotionInterpolator
{
    public static TrainConsistMotionState Interpolate(
        TrainConsistMotionState previous,
        TrainConsistMotionState current,
        double alpha)
    {
        ArgumentNullException.ThrowIfNull(previous);
        ArgumentNullException.ThrowIfNull(current);
        if (previous.Cars.Count != current.Cars.Count)
            throw new ArgumentException("Render interpolation requires matching consist sizes.", nameof(current));
        if (!double.IsFinite(alpha))
            throw new ArgumentOutOfRangeException(nameof(alpha));
        var blend = Math.Clamp(alpha, 0, 1);
        var cars = new TrainCarMotionState[current.Cars.Count];
        for (var i = 0; i < cars.Length; i++)
        {
            var from = previous.Cars[i];
            var to = current.Cars[i];
            cars[i] = new TrainCarMotionState(
                to.MassKg,
                from.SpeedMetersPerSecond + (to.SpeedMetersPerSecond - from.SpeedMetersPerSecond) * blend,
                from.DistanceMeters + (to.DistanceMeters - from.DistanceMeters) * blend);
        }
        return new TrainConsistMotionState(cars);
    }
}

public sealed record TrainConsistForceFrame(
    IReadOnlyList<TrainCarForceBreakdown> CarForces,
    IReadOnlyList<double> CouplerForcesNewtons);

public sealed record TrainConsistSimulationSnapshot(
    TrainConsistMotionState MotionState,
    FixedStepSchedulerSnapshot ClockState,
    TrainBrakePipeState? BrakePipeState = null,
    TrainBrakeCylinderState? BrakeCylinderState = null,
    TrainBrakeDistributorState? BrakeDistributorState = null,
    IReadOnlyList<float>? AppliedTractionForceNewtonsByCar = null,
    IReadOnlyList<LocomotiveAxleDriveSnapshot?>? AxleDriveStatesByCar = null,
    IReadOnlyList<LocomotiveWheelSlipSnapshot?>? WheelSlipStatesByCar = null);

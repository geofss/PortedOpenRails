using OpenRails.Web.Parsing;

namespace OpenRails.Web.Simulation;

/// <summary>Maps a live cab-control value to its native CVF sprite-sheet frame.</summary>
public static class CabViewSpriteFrameSelector
{
    public static int SelectFrame(CabViewControlDefinition control, double value)
    {
        ArgumentNullException.ThrowIfNull(control);
        var columns = Math.Max(1, control.FramesX);
        var rows = Math.Max(1, control.FramesY);
        var frameCount = Math.Min(Math.Max(1, control.Frames), columns * rows);
        var range = control.Maximum - control.Minimum;
        var normalized = double.IsFinite(value) && double.IsFinite(range) && range > 0
            ? Math.Clamp((value - control.Minimum) / range, 0, 1)
            : 0;
        var frame = control.Positions.Count > 0
            ? control.Positions[Math.Clamp(
                (int)Math.Round(normalized * (control.Positions.Count - 1)),
                0, control.Positions.Count - 1)]
            : (int)Math.Round(normalized * (frameCount - 1));
        return Math.Clamp(frame, 0, frameCount - 1);
    }
}

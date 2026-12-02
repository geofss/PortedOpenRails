using System.Globalization;

namespace OpenRails.Web.Multiplayer;

/// <summary>One train-position record from the native Open Rails MOVE command.</summary>
public readonly record struct OpenRailsMovementRecord(
    string User,
    float SpeedMetresPerSecond,
    float TravelledMetres,
    int TrainNumber,
    int TileX,
    int TileZ,
    float X,
    float Z,
    int TrackNodeIndex,
    int CarCount,
    int Direction,
    int TrackDatabaseDirection,
    float TrainLengthMetres);

/// <summary>Parser for the 13-field movement records emitted by upstream MSGMove.</summary>
public static class OpenRailsMovementMessage
{
    public static IReadOnlyList<OpenRailsMovementRecord> Parse(string payload)
    {
        ArgumentNullException.ThrowIfNull(payload);
        var trimmed = payload.Trim();
        if (trimmed.Length == 0) return Array.Empty<OpenRailsMovementRecord>();

        var fields = trimmed.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        if (fields.Length % 13 != 0)
            throw new InvalidDataException("Native MOVE payload must contain complete 13-field train records.");

        var records = new List<OpenRailsMovementRecord>(fields.Length / 13);
        for (var i = 0; i < fields.Length; i += 13)
        {
            var user = fields[i];
            if (user.Length == 0 || user.Length > 128)
                throw new InvalidDataException("Native MOVE record has an invalid player identifier.");

            var speed = ParseFloat(fields[i + 1], "speed");
            var travelled = ParseFloat(fields[i + 2], "travelled distance");
            var trainNumber = ParseInt(fields[i + 3], "train number");
            var tileX = ParseInt(fields[i + 4], "tile X");
            var tileZ = ParseInt(fields[i + 5], "tile Z");
            var x = ParseFloat(fields[i + 6], "X");
            var z = ParseFloat(fields[i + 7], "Z");
            var trackNode = ParseInt(fields[i + 8], "track node");
            var carCount = ParseInt(fields[i + 9], "car count");
            var direction = ParseInt(fields[i + 10], "direction");
            var trackDirection = ParseInt(fields[i + 11], "track direction");
            var length = ParseFloat(fields[i + 12], "train length");

            if (carCount < 0 || carCount > 10000 || length < 0)
                throw new InvalidDataException("Native MOVE record contains an out-of-range consist size or length.");

            records.Add(new OpenRailsMovementRecord(user, speed, travelled, trainNumber, tileX, tileZ,
                x, z, trackNode, carCount, direction, trackDirection, length));
        }

        return records;
    }

    private static float ParseFloat(string value, string field)
    {
        if (!float.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out var result)
            || !float.IsFinite(result))
            throw new InvalidDataException($"Native MOVE {field} is not a finite invariant-culture number.");
        return result;
    }

    private static int ParseInt(string value, string field)
    {
        if (!int.TryParse(value, NumberStyles.Integer, CultureInfo.InvariantCulture, out var result))
            throw new InvalidDataException($"Native MOVE {field} is not a valid integer.");
        return result;
    }
}

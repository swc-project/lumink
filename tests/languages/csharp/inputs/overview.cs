using System.Linq;

namespace Observatory;

public sealed record Exposure(string Filter, double Seconds)
{
    public string? Observer { get; init; }
    public bool Completed => Seconds > 0;
}

public static class ExposureReport
{
    /// <summary>Sum only completed frames for the requested filter.</summary>
    public static string Total(Exposure[] frames, string filter)
    {
        var seconds = frames
            .Where(f => f.Filter == filter && f.Completed)
            .Sum(f => f.Seconds);

        return seconds switch
        {
            0 => "—",
            < 60 => $"{filter}\t{seconds:F1} s",
            _ => $"{filter}\t{seconds / 60:F2} min"
        };
    }
}

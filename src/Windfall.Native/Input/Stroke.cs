using Windfall.Core.Models;

namespace Windfall.Native.Input;

/// <summary>
/// The way a stroke goes through the points it is given. Whoever draws gives a few points along a curve and means the curve, so where the turns are gentle it is one, as a
/// hand would draw it. Sharp turns are corners, and so is a gentle one that stands alone between them: the wall of a house does not bend for the roof.
/// </summary>
internal static class Stroke
{
    // At each point of a circle of eight it turns 45 degrees, and that is meant to be round. A hexagon turns 60, and is not.
    private const double Sharp = 50 * Math.PI / 180;
    // So much longer than the one beside it, a side is straight, as those of a box with rounded corners are.
    private const double MuchLonger = 3;

    /// <returns>All the places on the way, the first and the last included. A point given twice is a corner.</returns>
    public static IEnumerable<ScreenPoint> Through(IReadOnlyList<ScreenPoint> points)
    {
        if (points.Count == 0) yield break;
        yield return points[0];
        var directions = DirectionsAt(points);
        for (var i = 1; i < points.Count; i++)
        {
            var (from, to) = (points[i - 1], points[i]);
            var side = V.Between(from, to);
            if (side.Length == 0) continue;
            var along = side / side.Length;
            // Towards a corner or an end it goes as it would in a circle: as much to the one side of the straight line at first as to the other at last.
            var (start, end) = (directions[i - 1] ?? Mirrored(directions[i], along), directions[i] ?? Mirrored(directions[i - 1], along));
            var isStraight = start.Dot(along) > 0.9999 && end.Dot(along) > 0.9999;
            var steps = isStraight ? Math.Clamp((int)Math.Ceiling(side.Length / 12), 1, 8) : Math.Clamp((int)Math.Ceiling(side.Length / 6), 2, 24);
            for (var s = 1; s <= steps; s++)
            {
                var t = s / (double)steps;
                var (t2, t3) = (t * t, t * t * t);
                var way = isStraight ? side * t : side * (3 * t2 - 2 * t3) + start * (side.Length * (t3 - 2 * t2 + t)) + end * (side.Length * (t3 - t2));
                yield return new ScreenPoint(from.X + (int)Math.Round(way.X), from.Y + (int)Math.Round(way.Y));
            }
        }
    }

    /// <summary>Which way it goes through each point, or null at a corner and at the ends.</summary>
    private static V?[] DirectionsAt(IReadOnlyList<ScreenPoint> points)
    {
        var last = points.Count - 1;
        // One that ends where it began has no ends.
        var isClosed = last > 2 && V.Between(points[0], points[last]).Length <= 3;
        (V Before, V After)? Around(int i) =>
            i > 0 && i < last ? (V.Between(points[i - 1], points[i]), V.Between(points[i], points[i + 1]))
            : isClosed ? (V.Between(points[last - 1], points[last]), V.Between(points[0], points[1])) : null;
        bool IsGentle(int i) => Around(i) is var (before, after) && before.Length > 0 && after.Length > 0 && Math.Acos(Math.Clamp(before.Dot(after) / (before.Length * after.Length), -1, 1)) <= Sharp;
        bool IsEnd(int i) => !isClosed && (i == 0 || i == last);
        int Next(int i, int by) => isClosed ? (i + by + last) % last : i + by;

        var directions = new V?[points.Count];
        for (var i = 0; i <= last; i++)
        {
            if (IsEnd(i) || !IsGentle(i)) continue;
            var (one, other) = (Next(i, -1), Next(i, 1));
            if (!IsGentle(one) && !IsGentle(other) && !(IsEnd(one) && IsEnd(other))) continue;
            var (before, after) = Around(i)!.Value;
            var way = before.Length > MuchLonger * after.Length ? before : after.Length > MuchLonger * before.Length ? after : before + after;
            directions[i] = way / way.Length;
        }
        return directions;
    }

    private static V Mirrored(V? direction, V along) => direction is { } d ? along * (2 * d.Dot(along)) + d * -1 : along;

    private readonly record struct V(double X, double Y)
    {
        public static V Between(ScreenPoint a, ScreenPoint b) => new(b.X - a.X, b.Y - a.Y);
        public double Length => Math.Sqrt(X * X + Y * Y);
        public double Dot(V o) => X * o.X + Y * o.Y;
        public static V operator +(V a, V b) => new(a.X + b.X, a.Y + b.Y);
        public static V operator *(V a, double k) => new(a.X * k, a.Y * k);
        public static V operator /(V a, double k) => new(a.X / k, a.Y / k);
    }
}

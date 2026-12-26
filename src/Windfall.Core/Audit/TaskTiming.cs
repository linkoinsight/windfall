using System.Diagnostics;
using System.Text.Json;
using Windfall.Core.Ipc;
using Windfall.Core.Safety;

namespace Windfall.Core.Audit;

public enum TaskTimeKind
{
    ReadingScreen,
    WindfallActing,
    WaitingForUser
}

/// <summary>
/// Per-task timing breakdown in seconds: how much time went to the AI thinking, to Windfall acting,
/// to reading the screen, and to waiting for the user to answer a confirmation prompt.
/// Never stores spoken text, window titles or secrets.
/// </summary>
public sealed record TaskTimingEntry(
    DateTimeOffset TimestampUtc,
    string Source,
    string Assistant,
    string? ThoughtGear,
    string Outcome,
    bool Succeeded,
    double TotalSeconds,
    double AiThinkingSeconds,
    double WindfallActingSeconds,
    double ReadingScreenSeconds,
    double WaitingForUserSeconds,
    int ToolCalls,
    int ReadingCalls,
    int ActingCalls)
{
    public string Summary =>
        WaitingForUserSeconds > 0
            ? FormattableString.Invariant(
                $"total {TotalSeconds:0.###}s (AI thinking {AiThinkingSeconds:0.###}s, acting {WindfallActingSeconds:0.###}s, reading {ReadingScreenSeconds:0.###}s, waiting for user {WaitingForUserSeconds:0.###}s; {ToolCalls} calls)")
            : FormattableString.Invariant(
                $"total {TotalSeconds:0.###}s (AI thinking {AiThinkingSeconds:0.###}s, acting {WindfallActingSeconds:0.###}s, reading {ReadingScreenSeconds:0.###}s; {ToolCalls} calls)");
}

public sealed class TaskTimingLogger
{
    private const long Largest = 4_000_000;
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    private readonly string _logPath;
    private readonly Lock _gate = new();

    public TaskTimingLogger(string? logPath = null)
    {
        _logPath = logPath ?? WindfallPaths.TaskTimingsPath;
    }

    public void Log(TaskTimingEntry entry)
    {
        try
        {
            var dir = Path.GetDirectoryName(_logPath);
            if (!string.IsNullOrEmpty(dir))
                Directory.CreateDirectory(dir);

            var line = JsonSerializer.Serialize(entry, JsonOptions);

            lock (_gate)
            {
                File.AppendAllText(_logPath, line + Environment.NewLine);
                if (new FileInfo(_logPath) is { Length: > Largest })
                {
                    var lines = File.ReadAllLines(_logPath);
                    File.WriteAllLines(_logPath, lines[(lines.Length / 2)..]);
                }
            }
        }
        catch
        {
            // Timing logs must never disrupt desktop actions.
        }
    }

    public string[] ReadLines()
    {
        lock (_gate)
        {
            try { return File.ReadAllLines(_logPath); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { return []; }
        }
    }

    public IReadOnlyList<TaskTimingEntry> ReadEntries()
    {
        var lines = ReadLines();
        var entries = new List<TaskTimingEntry>(lines.Length);
        foreach (var line in lines)
        {
            if (string.IsNullOrWhiteSpace(line)) continue;
            try
            {
                if (JsonSerializer.Deserialize<TaskTimingEntry>(line, JsonOptions) is { } entry)
                    entries.Add(entry);
            }
            catch (JsonException)
            {
                // Ignore a partially written or malformed line.
            }
        }
        return entries;
    }

    public void Forget()
    {
        lock (_gate)
        {
            try { File.Delete(_logPath); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* In use; leave for next try. */ }
        }
    }
}

/// <summary>
/// Tracks non-overlapping timing buckets for each task (AI thinking, Windfall acting, reading the screen,
/// and waiting for user confirmation). Works both for built-in voice/assistant tasks and for external
/// MCP clients (such as Claude Code or Antigravity calling Windfall tools directly).
/// </summary>
public sealed class TaskTimingTracker : IDisposable
{
    private readonly TaskTimingLogger _logger;
    private readonly Func<long> _getTicks;
    private readonly long _tickFrequency;
    private readonly Func<DateTimeOffset> _getUtcNow;
    private readonly TimeSpan _mcpIdleTimeout;
    private readonly Lock _gate = new();
    private readonly Timer _mcpIdleTimer;

    private Session? _explicit;
    private Session? _implicitMcp;
    private bool _disposed;

    /// <summary>What was written down about earlier requests is taken away.</summary>
    public void Forget() => _logger.Forget();

    public TaskTimingTracker(
        TaskTimingLogger logger,
        Func<long>? getTicks = null,
        long? tickFrequency = null,
        Func<DateTimeOffset>? getUtcNow = null,
        TimeSpan? mcpIdleTimeout = null)
    {
        _logger = logger;
        _getTicks = getTicks ?? Stopwatch.GetTimestamp;
        _tickFrequency = tickFrequency ?? Stopwatch.Frequency;
        _getUtcNow = getUtcNow ?? (() => DateTimeOffset.UtcNow);
        _mcpIdleTimeout = mcpIdleTimeout ?? TimeSpan.FromSeconds(15);
        _mcpIdleTimer = new Timer(_ => FlushImplicitMcp(), null, Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);
    }

    /// <summary>Starts timing an explicit task such as an assistant turn, fast-path command or saved routine.</summary>
    public TaskTimingHandle BeginTask(
        string source,
        string assistant = "",
        string? thoughtGear = null,
        bool hasAi = true,
        TimeSpan initialReading = default)
    {
        Session? flushedMcp = null;
        Session session;
        var now = _getTicks();
        var initialReadTicks = ToTicks(initialReading);

        lock (_gate)
        {
            if (_implicitMcp is { } pending && !pending.Completed)
            {
                flushedMcp = pending;
                _implicitMcp = null;
                DisarmTimerLocked();
            }

            session = new Session(source, assistant, thoughtGear, hasAi, isImplicitMcp: false, now, initialReadTicks);
            _explicit = session;
        }

        if (flushedMcp is not null)
            WriteFinalized(flushedMcp, flushedMcp.LastActivityTicks, "completed", succeeded: true, assistantOverride: null);

        return new TaskTimingHandle(this, session);
    }

    /// <summary>Measures a screen-reading or acting span inside the currently active task.</summary>
    public IDisposable Measure(TaskTimeKind kind, bool countAsToolCall = false)
    {
        var now = _getTicks();
        Session? target;
        lock (_gate)
        {
            target = _explicit ?? _implicitMcp;
            if (target is null || target.Completed)
                return NoOpScope.Instance;

            target.BeginSpanLocked(kind, countAsToolCall, now);
            if (target.IsImplicitMcp)
                DisarmTimerLocked();
        }

        return new SpanScope(this, target, kind);
    }

    /// <summary>
    /// Tracks an incoming IPC method call. When an explicit task is running, adds to it;
    /// otherwise groups consecutive MCP tool calls from an external assistant into an implicit MCP task.
    /// </summary>
    public IDisposable TrackIpc(string method)
    {
        var classified = ClassifyIpcMethod(method);
        if (classified is null)
            return NoOpScope.Instance;

        var (kind, startsImplicitTask) = classified.Value;
        var now = _getTicks();
        Session? target;

        lock (_gate)
        {
            if (_disposed)
                return NoOpScope.Instance;

            target = _explicit;
            if (target is null)
            {
                if (_implicitMcp is { Completed: false } existing)
                {
                    target = existing;
                }
                else if (startsImplicitTask)
                {
                    target = new Session("mcp", "mcp", thoughtGear: null, hasAi: true, isImplicitMcp: true, now, initialReadTicks: 0);
                    _implicitMcp = target;
                }
                else
                {
                    return NoOpScope.Instance;
                }
            }

            target.BeginSpanLocked(kind, countAsToolCall: true, now);
            if (target.IsImplicitMcp)
                DisarmTimerLocked();
        }

        return new SpanScope(this, target, kind);
    }

    /// <summary>Pauses acting, reading and AI thinking clocks while a confirmation card waits for the user.</summary>
    public IDisposable MeasureWaitingForUser() => Measure(TaskTimeKind.WaitingForUser, countAsToolCall: false);

    /// <summary>Flushes any open implicit MCP session immediately (for shutdown or tests).</summary>
    public void FlushPending() => FlushImplicitMcp();

    public void Dispose()
    {
        Session? pending;
        lock (_gate)
        {
            if (_disposed) return;
            _disposed = true;
            pending = _implicitMcp;
            _implicitMcp = null;
            DisarmTimerLocked();
        }

        _mcpIdleTimer.Dispose();
        if (pending is not null)
            WriteFinalized(pending, pending.LastActivityTicks, "completed", succeeded: true, assistantOverride: null);
    }

    internal void Complete(Session session, string outcome, bool succeeded, string? assistantOverride)
    {
        var now = _getTicks();
        lock (_gate)
        {
            if (ReferenceEquals(_explicit, session))
                _explicit = null;
        }
        WriteFinalized(session, now, outcome, succeeded, assistantOverride);
    }

    private void EndSpan(Session session, TaskTimeKind kind)
    {
        var now = _getTicks();
        lock (_gate)
        {
            if (session.Completed)
                return;

            session.EndSpanLocked(kind, now);
            if (session.IsImplicitMcp && ReferenceEquals(_implicitMcp, session) && !session.HasOpenSpans && !_disposed)
                ArmTimerLocked();
        }
    }

    private void FlushImplicitMcp()
    {
        Session? pending;
        lock (_gate)
        {
            pending = _implicitMcp;
            if (pending is null || pending.Completed || pending.HasOpenSpans)
                return;
            _implicitMcp = null;
            DisarmTimerLocked();
        }

        // Trim at the end of the last tool call so the idle timeout itself is never counted as AI thinking.
        WriteFinalized(pending, pending.LastActivityTicks, "completed", succeeded: true, assistantOverride: null);
    }

    private void WriteFinalized(Session session, long endTicks, string outcome, bool succeeded, string? assistantOverride)
    {
        TaskTimingEntry? entry;
        lock (_gate)
        {
            entry = session.TryCompleteLocked(endTicks, outcome, succeeded, assistantOverride, _tickFrequency, _getUtcNow());
        }

        if (entry is not null)
            _logger.Log(entry);
    }

    private void ArmTimerLocked()
    {
        if (_disposed) return;
        try { _mcpIdleTimer.Change(_mcpIdleTimeout, Timeout.InfiniteTimeSpan); }
        catch (ObjectDisposedException) { }
    }

    private void DisarmTimerLocked()
    {
        try { _mcpIdleTimer.Change(Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan); }
        catch (ObjectDisposedException) { }
    }

    private long ToTicks(TimeSpan duration) =>
        duration <= TimeSpan.Zero ? 0L : (long)Math.Round(duration.TotalSeconds * _tickFrequency);

    internal static (TaskTimeKind Kind, bool StartsImplicitTask)? ClassifyIpcMethod(string method) => method switch
    {
        IpcMethods.GetWorld or IpcMethods.ListWindows or IpcMethods.Inspect or IpcMethods.Screenshot =>
            (TaskTimeKind.ReadingScreen, true),
        IpcMethods.ActBatch or IpcMethods.WebBeside or IpcMethods.MacroRun or IpcMethods.OverlayGuide or IpcMethods.OverlayClear =>
            (TaskTimeKind.WindfallActing, true),
        IpcMethods.ShowHudCard or IpcMethods.Speak or IpcMethods.MacroSaveLast or IpcMethods.MemoryRemember or IpcMethods.MemoryForget =>
            (TaskTimeKind.WindfallActing, false),
        _ => null
    };

    private sealed class NoOpScope : IDisposable
    {
        public static readonly NoOpScope Instance = new();
        public void Dispose() { }
    }

    private sealed class SpanScope(TaskTimingTracker tracker, Session session, TaskTimeKind kind) : IDisposable
    {
        private int _ended;

        public void Dispose()
        {
            if (Interlocked.Exchange(ref _ended, 1) == 0)
                tracker.EndSpan(session, kind);
        }
    }

    internal sealed class Session
    {
        private readonly string _source;
        private readonly string _assistant;
        private readonly string? _thoughtGear;
        private readonly bool _hasAi;

        private long _lastTransitionTicks;
        private long _readingTicks;
        private long _actingTicks;
        private long _waitingTicks;
        private long _thinkingTicks;
        private int _readingDepth;
        private int _actingDepth;
        private int _waitingDepth;
        private int _toolCalls;
        private int _readingCalls;
        private int _actingCalls;

        public bool IsImplicitMcp { get; }
        public long LastActivityTicks { get; private set; }
        public bool Completed { get; private set; }
        public bool HasOpenSpans => _readingDepth > 0 || _actingDepth > 0 || _waitingDepth > 0;

        public Session(string source, string assistant, string? thoughtGear, bool hasAi, bool isImplicitMcp, long startTicks, long initialReadTicks)
        {
            _source = source;
            _assistant = assistant;
            _thoughtGear = thoughtGear;
            _hasAi = hasAi;
            IsImplicitMcp = isImplicitMcp;
            _lastTransitionTicks = startTicks;
            LastActivityTicks = startTicks;
            _readingTicks = Math.Max(0L, initialReadTicks);
        }

        public void BeginSpanLocked(TaskTimeKind kind, bool countAsToolCall, long nowTicks)
        {
            if (Completed) return;
            AdvanceLocked(nowTicks);

            switch (kind)
            {
                case TaskTimeKind.ReadingScreen:
                    _readingDepth++;
                    if (countAsToolCall) { _toolCalls++; _readingCalls++; }
                    break;
                case TaskTimeKind.WindfallActing:
                    _actingDepth++;
                    if (countAsToolCall) { _toolCalls++; _actingCalls++; }
                    break;
                case TaskTimeKind.WaitingForUser:
                    _waitingDepth++;
                    break;
            }
            LastActivityTicks = Math.Max(LastActivityTicks, nowTicks);
        }

        public void EndSpanLocked(TaskTimeKind kind, long nowTicks)
        {
            if (Completed) return;
            AdvanceLocked(nowTicks);

            switch (kind)
            {
                case TaskTimeKind.ReadingScreen:
                    if (_readingDepth > 0) _readingDepth--;
                    break;
                case TaskTimeKind.WindfallActing:
                    if (_actingDepth > 0) _actingDepth--;
                    break;
                case TaskTimeKind.WaitingForUser:
                    if (_waitingDepth > 0) _waitingDepth--;
                    break;
            }
            LastActivityTicks = Math.Max(LastActivityTicks, nowTicks);
        }

        public TaskTimingEntry? TryCompleteLocked(
            long endTicks,
            string outcome,
            bool succeeded,
            string? assistantOverride,
            long tickFrequency,
            DateTimeOffset nowUtc)
        {
            if (Completed) return null;
            if (endTicks > _lastTransitionTicks)
                AdvanceLocked(endTicks);
            Completed = true;

            var totalTicks = _thinkingTicks + _actingTicks + _readingTicks + _waitingTicks;
            double Sec(long ticks) => Math.Round((double)ticks / tickFrequency, 3, MidpointRounding.AwayFromZero);

            return new TaskTimingEntry(
                TimestampUtc: nowUtc,
                Source: _source,
                Assistant: string.IsNullOrEmpty(assistantOverride) ? _assistant : assistantOverride,
                ThoughtGear: _thoughtGear,
                Outcome: outcome,
                Succeeded: succeeded,
                TotalSeconds: Sec(totalTicks),
                AiThinkingSeconds: Sec(_thinkingTicks),
                WindfallActingSeconds: Sec(_actingTicks),
                ReadingScreenSeconds: Sec(_readingTicks),
                WaitingForUserSeconds: Sec(_waitingTicks),
                ToolCalls: _toolCalls,
                ReadingCalls: _readingCalls,
                ActingCalls: _actingCalls);
        }

        private void AdvanceLocked(long nowTicks)
        {
            var delta = nowTicks - _lastTransitionTicks;
            if (delta <= 0) return;

            // Priority ensures nested spans are never double-counted: user confirmation pauses acting/reading/thinking.
            if (_waitingDepth > 0) _waitingTicks += delta;
            else if (_readingDepth > 0) _readingTicks += delta;
            else if (_actingDepth > 0) _actingTicks += delta;
            else if (_hasAi) _thinkingTicks += delta;

            _lastTransitionTicks = nowTicks;
        }
    }
}

public sealed class TaskTimingHandle : IDisposable
{
    private readonly TaskTimingTracker _tracker;
    private readonly TaskTimingTracker.Session _session;
    private int _completed;

    internal TaskTimingHandle(TaskTimingTracker tracker, TaskTimingTracker.Session session)
    {
        _tracker = tracker;
        _session = session;
    }

    public void Complete(string outcome, bool succeeded, string? assistant = null)
    {
        if (Interlocked.Exchange(ref _completed, 1) == 0)
            _tracker.Complete(_session, outcome, succeeded, assistant);
    }

    public void Dispose() => Complete("stopped", succeeded: false);
}

using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using Windfall.Core.Formatting;

namespace Windfall.Core.Models;

public readonly record struct ScreenPoint(int X, int Y);

public readonly record struct ScreenRect(int X, int Y, int Width, int Height)
{
    public int Right => X + Width;
    public int Bottom => Y + Height;
    public int CenterX => X + Width / 2;
    public int CenterY => Y + Height / 2;
    public bool IsEmpty => Width <= 0 || Height <= 0;

    public bool Contains(int px, int py) =>
        !IsEmpty && px >= X && px <= Right && py >= Y && py <= Bottom;

    public bool Intersects(ScreenRect other) =>
        !IsEmpty && !other.IsEmpty &&
        X < other.Right && Right > other.X &&
        Y < other.Bottom && Bottom > other.Y;

    public ScreenRect Intersect(ScreenRect other)
    {
        var left = Math.Max(X, other.X);
        var top = Math.Max(Y, other.Y);
        var right = Math.Min(Right, other.Right);
        var bottom = Math.Min(Bottom, other.Bottom);
        return right > left && bottom > top
            ? new ScreenRect(left, top, right - left, bottom - top)
            : new ScreenRect(0, 0, 0, 0);
    }
}

[Flags]
public enum UiaCapabilities
{
    None = 0,
    Invoke = 1 << 0,
    Value = 1 << 1,
    SelectionItem = 1 << 2,
    Toggle = 1 << 3,
    ExpandCollapse = 1 << 4
}

public sealed record WindowInfo(
    long Handle,
    string Title,
    string ProcessName,
    int ProcessId,
    ScreenRect Bounds,
    bool IsForeground,
    bool IsMinimized,
    bool IsElevated,
    bool IsPrivacyExcluded)
{
    /// <summary>Its program is stuck just now. Windows shows a picture in its place, and nothing that is pressed or typed gets there.</summary>
    public bool IsNotAnswering { get; init; }

    /// <summary>One of Windows' own boxes, such as the one for opening and saving files. An assistant has no use for knowing it.</summary>
    [JsonIgnore]
    public bool IsDialog { get; init; }

    /// <summary>What lies behind all windows. It has no name, or one that nobody has ever seen.</summary>
    public bool IsTheDesktop() => Title is "" or "Program Manager" && ProcessName.Equals("explorer", StringComparison.OrdinalIgnoreCase);

    /// <summary>What a private window is called. Its own title can hold the name of a page, a bank or an account, and titles go to the assistant and the log.</summary>
    public const string Private = "Private window";

    /// <summary>
    /// The window as it can be told about: a private one is there, and that is all there is to say. Never a property: what is sent to an assistant holds every
    /// property, so a window that has a window for one can never be sent.
    /// </summary>
    public WindowInfo ToDiscreet() => IsPrivacyExcluded ? this with { Title = Private, ProcessName = string.Empty } : this;
}

/// <param name="State">How it is set, where the program says so: on, off, selected, open.</param>
/// <param name="IsOnTop">It is in a menu, a list or a small window that has come down over the rest of the window.</param>
public sealed record UiElementNode(
    int Id,
    string ControlType,
    string Name,
    string? AutomationId,
    string? Value,
    ScreenRect Bounds,
    bool IsEnabled,
    bool IsKeyboardFocusable,
    bool IsPassword,
    bool IsOffscreen,
    int Depth,
    int? ParentId,
    UiaCapabilities Capabilities = UiaCapabilities.None,
    string? State = null,
    bool IsOnTop = false);

/// <summary>Something in the window that has to be scrolled to before it can be seen.</summary>
public sealed record OutOfSight(string ControlType, string Name);

/// <param name="OutOfSight">The first of what can be scrolled to in the window, in the order it comes there.</param>
/// <param name="OutOfSightCount">How many there are in all.</param>
/// <param name="RanOutOfTime">The program was so slow to tell about its controls that only some of them are here.</param>
/// <param name="IsMenuOpen">A menu is open, and only what is in it is here. The window under it can not be used before the menu is closed.</param>
/// <param name="MissesPage">A browser that has not told what is on its page yet, and may within a second. Its own buttons are here.</param>
public sealed record UiTreeSnapshot(
    long SnapshotId,
    DateTimeOffset CapturedAtUtc,
    WindowInfo TargetWindow,
    IReadOnlyList<UiElementNode> Elements,
    int TotalVisited,
    bool Truncated,
    bool RanOutOfTime = false,
    IReadOnlyList<OutOfSight>? OutOfSight = null,
    int OutOfSightCount = 0,
    bool IsMenuOpen = false,
    bool MissesPage = false);

public sealed record FocusedInputInfo(
    string ControlType,
    string Name,
    string CurrentText,
    ScreenRect Bounds);

public sealed record WorldSnapshot(
    DateTimeOffset CapturedAtUtc,
    WindowInfo? ActiveWindow,
    IReadOnlyList<WindowInfo> VisibleWindows,
    UiTreeSnapshot? ActiveUiTree,
    string? SelectedText,
    IReadOnlyList<string> DynamicHotwords,
    FocusedInputInfo? FocusedInput = null,
    // Windows shows a screen of its own that no program gets to.
    bool IsShutOut = false);

public sealed record ScreenshotRequest(
    string Scope = "active_window",
    long? WindowHandle = null,
    int MaxEdge = 1280,
    int JpegQuality = 75,
    bool AnnotateSetOfMark = true,
    bool SkipIfUnchanged = true);

public sealed record ScreenshotResult(
    bool Unchanged,
    string? ImageBase64,
    string MimeType,
    int ImageWidth,
    int ImageHeight,
    ScreenRect SourceBounds,
    double ScaleX,
    double ScaleY,
    string HashHex,
    int RedactedWindowCount,
    int AnnotatedElementCount,
    WindowInfo? TargetWindow,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Numbers = null);

/// <summary>What part of the screen a picture showed, and how large. With that a place in the picture is a place on the screen.</summary>
/// <param name="Over">Windows that lay over the pictured one, and are in the picture too.</param>
public sealed record PictureTaken(ScreenRect Of, int Width, int Height, long? Window, IReadOnlyList<(long Window, ScreenRect At)>? Over = null)
{
    public bool Holds(int x, int y) => x >= 0 && y >= 0 && x < Width && y < Height;

    public ScreenPoint OnScreen(int x, int y) =>
        new(Of.X + Math.Min(Of.Width - 1, (int)Math.Round(x * (double)Of.Width / Math.Max(1, Width))), Of.Y + Math.Min(Of.Height - 1, (int)Math.Round(y * (double)Of.Height / Math.Max(1, Height))));
}

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum BrainGear
{
    Auto,
    Lite,
    Pro
}

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum WindowSnapPosition
{
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Maximize,
    Minimize,
    Restore,
    Center
}

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum ActionKind
{
    ClickId,
    InvokeOrClickId,
    ClickSemantic,
    DoubleClickId,
    RightClickId,
    HoverId,
    ClickXy,
    DoubleClickXy,
    RightClickXy,
    HoverXy,
    TypeText,
    SetValueOrType,
    KeyCombo,
    Scroll,
    Drag,
    DrawPath,
    FocusWindow,
    OpenOrFocusApp,
    OpenUrl,
    LaunchApp,
    SnapWindow,
    WaitMs,
    WaitUiChange
}

public sealed record ActionStep(
    ActionKind Kind,
    int? ElementId = null,
    string? TargetName = null,
    string? ControlType = null,
    int? X = null,
    int? Y = null,
    int? ToX = null,
    int? ToY = null,
    string? Text = null,
    string? Value = null,
    string? Url = null,
    string? Keys = null,
    int? ScrollDelta = null,
    long? WindowHandle = null,
    string? AppOrTitle = null,
    WindowSnapPosition? Snap = null,
    int? TimeoutMs = null,
    bool ClearFirst = false,
    bool OpenNewTabIfRunning = false,
    // The program it was done in, for a step in a saved routine. It is done there and nowhere else.
    string? Program = null,
    // Up to 5000 ms to wait mid-batch for a named control (TargetName without ElementId) to appear before judging and acting.
    int? WaitMs = null,
    // 2 to 64 screen coordinates for DrawPath: gentle turns become curves, sharp ones corners.
    IReadOnlyList<ScreenPoint>? Points = null,
    // The places are as they are seen in the latest picture, and not on the screen.
    bool InPicture = false,
    // What stands there is meant to be written in: they asked for that, or it came with something that was just made, such as a signature. See InputExecutor.HoldsTheirs.
    bool InTheirText = false,
    // For what comes up only sometimes, such as a question whether to replace a file: done when its control is there, and left out when it is not.
    bool IfThere = false)
{
    /// <summary>What the Start menu calls the program. Only Windfall itself finds that out: whoever asks cannot give a program another name.</summary>
    [JsonIgnore]
    public string? InStartMenu { get; init; }

    [JsonIgnore]
    public string EffectiveText => Text ?? Value ?? Url ?? string.Empty;
}

/// <param name="ExpectedWindow">The window the user was in when they asked. Keys and text without a target go there and nowhere else.</param>
/// <param name="PatienceMs">How long to wait for a control or a program that is not there yet. Nobody looks between the steps of a saved routine. Only Windfall itself says so.</param>
/// <param name="ThenLook">Optional read right after the batch finishes ("none", "controls", "text", or "screenshot") to avoid a follow-up inspect/screenshot round.</param>
public sealed record ActionBatchRequest(
    IReadOnlyList<ActionStep> Steps,
    bool? DryRunOverride = null,
    string? IntentSummary = null,
    string? WorkspacePath = null,
    long? ExpectedWindow = null,
    [property: JsonIgnore] int PatienceMs = 0,
    string? ThenLook = null)
{
    /// <summary>Whether it is the work in the background that asks. Only Windfall itself says so.</summary>
    [JsonIgnore]
    public bool ForWork { get; init; }

    /// <summary>What the assistant is called that asks, when it is known. Only Windfall itself says so.</summary>
    [JsonIgnore]
    public string? Assistant { get; init; }

    /// <summary>What the assistant calls it, which says more than the name of a button: "Claude Code: “Send the letter to Anna”". It is only what it says, and nothing that has been seen.</summary>
    [JsonIgnore]
    public string? Said => Assistant is { Length: > 0 } who && !string.IsNullOrWhiteSpace(IntentSummary) ? $"{who}: “{PlainWords.AsWritten(PlainWords.Short(IntentSummary, 160))}”" : null;

    /// <summary>
    /// What can only be meant in one way is taken in that way: a program's name in the other of the two places for a name, and a wait that is told only by how long it is.
    /// Before anything else, so that what is judged and asked about is what is done.
    /// </summary>
    public static void TakeAsMeant(JsonNode? request)
    {
        foreach (var step in ((request as JsonObject)?["steps"] as JsonArray ?? []).OfType<JsonObject>())
        {
            var kind = step["kind"]?.ToString();
            var wait = Told("waitMs") is JsonValue w && w.TryGetValue<int>(out var ms) && ms > 0 ? ms : 0;
            if (kind is null && wait > 0 && step.Count == 1) step["kind"] = kind = nameof(ActionKind.WaitMs);
            if (Is(ActionKind.WaitMs) && wait > 0 && Told("timeoutMs") is null) step["timeoutMs"] = wait;
            if ((Is(ActionKind.OpenOrFocusApp) || Is(ActionKind.LaunchApp)) && string.IsNullOrWhiteSpace(Told("appOrTitle")?.ToString())
                && Told("targetName") is JsonValue n && n.TryGetValue<string>(out var name) && !string.IsNullOrWhiteSpace(name)) step["appOrTitle"] = name;

            bool Is(ActionKind one) => string.Equals(kind, one.ToString(), StringComparison.OrdinalIgnoreCase);
            // Read as it is read afterwards: in large or small letters.
            JsonNode? Told(string what) => step.FirstOrDefault(p => string.Equals(p.Key, what, StringComparison.OrdinalIgnoreCase)).Value;
        }
    }

    /// <summary>What to say to an assistant that has made up a kind of step, so that it can put it right at once.</summary>
    public static string? Problem(JsonNode? request)
    {
        if (request?["steps"] is not JsonArray steps) return null;
        for (var i = 0; i < steps.Count; i++)
        {
            if (steps[i] is not JsonObject step) continue;
            var kind = step["kind"] is JsonValue v && v.TryGetValue<string>(out var word) ? word : null;
            if (kind is not null && Enum.TryParse<ActionKind>(kind, ignoreCase: true, out _) && !char.IsDigit(kind.TrimStart('-', ' ').FirstOrDefault())) continue;
            return $"Nothing done: step {i + 1} {(kind is null ? "has no kind" : $"is a '{(kind.Length > 40 ? kind[..40] : kind)}', which there is not")}. The kinds are {string.Join(", ", Enum.GetNames<ActionKind>())}.";
        }
        return null;
    }
}

/// <param name="Verified">
/// True when the result was read back and is right, false when it was looked for and not seen, null when there was nothing to check it against.
/// </param>
public sealed record ActionStepOutcome(
    int Index,
    ActionKind Kind,
    bool Executed,
    bool DryRun,
    bool Blocked,
    string Status,
    string? Detail = null,
    ScreenRect? TargetBounds = null,
    bool? Verified = null);

/// <param name="Unconfirmed">Steps that were carried out but whose effect could not be seen.</param>
/// <param name="Appeared">Controls that came up on the screen (a menu, popup, dialog, OpenUrl page, early-stop state, or thenLook controls/text), with their [numbers], ready to use without reading the window again.</param>
/// <param name="Screenshot">Optional post-batch screenshot returned when thenLook is "screenshot".</param>
public sealed record ActionBatchResult(
    bool Succeeded,
    bool InterruptedByHuman,
    bool EmergencyStopped,
    bool ConfirmationDenied,
    bool UacBlocked,
    long ElapsedMs,
    string Summary,
    IReadOnlyList<ActionStepOutcome> Outcomes,
    int Unconfirmed = 0,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Appeared = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] ScreenshotResult? Screenshot = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? AlsoOpened = null)
{
    public const string OnlyTold = "dry_run_preview";

    /// <summary>True when it was looked at what would be done, and nothing was.</summary>
    [JsonIgnore]
    public bool IsOnlyTold => Succeeded && Outcomes.Any(o => o.Status == OnlyTold);
}

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum OverlayAnnotationKind
{
    Ring,
    Box,
    Arrow,
    Callout
}

/// <param name="Bounds">Where it is on the screen. Not needed with <paramref name="ElementId"/>.</param>
/// <param name="ElementId">The number of the control, which is followed when it moves.</param>
/// <param name="InPicture">The place is given as it is in the latest picture of the screen.</param>
public sealed record OverlayAnnotation(
    OverlayAnnotationKind Kind = OverlayAnnotationKind.Ring,
    ScreenRect Bounds = default,
    string? Label = null,
    string ColorHex = "#38BDF8",
    int? StepNumber = null,
    int? ElementId = null,
    bool InPicture = false,
    // Where a place without a number belongs, so that it is not pointed out on top of something else. Windfall fills it in.
    long? Window = null);

/// <param name="MoreToCome">The next step cannot be shown until this one is done. The assistant is told when it is.</param>
public sealed record OverlayGuideRequest(
    IReadOnlyList<OverlayAnnotation> Annotations,
    string? BannerText = null,
    bool ClearExisting = true,
    bool AutoAdvanceSteps = true,
    bool MoreToCome = false);

public sealed record HudCardRequest(
    string Title,
    string Body,
    int DurationMs = 10000);

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum SafetyMode
{
    DryRun,
    TieredLive,
    FullLive
}

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum RiskTier
{
    ReadOnly,
    Benign,
    Elevated,
    Destructive,
    Forbidden
}

public sealed record RiskDecision(
    RiskTier Tier,
    bool AllowedWithoutConfirm,
    bool HardBlocked,
    bool RequiresConfirmation,
    string Reason)
{
    /// <summary>The command that is about to start, to be shown exactly as it is.</summary>
    public string? Command { get; init; }

    /// <summary>Whether a yes has to be pressed and not only said, although it is not destructive: it may cost money, runs something, or lets somebody in.</summary>
    public bool TakesClick { get; init; }

    /// <summary>The control that it was decided for, when that is another one than the step is meant for.</summary>
    public UiElementNode? About { get; init; }
}

[JsonConverter(typeof(JsonStringEnumConverter))]
public enum AgentVisualState
{
    Idle,
    Listening,
    Thinking,
    Acting,
    GuideMode,
    AwaitingConfirmation,
    Paused,
    EmergencyStopped
}

public sealed record SafetyStatus(
    SafetyMode Mode,
    AgentVisualState VisualState,
    bool IsPaused,
    bool EmergencyStopLatched,
    bool VoiceSessionActive,
    bool WakeWordEnabled,
    string? LastInterruptReason,
    string ActiveWindowTitle,
    bool ActiveWindowElevated);

public sealed record MacroParameter(
    string Name,
    string Description,
    string? DefaultValue = null);

public sealed record MacroDefinition(
    string Name,
    string Description,
    string Scope,
    IReadOnlyList<string> VoiceTriggers,
    IReadOnlyList<MacroParameter> Parameters,
    IReadOnlyList<ActionStep> Steps,
    DateTimeOffset CreatedAtUtc);

public sealed record AuditEntry(
    DateTimeOffset TimestampUtc,
    string EventType,
    string Mode,
    string WindowTitle,
    string ProcessName,
    string Summary,
    bool Succeeded,
    string? Detail = null);

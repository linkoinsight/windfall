using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Windows.Automation;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Capture;
using Windfall.Native.Uia;
using Windfall.Native.Win32;

namespace Windfall.Native.Input;

/// <summary>What the screen looked like before a click, to tell afterwards whether anything came of it.</summary>
internal sealed class ClickWatch
{
    private const int WaitMs = 450;
    private const int StillMs = 40;

    private static readonly HashSet<string> LightsUp = new(StringComparer.OrdinalIgnoreCase) { "Button", "SplitButton", "MenuItem", "Hyperlink", "TabItem", "CheckBox", "RadioButton" };

    /// <summary>What one can write in, or what may hide such a place without telling.</summary>
    private static readonly HashSet<string> TakesText = new(StringComparer.OrdinalIgnoreCase) { "Edit", "Document", "ComboBox", "Spinner", "Text", "Group", "Custom", "Pane", "Window", NotKnown };

    /// <summary>For a place where the program does not say what lies there.</summary>
    public const string NotKnown = "Unknown";

    private readonly UiElementNode _pressed;
    private readonly AutomationElement? _handle;
    private readonly WindowInfo? _window;
    private readonly nint _front;
    private readonly string _title;
    private readonly ScreenFrame? _frame;
    private readonly ScreenRect[] _ignore;
    private readonly (int X, int Y) _at;
    private readonly ScreenRect? _writtenIn;
    private bool _isRight;

    private ClickWatch(UiElementNode pressed, WindowInfo? window, AutomationElement? handle, (int X, int Y) at)
    {
        _at = at;
        _pressed = pressed;
        _handle = handle;
        _window = window;
        _front = NativeMethods.GetForegroundWindow();
        _title = window is null ? string.Empty : WindowEnumerator.GetWindowTitle(new nint(window.Handle));

        // A picture says something only while the window itself is what one sees there.
        var sw = Stopwatch.StartNew();
        var frame = window is { IsMinimized: false } && !window.Bounds.IsEmpty && IsInView(pressed, window)
            ? TryCapture(window.Bounds.Intersect(WindowEnumerator.GetVirtualScreenBounds()))
            : null;

        // Pressing a button takes the highlight away from the control that had it, and that is not a result either.
        var focused = LiveElementReader.Focused(250)?.Node;
        _ignore = [Around(pressed.Bounds), .. focused is null ? [] : Highlight(focused)];
        // The cursor that stands in another field blinks on, whatever is pressed.
        if (focused is { ControlType: "Edit" or "Document" or "ComboBox" or "Spinner", Bounds: { IsEmpty: false } field } && !field.Contains(at.X, at.Y)) _writtenIn = Around(field);

        // Where a video or an animation is already playing, a difference afterwards proves nothing.
        if (frame is null) return;
        if (sw.ElapsedMilliseconds < StillMs) Thread.Sleep(StillMs - (int)sw.ElapsedMilliseconds);
        if (TryCapture(frame.Bounds) is { } next && !next.DiffersFrom(frame)) _frame = next;
    }

    /// <param name="right">A right click is there to open a menu, not to put the cursor in a field.</param>
    /// <param name="at">Where the click goes, when that is not the middle of the control.</param>
    public static ClickWatch Start(UiElementNode pressed, WindowInfo? window, AutomationElement? handle, bool right = false, (int X, int Y)? at = null) =>
        new(pressed, window, handle, at ?? (pressed.Bounds.CenterX, pressed.Bounds.CenterY)) { _isRight = right };

    /// <summary>All that was seen of the click is the thin line that shows where one writes.</summary>
    public bool PutCursor { get; private set; }

    /// <returns>True when something changed, false when nothing did, null when the window could not be watched.</returns>
    public async Task<bool?> SawChangeAsync(CancellationToken ct)
    {
        var sw = Stopwatch.StartNew();
        var frame = _frame;
        // A click in a text field is there to put the cursor in it, which shows as nothing but a thin blinking line.
        if (!_isRight && !LightsUp.Contains(_pressed.ControlType) && CursorIsHere()) return true;
        while (true)
        {
            if (AnotherWindowCameUp()) return true;
            if (_window is not null)
            {
                var hWnd = new nint(_window.Handle);
                if (!NativeMethods.IsWindowVisible(hWnd) || WindowEnumerator.GetWindowTitle(hWnd) != _title) return true;
            }
            if (PressedControlChanged()) return true;
            var now = frame is null ? null : TryCapture(frame.Bounds);
            // Windows itself brings a window forward when one of its buttons is pressed this way, and that alone repaints it.
            if (CameForwardItself()) frame = null;
            if (frame is not null && now is not null && now.DiffersFrom(frame, _ignore)) return true;
            // Many programs do not tell where the cursor is. In a text it is all that a click shows, and what is typed next is meant for that place.
            if (!_isRight && frame is not null && now is not null && TakesText.Contains(_pressed.ControlType) &&
                now.ShowsCursorAt(frame, _at.X, _at.Y, _pressed.ControlType == NotKnown ? null : Around(_pressed.Bounds), _writtenIn)) return PutCursor = true;
            if (sw.ElapsedMilliseconds >= WaitMs) return frame is null ? null : false;
            await Task.Delay(30, ct);
        }
    }

    /// <summary>Where a control shows that it has the keyboard: all of a button, and only the frame of a field or a page.</summary>
    internal static ScreenRect[] Highlight(UiElementNode focused)
    {
        var b = focused.Bounds;
        if (b.IsEmpty) return [];
        if (LightsUp.Contains(focused.ControlType)) return [Around(b)];

        const int outside = 6, inside = 4, thick = outside + inside;
        var o = Around(b);
        return
        [
            new ScreenRect(o.X, o.Y, o.Width, thick), new ScreenRect(o.X, o.Bottom - thick, o.Width, thick),
            new ScreenRect(o.X, o.Y, thick, o.Height), new ScreenRect(o.Right - thick, o.Y, thick, o.Height)
        ];
    }

    private static ScreenRect Around(ScreenRect b) => b.IsEmpty ? b : new(b.X - 6, b.Y - 6, b.Width + 12, b.Height + 12);

    private bool CameForwardItself()
    {
        var front = NativeMethods.GetForegroundWindow();
        return _window is not null && front != _front && front.ToInt64() == _window.Handle;
    }

    private bool CursorIsHere() =>
        LiveElementReader.Focused(250)?.Node is { ControlType: "Edit" or "Document" or "ComboBox" or "Spinner" } field && !RiskPolicyEngine.IsWebPage(field) &&
        (field.Bounds.Contains(_pressed.Bounds.CenterX, _pressed.Bounds.CenterY) || _pressed.Bounds.Contains(field.Bounds.CenterX, field.Bounds.CenterY));

    private bool AnotherWindowCameUp()
    {
        var front = NativeMethods.GetForegroundWindow();
        // None at all is the moment in between two windows, and says nothing yet.
        return front != nint.Zero && front != _front && !CameForwardItself();
    }

    private static bool IsInView(UiElementNode pressed, WindowInfo window) =>
        LiveElementReader.RootWindowAt(pressed.Bounds.CenterX, pressed.Bounds.CenterY).ToInt64() == window.Handle;

    internal static ScreenFrame? TryCapture(ScreenRect area, int[]? reuse = null)
    {
        if (area.IsEmpty) return null;
        try { return ScreenCapturer.CaptureFrame(area, reuse); }
        catch (Exception ex) when (ex is System.ComponentModel.Win32Exception or ExternalException or ArgumentException) { return null; }
    }

    private bool PressedControlChanged()
    {
        if (_handle is null) return false;
        try
        {
            var now = LiveElementReader.ReadNode(_handle);
            return now.Name != _pressed.Name || now.IsEnabled != _pressed.IsEnabled || now.State != _pressed.State || now.Bounds.IsEmpty;
        }
        catch (ElementNotAvailableException) { return true; }
        catch (Exception ex) when (ex is COMException or InvalidOperationException) { return false; }
    }
}

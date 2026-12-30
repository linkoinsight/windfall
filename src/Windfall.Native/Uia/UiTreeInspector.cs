using System.Collections.Concurrent;
using System.Diagnostics;
using System.Windows;
using System.Windows.Automation;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Win32;

namespace Windfall.Native.Uia;

public sealed class UiTreeInspector
{
    private static readonly HashSet<string> InteractiveControlTypes = new(StringComparer.OrdinalIgnoreCase)
    {
        "Button", "Edit", "ComboBox", "MenuItem", "TabItem", "CheckBox", "RadioButton",
        "Hyperlink", "ListItem", "TreeItem", "DataItem", "Slider", "Spinner", "SplitButton",
        "MenuBar", "ToolBar", "Document", "Window", "Pane"
    };

    private static readonly HashSet<string> AlwaysKeepTypes = new(StringComparer.OrdinalIgnoreCase)
    {
        "Button", "Edit", "ComboBox", "MenuItem", "TabItem", "CheckBox", "RadioButton",
        "Hyperlink", "Slider", "Spinner", "SplitButton", "ListItem", "TreeItem", "DataItem"
    };

    private readonly ElementRegistry _registry;

    static UiTreeInspector() => StandIns.UseWindowsOwn();

    public UiTreeInspector(ElementRegistry registry)
    {
        _registry = registry;
    }

    /// <summary>
    /// Everything that is asked about a control. One by one that is some twenty questions to the other program for every control in its window; together it is one.
    /// </summary>
    internal static readonly CacheRequest InOneCall = AllAtOnce(TreeScope.Element);
    /// <summary>The same, and of all that is directly in the control too. One question for each part of a window is three to four times as fast as one for each control.</summary>
    private static readonly CacheRequest WithWhatIsInIt = AllAtOnce(TreeScope.Element | TreeScope.Children);

    private static CacheRequest AllAtOnce(TreeScope scope)
    {
        var all = new CacheRequest { TreeScope = scope };
        foreach (var property in new[]
        {
            AutomationElement.RuntimeIdProperty, AutomationElement.NativeWindowHandleProperty, AutomationElement.IsOffscreenProperty, AutomationElement.BoundingRectangleProperty,
            AutomationElement.ControlTypeProperty, AutomationElement.LocalizedControlTypeProperty, AutomationElement.ClassNameProperty, AutomationElement.NameProperty, AutomationElement.AutomationIdProperty, AutomationElement.IsEnabledProperty,
            AutomationElement.IsKeyboardFocusableProperty, AutomationElement.IsPasswordProperty, AutomationElement.IsInvokePatternAvailableProperty,
            AutomationElement.IsValuePatternAvailableProperty, AutomationElement.IsSelectionItemPatternAvailableProperty, AutomationElement.IsTogglePatternAvailableProperty,
            AutomationElement.IsExpandCollapsePatternAvailableProperty, AutomationElement.IsRangeValuePatternAvailableProperty, AutomationElement.IsScrollItemPatternAvailableProperty, AutomationElement.IsGridItemPatternAvailableProperty,
            TogglePattern.ToggleStateProperty, SelectionItemPattern.IsSelectedProperty, ExpandCollapsePattern.ExpandCollapseStateProperty,
            RangeValuePattern.ValueProperty, RangeValuePattern.MinimumProperty, RangeValuePattern.MaximumProperty
        }) all.Add(property);
        return all;
    }

    // A window is mostly read in a few hundredths of a second. Some programs need half a minute to tell about their controls, and a few never answer. Nobody waits for
    // that: what has been told by then is used, and the rest is seen in a picture. A program that was too slow gets less time the next time, until it is quick again.
    internal const int ReadingMs = 1500;
    // For somebody who asks. To an assistant, half of the controls cost a round of its own, which takes longer than this.
    private const int LookingMs = 2500;
    // One that is slow but goes on telling gets up to as much again. One that has gone quiet does not.
    private const int StillTellingMs = 500;
    // However long the one before took, some time of its own.
    private const int AtLeastMs = 800;
    private const int LastAnswerMs = 250;
    // An ordinary answer takes less than one, and a few on a slow computer.
    private const int SlowAnswerMs = 40;
    private const int VerySlowMs = 160;
    private static readonly ConcurrentDictionary<string, int> TooSlow = new(StringComparer.OrdinalIgnoreCase);
    private static readonly ConcurrentDictionary<nint, (Task Asking, Reading Reading)> StillAsking = new();

    // How long it took the last time a program told all of it. One that needs two seconds and then has said everything is worth them.
    private static readonly ConcurrentDictionary<string, int> LastWhole = new(StringComparer.OrdinalIgnoreCase);
    // How long each control took in a window that was read whole at an even pace.
    private static readonly ConcurrentDictionary<nint, double> Steady = new();

    internal static int PatienceMs(int timesTooSlow, bool isLookedFor = false, int? lastWholeMs = null) =>
        isLookedFor ? LookingMs : Math.Max(timesTooSlow switch { 0 => ReadingMs, 1 => 900, _ => 400 }, Math.Min((lastWholeMs ?? 0) * 3 / 2, LookingMs));

    /// <summary>What one walk through a window has come across.</summary>
    /// <param name="partOf">The reading that this one is a part of. They have the same time, and end together.</param>
    private sealed class Reading(WindowInfo window, long until, bool isLookedFor = true, Reading? partOf = null)
    {
        /// <summary>Whoever asked wants to know what can be scrolled to as well.</summary>
        public bool LooksFurther;
        /// <summary>It gets no more time, also when it goes on telling.</summary>
        public bool HasAtMost;
        private static long _begun;
        /// <summary>Somebody waits for it. What nobody waits for makes way.</summary>
        public readonly bool IsLookedFor = isLookedFor;
        /// <summary>Which came first.</summary>
        public long Order;
        public void Begin() => Order = Interlocked.Increment(ref _begun);
        private int _end;
        public bool IsGivenUp => Volatile.Read(ref _end) == 1;
        /// <summary>Somebody who waits for it needs the program now. One that has just been told as it was stays what it is.</summary>
        public void GiveUp() { if (Interlocked.CompareExchange(ref _end, 1, 0) == 0) RanOut = true; }
        /// <returns>False when it was given up before.</returns>
        public bool Conclude() => Interlocked.CompareExchange(ref _end, 2, 0) != 1;
        public readonly WindowInfo Window = window;
        private readonly long _atMost = until + LookingMs;
        private long _until = until;
        public long Until => partOf?.Until ?? Volatile.Read(ref _until);
        /// <summary>The program has told about something more. As long as it does, whoever waits for it gets more of it by waiting a little longer.</summary>
        public void HasTold()
        {
            if (partOf is not null) partOf.HasTold();
            else if (IsLookedFor && !HasAtMost) GiveUntil(Math.Min(_atMost, Environment.TickCount64 + StillTellingMs));
        }
        /// <summary>Somebody who needs all of it has come to wait for a reading that was begun in the background.</summary>
        public void GiveUntil(long later)
        {
            for (var until = Until; !IsTimeUp && later > until; until = Until)
                if (Interlocked.CompareExchange(ref _until, later, until) == until) return;
        }
        public readonly List<UiElementNode> Elements = new(256);
        public readonly Dictionary<int, AutomationElement> Live = new(256);
        /// <summary>What the system calls each control.</summary>
        public readonly Dictionary<AutomationElement, string> Keys = new(256, ReferenceEqualityComparer.Instance);
        /// <summary>The program was too slow to tell about all of it.</summary>
        public volatile bool RanOut;
        public bool IsTimeUp => RanOut || partOf is { RanOut: true } || Environment.TickCount64 >= Until;

        /// <summary>What there is by now, while the program may still be busy with the last question.</summary>
        /// <param name="isLookedFor">Whether the one who gets it waits for it, whoever began it.</param>
        public Reading AsFarAsItCame(bool isLookedFor)
        {
            var copy = new Reading(Window, Until, isLookedFor) { RanOut = true, Order = Order, IsMenuOpen = IsMenuOpen, LooksFurther = LooksFurther };
            lock (Elements)
            {
                copy.Elements.AddRange(Elements);
                foreach (var (id, live) in Live) copy.Live[id] = live;
                foreach (var (live, key) in Keys) copy.Keys[live] = key;
                copy.OutOfSight.AddRange(OutOfSight);
                copy.WasOpen.UnionWith(WasOpen);
                (copy.Visited, copy.NextId, copy.IsFull, copy.GoesDeeper, copy.HasPage, copy.OutOfSightCount) = (Visited, NextId, IsFull, GoesDeeper, HasPage, OutOfSightCount);
            }
            return copy;
        }
        /// <summary>The windows within the window that have been come across.</summary>
        public readonly HashSet<nint> Parts = [];
        /// <summary>What lay open over the window, and was read before it.</summary>
        public readonly HashSet<nint> ReadBefore = [];
        public bool IsOnTop;
        public bool GoesUnderMenu;
        public bool IsOnlyMenu;
        /// <summary>The menus and small windows that were there when the reading began.</summary>
        public readonly HashSet<nint> WasOpen = [];
        /// <summary>Only the open menu was read.</summary>
        public volatile bool IsMenuOpen;
        /// <summary>What is there and has to be scrolled to.</summary>
        public readonly List<OutOfSight> OutOfSight = [];
        public int OutOfSightCount;
        /// <summary>Parts that are out of sight, to look into when everything in view has been read.</summary>
        public readonly List<(AutomationElement Part, int Depth, ScreenRect? Page)> LeftForLater = [];
        private readonly Dictionary<string, int> _emptyTexts = [];
        /// <summary>So many texts of one kind had nothing in them that the next has nothing either.</summary>
        public bool IsMereWords(string? kind) => _emptyTexts.GetValueOrDefault(kind ?? "") >= SurelyQuick;
        public void Held(string? kind, int parts)
        {
            // Of a kind that has held something once, every one is looked into.
            var before = _emptyTexts.GetValueOrDefault(kind ?? "");
            _emptyTexts[kind ?? ""] = parts > 0 || before < 0 ? -1 : before + 1;
        }
        /// <summary>Where the web page is that is being read.</summary>
        public ScreenRect? Page;
        /// <summary>So many answers in a row that came at once.</summary>
        public int QuickInARow;
        /// <summary>The window has been read whole before, and no answer took much longer than the others.</summary>
        public bool IsSteady;
        /// <summary>How long each control took then.</summary>
        public double PaceMs;
        /// <summary>An answer took so long that one about many controls may never come.</summary>
        public bool IsUneven;
        public int Visited, NextId = 1;
        /// <summary>There was room for no more.</summary>
        public bool IsFull;
        /// <summary>Something in view lies deeper than was asked for.</summary>
        public bool GoesDeeper;
        /// <summary>There is a web page with something in it, told about or not.</summary>
        public bool HasPage;
    }

    private (long Window, long AtMs) _waitedFor = (0, long.MinValue / 2);

    /// <param name="inBackground">Nobody waits for the answer, and a program that is slow is not to be kept busy with it.</param>
    /// <param name="underMenu">Reads the window also while a menu is open over it.</param>
    /// <param name="looksFurther">Also names what the window has to be scrolled to for. In a long web page that takes as long as all the rest, so only who tells about it asks for it.</param>
    /// <param name="atMostMs">For whoever has a picture as well: what has been told by then is enough.</param>
    public UiTreeSnapshot InspectWindow(long? windowHandle, WindfallConfig config, int maxDepth = 20, int maxElements = 220, bool includeNonInteractiveText = false, bool inBackground = false, bool underMenu = false, bool looksFurther = false, int? atMostMs = null, CancellationToken ct = default) =>
        Keep(Read(WindowOf(windowHandle), config, maxDepth, maxElements, includeNonInteractiveText, isLookedFor: !inBackground, underMenu, looksFurther, atMostMs, ct), ct);

    /// <summary>
    /// The fields and buttons of a dialog of the older kind, such as the one where a file is saved, each asked by itself. That is quickly done, and reading all of such a dialog,
    /// with every folder and file in it, can take seconds.
    /// </summary>
    /// <returns>Null when it is another kind of window, or does not answer.</returns>
    public UiTreeSnapshot? InspectFields(long dialog, WindfallConfig config)
    {
        var hWnd = new nint(dialog);
        // While somebody else asks it, two at once would only make the line longer.
        if (!Islands.IsDialog(hWnd) || StillAsking.ContainsKey(hWnd) || WindowEnumerator.GetWindowInfo(hWnd, config) is not { IsPrivacyExcluded: false, IsNotAnswering: false } window) return null;
        var reading = new Reading(window, Environment.TickCount64 + FieldsMs, isLookedFor: false);
        var fields = LiveElementReader.Bounded(() =>
        {
            ReadFields(hWnd, 4, 100, false, reading);
            return reading;
            // One that is still opening tells about them one by one.
        }, FieldsMs);
        if (fields is null) (fields, reading.RanOut) = (reading.AsFarAsItCame(isLookedFor: false), true);
        if (fields.Elements.Count == 0) return null;
        var keys = fields.Live.Where(l => fields.Keys.ContainsKey(l.Value)).ToDictionary(l => l.Key, l => fields.Keys[l.Value]);
        return _registry.RegisterSnapshot(window, fields.Elements, fields.Live, fields.Visited, truncated: true, keys, isPart: true);
    }

    private const int FieldsMs = 700;

    private static void ReadFields(nint dialog, int maxDepth, int maxElements, bool includeNonInteractiveText, Reading reading)
    {
        foreach (var field in OldControls.FieldsIn(dialog))
        {
            if (reading.IsFull || reading.IsTimeUp) return;
            try { Walk(AutomationElement.FromHandle(field).GetUpdatedCache(InOneCall), 1, null, maxDepth, maxElements, includeNonInteractiveText, reading); }
            catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { continue; }
            // The dialog itself tells about it once more.
            reading.ReadBefore.Add(field);
        }
    }

    /// <summary>
    /// For an assistant, who looks once and believes what it sees. A browser nobody has read for a while tells what is on the page only about a second after it was
    /// first asked. Until then there are its own buttons, and nothing to say that a page is missing. A window that has no page is waited for once, and not each time.
    /// </summary>
    public async Task<UiTreeSnapshot> InspectWithPageAsync(long? windowHandle, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText, CancellationToken ct = default, int? atMostMs = null)
    {
        var window = WindowOf(windowHandle);
        var started = Environment.TickCount64;
        var reading = Read(window, config, maxDepth, maxElements, includeNonInteractiveText, isLookedFor: true, looksFurther: true, atMostMs: atMostMs, ct: ct);
        if (!IsPageMissing(reading, window) || HasBeenWaitedFor(window)) return Keep(reading, ct);
        while (IsPageMissing(reading, window) && Environment.TickCount64 - started < ReadingMs)
        {
            await Task.Delay(120, ct).ConfigureAwait(false);
            // It may have been closed meanwhile, and then what was seen last is what there is to tell.
            if (!NativeMethods.IsWindowVisible(window)) break;
            reading = Read(window, config, maxDepth, maxElements, includeNonInteractiveText, isLookedFor: true, looksFurther: true, atMostMs: atMostMs, ct: ct);
        }
        if (IsPageMissing(reading, window)) _waitedFor = (window, Environment.TickCount64);
        return Keep(reading, ct);
    }

    private static bool IsPageMissing(Reading reading, nint window) =>
        reading is { HasPage: false, IsMenuOpen: false, IsFull: false, GoesDeeper: false, RanOut: false, Window: { IsPrivacyExcluded: false, IsMinimized: false, IsNotAnswering: false } } && IsChromiumOrElectronWindow(window, reading.Window.ProcessName);

    private bool HasBeenWaitedFor(nint window) => _waitedFor.Window == window && Environment.TickCount64 - _waitedFor.AtMs < 30_000;

    /// <summary>Whether it is any use to wait. The browser's own bubbles hold no page, and what has just been waited for in vain does not come.</summary>
    private bool IsPageToCome(Reading reading, nint window) =>
        IsPageMissing(reading, window) && !HasBeenWaitedFor(window) && NativeMethods.FindWindowEx(window, nint.Zero, "Chrome_RenderWidgetHostHWND", null) != nint.Zero;

    private static nint WindowOf(long? handle) => handle is > 0 ? new nint(handle.Value) : NativeMethods.GetForegroundWindow();

    /// <summary>Gives the controls their lasting numbers. Only a reading that is told about is kept.</summary>
    private UiTreeSnapshot Keep(Reading reading, CancellationToken ct)
    {
        if (reading.Window.IsPrivacyExcluded) return _registry.RegisterSnapshot(reading.Window, [], null, 0, false);
        // Somebody else has asked since, and what they were told is what counts. Or nobody wants it any more.
        if (reading.IsGivenUp || ct.IsCancellationRequested) return Nothing(reading);
        var (elements, live) = PruneOccludedBackgroundWebAreas(reading.Window, reading.Elements, reading.Live);
        var keys = new Dictionary<int, string>(elements.Count);
        foreach (var (id, control) in live ?? new Dictionary<int, AutomationElement>())
            if (reading.Keys.TryGetValue(control, out var key)) keys[id] = key;
        // One that ran out of time before it came to that, or saw no more than an open menu, says nothing about it.
        var looked = reading.LooksFurther && !reading.IsMenuOpen && (reading.OutOfSight.Count > 0 || !reading.RanOut) ? reading.OutOfSight : null;
        lock (_keeping)
        {
            // One that nobody waited for can have been finished before a later one began, and still come here after it.
            if (!reading.IsLookedFor && reading.Order < _lastKept) return Nothing(reading);
            _lastKept = Math.Max(_lastKept, reading.Order);
            var kept = _registry.RegisterSnapshot(reading.Window, elements, live, reading.Visited, reading.IsFull || reading.GoesDeeper || reading.RanOut, keys, reading.RanOut, looked, reading.OutOfSightCount, reading.IsMenuOpen);
            return IsPageToCome(reading, new nint(reading.Window.Handle)) ? kept with { MissesPage = true } : kept;
        }
    }

    private readonly Lock _keeping = new();
    private long _lastKept;

    private static UiTreeSnapshot Nothing(Reading reading) => new(0, DateTimeOffset.UtcNow, reading.Window, [], reading.Visited, true, RanOutOfTime: true);

    private static Reading Read(nint hWnd, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText, bool isLookedFor = false, bool underMenu = false, bool looksFurther = false, int? atMostMs = null, CancellationToken ct = default)
    {
        var reading = ReadOnce(hWnd, config, maxDepth, maxElements, includeNonInteractiveText, isLookedFor, underMenu, looksFurther, atMostMs, ct);
        // While a slow window was still telling, the menu that somebody is waiting for can have come up over it.
        if (!isLookedFor || underMenu || reading.IsMenuOpen || reading.IsGivenUp || ct.IsCancellationRequested || reading.Window is { IsPrivacyExcluded: true } or { IsNotAnswering: true } ||
            !Islands.PopupsOf(hWnd, reading.Window.ProcessId).Any(p => Islands.IsMenuWindow(p) && !Islands.IsKeyHint(p) && !reading.WasOpen.Contains(p))) return reading;
        // Not in line behind the window: that may still be busy with the last question about it.
        var menu = new Reading(reading.Window, Environment.TickCount64 + ReadingMs) { IsOnlyMenu = true };
        menu.Begin();
        return IsDone(Task.Run(() => ReadInto(menu, hWnd, config, maxDepth, maxElements, includeNonInteractiveText)), menu) && menu.IsMenuOpen ? menu : reading;
    }

    private static Reading ReadOnce(nint hWnd, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText, bool isLookedFor, bool underMenu, bool looksFurther, int? atMostMs, CancellationToken ct)
    {
        var winInfo = WindowEnumerator.GetWindowInfo(hWnd, config)
            ?? new WindowInfo(hWnd.ToInt64(), "Desktop", "explorer", 0, WindowEnumerator.GetVirtualScreenBounds(), true, false, false, false);
        var slow = TooSlow.GetValueOrDefault(winInfo.ProcessName);
        var usual = PatienceMs(slow, isLookedFor, LastWhole.TryGetValue(winInfo.ProcessName, out var whole) ? whole : null);
        var patience = Math.Min(atMostMs ?? int.MaxValue, usual);
        var until = Environment.TickCount64 + patience;
        var reading = new Reading(winInfo, until);
        // A program that is stuck can not be asked anything, and is not a slow one for that.
        if (winInfo.IsPrivacyExcluded || winInfo.IsNotAnswering) return reading;

        Reading fresh;
        Task asking;
        while (true)
        {
            if (ct.IsCancellationRequested) return reading;
            var mine = fresh = new Reading(winInfo, Environment.TickCount64 + patience, isLookedFor) { IsSteady = Steady.TryGetValue(hWnd, out var pace), PaceMs = pace, GoesUnderMenu = underMenu, LooksFurther = looksFurther, HasAtMost = atMostMs is not null };
            asking = new Task(() => ReadInto(mine, hWnd, config, maxDepth, maxElements, includeNonInteractiveText));
            if (StillAsking.TryAdd(hWnd, (asking, mine))) break;
            // Somebody else is asking it. Two at once only make the line longer, so that one is let finish first, and when it does not answer, what it told by then is what there is.
            if (!StillAsking.TryGetValue(hWnd, out var other)) continue;
            if (isLookedFor && !other.Reading.IsLookedFor)
            {
                // It stops at the next answer. A program that does not even give that in all this time has nothing more to say.
                other.Reading.GiveUp();
                if (!other.Asking.Wait((int)Math.Clamp(until - Environment.TickCount64, LastAnswerMs, LookingMs))) return other.Reading.AsFarAsItCame(isLookedFor);
            }
            else
            {
                if (isLookedFor) other.Reading.GiveUntil(until);
                if (!IsDone(other.Asking, other.Reading))
                {
                    // It has had its time and is still busy with its last question. Once that is answered the window can be asked anew, which is worth waiting for, and most of
                    // all when nothing has been told at all.
                    var soFar = other.Reading.AsFarAsItCame(isLookedFor);
                    if (!isLookedFor || !other.Asking.Wait((int)Math.Clamp(until - Environment.TickCount64, 0, soFar.Elements.Count > 0 ? AtLeastMs : LookingMs))) return soFar;
                }
            }
            StillAsking.TryRemove(KeyValuePair.Create(hWnd, other));
            // It can have begun before what was just done, so the window is asked again, in what is left of the time.
            patience = Math.Max(Math.Min(AtLeastMs, patience), (int)(until - Environment.TickCount64));
        }
        reading = fresh;
        fresh.Begin();
        // Whoever wanted it may not want it any more.
        using var unwanted = ct.Register(fresh.GiveUp);
        var began = Stopwatch.GetTimestamp();
        var entry = (asking, fresh);
        asking.Start(TaskScheduler.Default);
        // When it does answer in the end, or its window goes away, nothing of it is kept.
        asking.ContinueWith(_ => StillAsking.TryRemove(KeyValuePair.Create(hWnd, entry)), TaskScheduler.Default);
        if (!IsDone(asking, fresh))
        {
            fresh.RanOut = true;
            reading = fresh.AsFarAsItCame(isLookedFor);
        }
        if (!fresh.Conclude())
        {
            reading.GiveUp();
            return reading;
        }
        if (reading.RanOut && atMostMs < usual)
        {
            // It had less time than it may need, which says nothing about how slow it is.
        }
        else if (reading.RanOut)
        {
            TooSlow[winInfo.ProcessName] = slow + 1;
            // It had more than the time it once took. What it needs now is not known.
            LastWhole.TryRemove(winInfo.ProcessName, out _);
            Steady.TryRemove(hWnd, out _);
        }
        else if (!reading.IsMenuOpen)
        {
            var took = Stopwatch.GetElapsedTime(began).TotalMilliseconds;
            LastWhole[winInfo.ProcessName] = (int)took;
            if (Steady.Count > 200) Steady.Clear();
            // What was left out can be what takes long.
            if (fresh.IsUneven || fresh.IsFull || fresh.GoesDeeper) Steady.TryRemove(hWnd, out _); else Steady[hWnd] = took / Math.Max(1, fresh.Visited);
            if (took < ReadingMs) TooSlow.TryRemove(winInfo.ProcessName, out _);
        }
        return reading;
    }

    /// <summary>Waits as long as the reading has, also when somebody has come meanwhile and given it more.</summary>
    private static bool IsDone(Task asking, Reading reading)
    {
        while (reading.Until + LastAnswerMs - Environment.TickCount64 is > 0 and var left)
        {
            // Once it has stopped by itself there is only the last answer to wait for.
            var hasStopped = reading.RanOut;
            if (asking.Wait((int)Math.Min(left, LastAnswerMs))) return true;
            if (hasStopped) break;
        }
        return asking.IsCompleted;
    }

    private static void ReadInto(Reading reading, nint hWnd, WindfallConfig config, int maxDepth, int maxElements, bool includeNonInteractiveText)
    {
        var winInfo = reading.Window;

        try
        {
            // An open menu is what everybody looks at, and nothing under it can be pressed before it is closed. Last in a long list, or when the time was up, it was never told about.
            var onTop = OnTopOf(hWnd, config, reading);
            lock (reading.Elements) reading.WasOpen.UnionWith(onTop);
            ReadParts(onTop, maxDepth, maxElements, includeNonInteractiveText, reading, isOnTop: true);
            reading.IsMenuOpen = !reading.GoesUnderMenu && onTop.Any(Islands.IsMenuWindow) && reading.Elements.Any(e => e.ControlType == "MenuItem");
            if (reading.IsMenuOpen || reading.IsOnlyMenu) return;

            // Chromium & Electron Deep-DOM Awakening: poke ALL Chrome_RenderWidgetHostHWND views with WM_GETOBJECT
            // so Electron apps (Antigravity, VS Code, Cursor, Slack, Notion) and browsers expose full DOM controls & input boxes!
            if (IsChromiumOrElectronWindow(hWnd, winInfo.ProcessName))
                TryWakeChromiumAccessibility(hWnd);
            var root = hWnd != nint.Zero
                ? AutomationElement.FromHandle(hWnd)
                : AutomationElement.RootElement;
            // In the dialog where a file is saved the folders and files come first and take seconds, and what it is about comes last.
            if (Islands.IsDialog(hWnd)) ReadFields(hWnd, maxDepth, maxElements, includeNonInteractiveText, reading);
            if (root is not null)
                Walk(root.GetUpdatedCache(InOneCall), 0, null, maxDepth, maxElements, includeNonInteractiveText, reading);
            ReadParts(Islands.In(hWnd), maxDepth, maxElements, includeNonInteractiveText, reading);
            if (reading.LooksFurther) TellWhatIsOutOfSight(reading, maxDepth);
        }
        catch
        {
            // Partial snapshot on racing window teardown.
        }
    }

    /// <summary>The menus, lists and small windows that lie open over a window, and the parts they are drawn through.</summary>
    private static List<nint> OnTopOf(nint hWnd, WindfallConfig config, Reading reading)
    {
        var onTop = new List<nint>();
        foreach (var popup in Islands.PopupsOf(hWnd, reading.Window.ProcessId))
        {
            // Never read a popup that belongs to a private window.
            if (Islands.IsKeyHint(popup) || WindowEnumerator.GetWindowInfo(popup, config) is { IsPrivacyExcluded: true })
                continue;
            onTop.Add(popup);
            onTop.AddRange(Islands.In(popup));
        }
        return onTop;
    }

    /// <summary>
    /// Reads parts that the main window tree leaves out: XAML InputSite islands (taskbar, Quick Settings, WinUI 3)
    /// and open top-level popup menus or dropdowns belonging to this window.
    /// </summary>
    private static void ReadParts(IReadOnlyList<nint> parts, int maxDepth, int maxElements, bool includeNonInteractiveText, Reading reading, bool isOnTop = false)
    {
        foreach (var part in parts)
        {
            if (reading.IsFull) return;
            if (reading.IsTimeUp) { reading.RanOut = true; return; }
            if (reading.Parts.Contains(part) || reading.Parts.Contains(NativeMethods.GetAncestor(part, NativeMethods.GA_PARENT))) continue;
            if (Islands.Read(part) is not { } found) continue;
            AutomationElement root;
            try { root = found.GetUpdatedCache(InOneCall); }
            catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { continue; }

            // Most windows do tell about these parts, without saying which part it was. The first few things in it are enough to know that.
            if (reading.Elements.Count > 0)
            {
                var first = new Reading(reading.Window, reading.Until, partOf: reading);
                Walk(root, 0, null, maxDepth, 5, includeNonInteractiveText, first);
                if (first.RanOut) { reading.RanOut = true; return; }
                if (first.Elements.Count == 0 || first.Elements.All(e => Same(reading, e) is not null)) continue;
            }
            var more = new Reading(reading.Window, reading.Until, partOf: reading) { NextId = reading.NextId, IsOnTop = isOnTop, IsSteady = reading.IsSteady, PaceMs = reading.PaceMs };
            Walk(root, 0, null, maxDepth, maxElements - reading.Elements.Count, includeNonInteractiveText, more);
            Add(more, reading);
            // The window itself can tell about it once more.
            if (isOnTop && more.Elements.Count > 0) reading.ReadBefore.Add(part);
        }
    }

    private static void Add(Reading more, Reading reading)
    {
        var known = new Dictionary<int, int>();
        lock (reading.Elements)
        {
            foreach (var element in more.Elements)
            {
                var parent = element.ParentId is int p && known.TryGetValue(p, out var already) ? already : element.ParentId;
                if (Same(reading, element) is { } same) { known[element.Id] = same.Id; continue; }
                var live = more.Live[element.Id];
                reading.Elements.Add(element with { ParentId = parent });
                reading.Live[element.Id] = live;
                if (more.Keys.TryGetValue(live, out var key)) reading.Keys[live] = key;
            }
            reading.LeftForLater.AddRange(more.LeftForLater);
            reading.NextId = more.NextId;
            reading.Visited += more.Visited;
            reading.IsFull |= more.IsFull;
            reading.GoesDeeper |= more.GoesDeeper;
            reading.HasPage |= more.HasPage;
            reading.RanOut |= more.RanOut;
            reading.IsUneven |= more.IsUneven;
            reading.IsSteady &= more.IsSteady;
        }
    }

    private static UiElementNode? Same(Reading reading, UiElementNode element) =>
        reading.Elements.Find(e => e.Bounds == element.Bounds && e.ControlType == element.ControlType && e.Name == element.Name && e.AutomationId == element.AutomationId);

    /// <summary>
    /// Removes occluded background Electron/Chromium RootWebArea documents (such as hidden OAuth or preload webviews
    /// occupying the same full-window viewport behind the active document) and renumbers IDs contiguously [1..N].
    /// A page inside another page is no such thing: the question about cookies on many sites is one, laid over the whole of the page it asks about.
    /// These are positions in one reading; <see cref="ElementRegistry"/> turns them into the lasting numbers a model is shown.
    /// </summary>
    public static (IReadOnlyList<UiElementNode> Elements, IReadOnlyDictionary<int, AutomationElement>? Handles) PruneOccludedBackgroundWebAreas(
        WindowInfo winInfo,
        IReadOnlyList<UiElementNode> elements,
        IReadOnlyDictionary<int, AutomationElement>? liveHandles = null)
    {
        if (elements.Count < 2 || winInfo.Bounds.IsEmpty)
            return (elements, liveHandles);

        var minFullW = (int)(winInfo.Bounds.Width * 0.70);
        var minFullH = (int)(winInfo.Bounds.Height * 0.55);

        var fullWebRoots = elements
            .Where(e =>
                e.ControlType.Equals("Document", StringComparison.OrdinalIgnoreCase) &&
                string.Equals(e.AutomationId, "RootWebArea", StringComparison.OrdinalIgnoreCase) &&
                e.Bounds.Width >= minFullW &&
                e.Bounds.Height >= minFullH)
            .ToList();

        if (fullWebRoots.Count <= 1)
            return (elements, liveHandles);

        var parents = elements.ToDictionary(e => e.Id, e => e.ParentId);
        var rootIds = fullWebRoots.Select(r => r.Id).ToHashSet();
        fullWebRoots.RemoveAll(IsInAnotherPage);
        if (fullWebRoots.Count <= 1)
            return (elements, liveHandles);

        bool IsInAnotherPage(UiElementNode page)
        {
            for (var at = page.ParentId; at is { } id; at = parents.GetValueOrDefault(id))
                if (rootIds.Contains(id)) return true;
            return false;
        }

        // Verify they actually overlap the same viewport (>= 80% of the smaller root's area).
        var first = fullWebRoots[0];
        var overlappingGroup = fullWebRoots.Where(r =>
        {
            var inter = r.Bounds.Intersect(first.Bounds);
            if (inter.IsEmpty) return false;
            var interArea = (long)inter.Width * inter.Height;
            var minArea = Math.Min((long)r.Bounds.Width * r.Bounds.Height, (long)first.Bounds.Width * first.Bounds.Height);
            return minArea > 0 && interArea * 100 / minArea >= 80;
        }).ToList();

        if (overlappingGroup.Count <= 1)
            return (elements, liveHandles);

        var cleanWinTitle = winInfo.Title.Trim().TrimEnd('.', '…').Trim();
        var byParent = elements.ToLookup(e => e.ParentId);

        int CountDescendants(int rootId)
        {
            var count = 0;
            var stack = new Stack<int>();
            stack.Push(rootId);
            while (stack.Count > 0)
            {
                var cur = stack.Pop();
                foreach (var child in byParent[cur])
                {
                    count++;
                    stack.Push(child.Id);
                }
            }
            return count;
        }

        var winner = overlappingGroup
            .Select((doc, idx) =>
            {
                var score = idx; // later webview wins ties
                if (!string.IsNullOrWhiteSpace(cleanWinTitle) && cleanWinTitle.Length >= 5 &&
                    !string.IsNullOrWhiteSpace(doc.Name) &&
                    (doc.Name.Contains(cleanWinTitle, StringComparison.OrdinalIgnoreCase) ||
                     cleanWinTitle.Contains(doc.Name, StringComparison.OrdinalIgnoreCase)))
                {
                    score += 1000;
                }
                score += Math.Min(CountDescendants(doc.Id), 500);
                return (doc, score);
            })
            .OrderByDescending(x => x.score)
            .First()
            .doc;

        var prunedRootIds = overlappingGroup
            .Where(r => r.Id != winner.Id)
            .Select(r => r.Id)
            .ToHashSet();

        var prunedAllIds = new HashSet<int>(prunedRootIds);
        var changed = true;
        while (changed)
        {
            changed = false;
            foreach (var el in elements)
            {
                if (el.ParentId is int pid && prunedAllIds.Contains(pid) && prunedAllIds.Add(el.Id))
                    changed = true;
            }
        }

        var idRemap = new Dictionary<int, int>(elements.Count);
        var rebuilt = new List<UiElementNode>(elements.Count - prunedAllIds.Count);
        var rebuiltHandles = liveHandles is not null ? new Dictionary<int, AutomationElement>(elements.Count - prunedAllIds.Count) : null;
        var newId = 1;

        foreach (var el in elements)
        {
            if (prunedAllIds.Contains(el.Id))
                continue;

            var assigned = newId++;
            idRemap[el.Id] = assigned;
            int? mappedParent = el.ParentId is int oldPid && idRemap.TryGetValue(oldPid, out var newPid) ? newPid : null;
            rebuilt.Add(el with { Id = assigned, ParentId = mappedParent });

            if (rebuiltHandles is not null && liveHandles!.TryGetValue(el.Id, out var h))
                rebuiltHandles[assigned] = h;
        }

        return (rebuilt, rebuiltHandles);
    }

    public static string? TryReadSelectedTextSafe(WindfallConfig config)
    {
        try
        {
            var fg = WindowEnumerator.GetForegroundWindowInfo(config);
            if (fg is { IsPrivacyExcluded: true })
                return null;

            return LiveElementReader.Bounded(() => AutomationElement.FocusedElement is { } focused ? SelectedText(focused) : null, 500);
        }
        catch
        {
            // Many controls do not expose TextPattern; ignore quietly.
            return null;
        }
    }

    /// <summary>What is marked in the control, unless it is one for secrets.</summary>
    internal static string? SelectedText(AutomationElement control)
    {
        var what = control.Current;
        if (RiskPolicyEngine.IsPasswordTarget(new UiElementNode(0, NormalizeControlType(what.ControlType), what.Name ?? "", what.AutomationId, null, default, true, true, what.IsPassword, false, 0, null))) return null;
        if (!control.TryGetCurrentPattern(TextPattern.Pattern, out var pattern) || pattern is not TextPattern text || text.GetSelection() is not { Length: > 0 } marked) return null;
        return marked[0].GetText(2000)?.Trim() is { Length: > 0 } found ? found : null;
    }

    public static FocusedInputInfo? TryReadFocusedInputSafe(WindfallConfig config) => LiveElementReader.Bounded(() => ReadFocusedInput(config), 700);

    private static FocusedInputInfo? ReadFocusedInput(WindfallConfig config)
    {
        try
        {
            var fg = WindowEnumerator.GetForegroundWindowInfo(config);
            if (fg is null || fg.IsPrivacyExcluded)
                return null;

            var focused = AutomationElement.FocusedElement;
            if (focused is null || focused.Current.IsPassword)
                return null;

            var typeName = NormalizeControlType(focused.Current.ControlType);
            var name = (focused.Current.Name ?? string.Empty).Trim();
            var autoId = string.IsNullOrWhiteSpace(focused.Current.AutomationId) ? null : focused.Current.AutomationId.Trim();
            var bounds = ToScreenRect(focused.GetCurrentPropertyValue(AutomationElement.BoundingRectangleProperty));

            var testNode = new UiElementNode(0, typeName, name, autoId, null, bounds, true, true, false, false, 1, null);
            if (RiskPolicyEngine.IsPasswordTarget(testNode))
                return null;

            var isEditableType = typeName is "Edit" or "ComboBox";
            string? currentText = null;

            if (focused.TryGetCurrentPattern(ValuePattern.Pattern, out var valObj) && valObj is ValuePattern vp)
            {
                if (!vp.Current.IsReadOnly)
                    isEditableType = true;
                currentText = vp.Current.Value;
            }

            if (string.IsNullOrEmpty(currentText) &&
                focused.TryGetCurrentPattern(TextPattern.Pattern, out var txtObj) &&
                txtObj is TextPattern tp)
            {
                if (typeName is "Edit" or "Document" or "Custom" or "Group" or "Pane")
                {
                    var docText = tp.DocumentRange?.GetText(1500)?.TrimEnd('\r', '\n');
                    if (!string.IsNullOrEmpty(docText))
                        currentText = docText;
                }
            }

            if (!isEditableType && typeName != "Document")
                return null;

            if (currentText is { Length: > 1200 })
                currentText = currentText[..1200] + "…";

            return new FocusedInputInfo(typeName, name, currentText ?? string.Empty, bounds);
        }
        catch
        {
            return null;
        }
    }

    /// <param name="element">As it came with <see cref="InOneCall"/>.</param>
    private static void Walk(
        AutomationElement element,
        int depth,
        int? parentId,
        int maxDepth,
        int maxElements,
        bool includeNonInteractiveText,
        Reading reading)
    {
        if (reading.IsTimeUp)
        {
            reading.RanOut = true;
            return;
        }
        if (reading.Elements.Count >= maxElements)
        {
            reading.IsFull = true;
            return;
        }
        var told = element.Cached;
        if (depth > maxDepth)
        {
            // What is beside it can still be read.
            reading.GoesDeeper |= !told.IsOffscreen;
            return;
        }

        reading.Visited++;
        reading.HasTold();
        if (reading.Visited > maxElements * 8)
        {
            reading.IsFull = true;
            return;
        }

        int? currentNodeId = parentId;
        var isPage = false;

        try
        {
            if (depth > 0 && told.NativeWindowHandle is not 0 and var nativeHwnd)
            {
                if (!Islands.IsShown(new nint(nativeHwnd)) || reading.ReadBefore.Contains(new nint(nativeHwnd))) return;
                reading.Parts.Add(new nint(nativeHwnd));
            }

            // The window the newer parts are drawn through says that it is out of sight as well.
            var isOffscreen = told.IsOffscreen && !(told.NativeWindowHandle is not 0 and var site && Islands.IsSite(new nint(site)));
            if (isOffscreen && depth > 0)
            {
                // The lines under an open line in a tree are in it, and can be in view when it has been scrolled past.
                var isOpenLine = told.ControlType == ControlType.TreeItem && element.GetCachedPropertyValue(ExpandCollapsePattern.ExpandCollapseStateProperty) is ExpandCollapseState.Expanded;
                var isLargerInside = (reading.Page is { } around && CanHoldMoreThanItsSize(NormalizeControlType(told.ControlType), ToScreenRect(told.BoundingRectangle), around) && GoesOnBelow(element, around)) ||
                    IsWrapping(told.ClassName, ToScreenRect(told.BoundingRectangle), reading.IsOnTop);
                if (!isLargerInside && !reading.Window.IsMinimized) reading.LeftForLater.Add((element, depth, reading.Page));
                if (!isOpenLine && !isLargerInside) return;
                foreach (var line in WhatIsIn(element, told.ControlType, reading))
                {
                    Walk(line, depth + 1, parentId, maxDepth, maxElements, includeNonInteractiveText, reading);
                    if (reading.IsFull || reading.RanOut) break;
                }
                return;
            }

            var bounds = ToScreenRect(told.BoundingRectangle);
            var typeName = KindOf(element);
            var name = (told.Name ?? string.Empty).Trim();
            var automationId = string.IsNullOrWhiteSpace(told.AutomationId) ? null : told.AutomationId.Trim();
            var isEnabled = told.IsEnabled;
            var isFocusable = told.IsKeyboardFocusable;
            var isPassword = told.IsPassword;
            isPage = typeName == "Document" && automationId == "RootWebArea";

            if (ShouldInclude(typeName, name, automationId, bounds, isFocusable, isPassword, depth, includeNonInteractiveText) || (depth > 0 && bounds is { Width: > 1, Height: > 1 } && IsFieldOfItsOwnKind(element, typeName, name, isFocusable)))
            {
                var caps = isPassword ? UiaCapabilities.None : CapabilitiesOf(element);
                string? value = null;
                // A key or a code can be in a field Windows does not know to be secret.
                if (isPassword || RiskPolicyEngine.IsPasswordTarget(new UiElementNode(0, typeName, name, automationId, null, bounds, isEnabled, isFocusable, false, isOffscreen, depth, parentId)))
                {
                    value = "[REDACTED_PASSWORD]";
                }
                // Where a link leads costs a question for every link in a page, and more words than all the rest of it. What it is called says enough.
                else if ((typeName != "Hyperlink" || name.Length == 0) && (caps.HasFlag(UiaCapabilities.Value) || typeName is "Edit" or "Slider" or "Spinner" or "Custom"))
                {
                    value = TryReadValueSafe(element, typeName, caps.HasFlag(UiaCapabilities.Value));
                    // What it can be set to is what whoever sets it needs to know.
                    if (typeName == "Slider" && OldControls.SliderOf(new nint(element.Cached.NativeWindowHandle)) is { } old) value = string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{old.At} ({old.From} to {old.To})");
                    else if (typeName is "Slider" or "Spinner" or "Custom" && RangeOf(element) is { } range) value = value is null || range.StartsWith(value + " ", StringComparison.Ordinal) ? range : $"{value}, {range}";
                }

                var id = reading.NextId++;
                var node = new UiElementNode(
                    Id: id,
                    ControlType: typeName,
                    Name: name,
                    AutomationId: automationId,
                    Value: value,
                    Bounds: bounds,
                    IsEnabled: isEnabled,
                    IsKeyboardFocusable: isFocusable,
                    IsPassword: isPassword,
                    IsOffscreen: isOffscreen,
                    Depth: depth,
                    ParentId: parentId,
                    Capabilities: caps,
                    State: isPassword ? null : StateOf(element),
                    IsOnTop: reading.IsOnTop);
                // Asked before the lock is taken: whoever has waited long enough must be able to take what there is.
                var key = LiveElementReader.ToldKey(element);
                lock (reading.Elements)
                {
                    reading.Elements.Add(node);
                    reading.Live[id] = element;
                    if (key is not null) reading.Keys[element] = key;
                }
                currentNodeId = id;
            }
        }
        catch (ElementNotAvailableException)
        {
            return;
        }
        catch
        {
            // Keep walking siblings.
        }

        if (reading.Elements.Count >= maxElements)
        {
            reading.IsFull = true;
            return;
        }

        // A third of all the questions about a web page went to its words and links, to hear that there is nothing in them. A tall link is a card, and can have buttons in it.
        // A heading and a label are texts too, and hold links and boxes. Mere words are called texts, have no name or class of their own in the page, and are called by what they say.
        var isText = reading.Page is not null && told.ControlType == ControlType.Text;
        if (reading.Page is not null && told.ControlType == ControlType.Hyperlink && told.BoundingRectangle.Height < 48) return;
        var canBeMereWords = isText && !told.IsKeyboardFocusable && string.IsNullOrEmpty(told.AutomationId) && string.IsNullOrEmpty(told.ClassName) && !string.IsNullOrEmpty(told.Name) &&
            (told.LocalizedControlType is "text" || string.Equals(told.LocalizedControlType, ControlType.Text.LocalizedControlType, StringComparison.OrdinalIgnoreCase));
        if (canBeMereWords && reading.IsMereWords(told.LocalizedControlType)) return;

        var held = 0;
        var pageAround = reading.Page;
        if (isPage) reading.Page = ToScreenRect(told.BoundingRectangle);
        try
        {
            foreach (var child in WhatIsIn(element, told.ControlType, reading))
            {
                if (isPage) reading.HasPage = true;
                held++;
                Walk(child, depth + 1, currentNodeId, maxDepth, maxElements, includeNonInteractiveText, reading);
                if (reading.IsFull || reading.RanOut) break;
            }
            if (canBeMereWords) reading.Held(told.LocalizedControlType, held);
        }
        catch { }
        finally { reading.Page = pageAround; }
    }

    /// <summary>
    /// The newer menus of Windows lie in something called a popup, which has no size and says that it is out of sight, while the menu in it is there for everybody to see.
    /// </summary>
    internal static bool IsWrapping(string? className, ScreenRect box, bool isOnTop) => box.IsEmpty && (isOnTop || className == "Popup");

    /// <summary>
    /// In a web page a box need not be as large as what is in it. Many pages lie whole in one that is as high as the window or has no height at all. When the page is
    /// scrolled that box is soon out of sight, and all that is in it is not.
    /// </summary>
    internal static bool CanHoldMoreThanItsSize(string kind, ScreenRect box, ScreenRect page) =>
        kind is "Group" or "Pane" or "Custom" &&
        (box.IsEmpty || (box.Bottom <= page.Y && box.Width >= page.Width / 3 && box.Height >= page.Height / 3));

    /// <summary>A long chapter that has been scrolled past ends above what is in view. What a box is too small for ends further down.</summary>
    private static bool GoesOnBelow(AutomationElement box, ScreenRect page)
    {
        bool Ends(AutomationElement? part) => part is not null && ToScreenRect(part.Cached.BoundingRectangle) is var at && (at.IsEmpty || at.Bottom > page.Y);
        // Beside a long column there can be a short one that comes last.
        return Ends(TreeWalker.ControlViewWalker.GetLastChild(box, InOneCall)) || Ends(TreeWalker.ControlViewWalker.GetFirstChild(box, InOneCall));
    }

    /// <summary>
    /// What is directly in a control. The first and the last are asked for by themselves, which shows how quick the program is. When it is quick all of it comes in one
    /// answer, before anything of it is looked into. From a slow one, and from a list, which can have a hundred thousand rows, they come one at a time, so that there is
    /// something to tell when the time is up. A window that has been read whole before, at an even pace, is asked for all of it at once: what takes a program time is the way
    /// from one control to the next, and the way to the first and the last would be gone twice.
    /// </summary>
    private static IEnumerable<AutomationElement> WhatIsIn(AutomationElement element, ControlType kind, Reading reading, bool isOutOfSight = false)
    {
        // A program's own list can have a hundred thousand rows. A web page has what it was sent, and one at a time a few hundred of them take longer than all at once.
        var isList = kind == ControlType.List || kind == ControlType.DataGrid || kind == ControlType.Table || kind == ControlType.Tree;
        var isLong = isList && reading.Page is { } page && element.Cached.BoundingRectangle.Height > page.Height * 6;
        var canBeLong = isList && (reading.Page is null || (isLong && isOutOfSight));
        AutomationElementCollection? all = null;
        if (!canBeLong && (reading.IsSteady ? !reading.IsTimeUp : reading.Page is not null && reading.QuickInARow >= SurelyQuick))
        {
            // Of thousands of rows only those in view are asked for.
            all = isLong ? InViewIn(element) : AllIn(element, reading);
            if (all is not null)
            {
                foreach (AutomationElement one in all) yield return one;
                yield break;
            }
        }

        var walker = TreeWalker.ControlViewWalker;
        var asked = Stopwatch.GetTimestamp();
        var first = walker.GetFirstChild(element, InOneCall);
        if (first is null) yield break;
        var last = walker.GetLastChild(element, InOneCall);
        var took = Stopwatch.GetElapsedTime(asked).TotalMilliseconds;
        var isQuick = took < SlowAnswerMs;
        if (took > VerySlowMs) reading.IsUneven = true;
        reading.QuickInARow = isQuick ? reading.QuickInARow + 1 : 0;
        if (last is null || Automation.Compare(first, last))
        {
            yield return first;
            yield break;
        }

        if (isQuick && !reading.IsTimeUp && !canBeLong)
        {
            all = AllIn(element, reading);
            if (all is { Count: > 0 })
            {
                foreach (AutomationElement one in all) yield return one;
                yield break;
            }
        }
        for (var child = first; child is not null; child = walker.GetNextSibling(child, InOneCall)) yield return child;
    }

    // After so many quick answers nobody asks for the first and the last of them any more: in a web page that is two questions of three.
    private const int SurelyQuick = 4;

    /// <returns>Null when it could not be told in one answer. One of them can have gone away in that moment, and one at a time the others can still be told about.</returns>
    private static AutomationElementCollection? AllIn(AutomationElement element, Reading reading)
    {
        var asked = Stopwatch.GetTimestamp();
        AutomationElementCollection? all = null;
        try { all = element.GetUpdatedCache(WithWhatIsInIt).CachedChildren; }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { }
        var took = Stopwatch.GetElapsedTime(asked).TotalMilliseconds;
        if (took > SlowAnswerMs + (2 * (all?.Count ?? 0))) reading.QuickInARow = 0;
        // One that was quick before and is slow now is asked for a little at a time again, and has then told something when the time is up.
        if (took > VerySlowMs + ((reading.IsSteady ? Math.Clamp(reading.PaceMs * 3, 4, SlowAnswerMs) : SlowAnswerMs) * (all?.Count ?? 0))) (reading.IsUneven, reading.IsSteady) = (true, false);
        return all;
    }

    private static readonly System.Windows.Automation.Condition InView = new AndCondition(Automation.ControlViewCondition, new PropertyCondition(AutomationElement.IsOffscreenProperty, false));

    private static AutomationElementCollection? InViewIn(AutomationElement list)
    {
        try { using (InOneCall.Activate()) return list.FindAll(TreeScope.Children, InView); }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return null; }
    }

    // More names than this are never told, and of what has been scrolled past only a few: whoever reads a window mostly wants to go on in it.
    private const int MaxOutOfSight = 40;
    private const int MaxAbove = 10;
    // What is in view is what is waited for. The rest is told if that is quickly done. Only a test, on a computer that is busy with others, gives it more.
    internal static int LookFurtherMs { get; set; } = 250;

    /// <summary>Says by name what the window has to be scrolled to for: first what comes further on, then a little of what has been passed.</summary>
    private static void TellWhatIsOutOfSight(Reading reading, int maxDepth)
    {
        if (reading.RanOut) return;
        var until = Math.Min(reading.Until, Environment.TickCount64 + LookFurtherMs);
        var middle = reading.Window.Bounds.CenterY;
        var passed = reading.LeftForLater.ToLookup(left => ToScreenRect(left.Part.Cached.BoundingRectangle) is { IsEmpty: false } at && at.CenterY < middle);
        // A part of a web page is asked about as the page was, which takes a third of the questions.
        foreach (var (part, depth, page) in passed[false]) { reading.Page = page; LookOutOfSight(part, depth, maxDepth, reading, MaxOutOfSight, until); }
        foreach (var (part, depth, page) in passed[true]) { reading.Page = page; LookOutOfSight(part, depth, maxDepth, reading, Math.Min(MaxOutOfSight, reading.OutOfSight.Count + MaxAbove), until); }
        reading.Page = null;
    }

    /// <summary>A field for a key or a code can be one Windows does not know to be secret. Such a one is not named, not searched and not scrolled to.</summary>
    private static bool IsSecret(AutomationElement told, string kind) =>
        told.Cached.IsPassword || RiskPolicyEngine.IsPasswordTarget(new UiElementNode(0, kind, told.Cached.Name ?? "", told.Cached.AutomationId, null, default, true, true, false, true, 0, null));

    /// <summary>Notes what is called what in a part of the window that has to be scrolled to.</summary>
    private static void LookOutOfSight(AutomationElement element, int depth, int maxDepth, Reading reading, int most, long until)
    {
        var told = element.Cached;
        var kind = NormalizeControlType(told.ControlType);
        if (reading.RanOut || told.IsPassword || !told.IsOffscreen || IsSecret(element, kind)) return;
        // In a web page a line of text in a list, and a cell in a table, are of the same kind as those that can be pressed.
        if (LiveElementReader.IsPressable(kind) && !string.IsNullOrWhiteSpace(told.Name) && (kind is not ("ListItem" or "DataItem") || CapabilitiesOf(element) != UiaCapabilities.None))
        {
            if (element.GetCachedPropertyValue(AutomationElement.IsScrollItemPatternAvailableProperty) is not true) return;
            var one = new OutOfSight(kind, told.Name.Trim());
            // The number of a footnote says nothing to anybody, and a name that is there twice cannot be asked for by name.
            if (!one.Name.Any(char.IsLetter) && !one.Name.All(char.IsDigit)) return;
            lock (reading.Elements)
            {
                if (reading.OutOfSight.Contains(one)) return;
                reading.OutOfSightCount++;
                if (reading.OutOfSight.Count < most) reading.OutOfSight.Add(one);
            }
            return;
        }
        // Once there are enough, no more parts are asked what is in them.
        if (reading.OutOfSight.Count >= most) return;
        // Not into a page or a window of its own: that is another tab, or something that is hidden and not scrolled away.
        if (kind is not ("Group" or "Pane" or "Custom" or "List" or "Table" or "DataGrid" or "Tree" or "ListItem" or "DataItem") || told.NativeWindowHandle != 0 || depth > maxDepth || Environment.TickCount64 >= until) return;
        try
        {
            foreach (var child in WhatIsIn(element, told.ControlType, reading, isOutOfSight: true))
            {
                if (reading.RanOut || reading.OutOfSight.Count >= most || Environment.TickCount64 >= until) return;
                LookOutOfSight(child, depth + 1, maxDepth, reading, most, until);
            }
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { }
    }

    /// <summary>Scrolls to a control that is in the window and out of sight, the way the program does that itself. Nothing is pressed, and the mouse stays where it is.</summary>
    /// <param name="exactly">The control has to be called just that, and not something that begins or ends with it.</param>
    /// <param name="anything">Only to look at: a heading or a picture will do, and the first of several.</param>
    /// <returns>Where the control is now, and how many there are by that name. With more than one nothing is scrolled.</returns>
    public (ScreenRect? At, int Found) BringIntoView(nint hWnd, string name, string? controlType, WindfallConfig config, bool exactly = false, bool anything = false)
    {
        if (hWnd == nint.Zero || string.IsNullOrWhiteSpace(name) || WindowEnumerator.GetWindowInfo(hWnd, config) is not { IsPrivacyExcluded: false, IsMinimized: false }) return (null, 0);
        var wanted = name.Trim();
        var found = Hidden(hWnd, wanted, controlType, anything, config);
        if (found.Count == 0 && !exactly &&
            _registry.ToldOutOfSight(hWnd.ToInt64()).Where(h => h.Name.Contains(wanted, StringComparison.OrdinalIgnoreCase)).Select(h => h.Name).Distinct().ToArray() is [var whole])
            found = Hidden(hWnd, whole, controlType, anything, config);
        return found.Count == 1 || (anything && found.Count > 0) ? (ScrollTo(found[0]), 1) : (null, found.Count);
    }

    private static IReadOnlyList<AutomationElement> Hidden(nint hWnd, string name, string? controlType, bool anything, WindfallConfig config) => LiveElementReader.Bounded(() =>
    {
        // Only the name is asked of everything. Whether it is out of sight takes a program much longer to say.
        var called = AutomationElement.FromHandle(hWnd).FindAll(TreeScope.Descendants, new PropertyCondition(AutomationElement.NameProperty, name, PropertyConditionFlags.IgnoreCase)).Cast<AutomationElement>().Take(60)
            .Select(Told).OfType<AutomationElement>().Where(e => e.Cached.IsOffscreen && e.GetCachedPropertyValue(AutomationElement.IsScrollItemPatternAvailableProperty) is true && !IsSecret(e, NormalizeControlType(e.Cached.ControlType)))
            // A private window can lie inside the one it belongs to.
            .Where(e => LiveElementReader.TopWindowOf(e) is var top && (top == hWnd || top == nint.Zero || WindowEnumerator.GetWindowInfo(top, config) is not { IsPrivacyExcluded: true })).ToList();
        // One of them can have gone away meanwhile.
        static AutomationElement? Told(AutomationElement e)
        {
            try { return e.GetUpdatedCache(InOneCall); }
            catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException) { return null; }
        }
        bool IsKind(AutomationElement e) => NormalizeControlType(e.Cached.ControlType) is var kind && (controlType is null ? LiveElementReader.IsPressable(kind) : kind.Equals(controlType, StringComparison.OrdinalIgnoreCase));
        var all = called.Where(IsKind).Take(20).ToList();
        if (anything && all.Count == 0) return called;
        // A line in a list and the box or link in it are called the same, and are one thing.
        return all.Where(e => !all.Any(o => !ReferenceEquals(o, e) && LiveElementReader.IsSameOrInside(e, o) && !LiveElementReader.IsSameOrInside(o, e))).ToList();
    // A web page can have thirty thousand things in it. To search them all takes less time than to look for it a screenful at a time.
    }, 4000) ?? [];

    /// <summary>Scrolls to the next place out of sight where a text says so: a heading in a web page, a word in a document. Nothing is pressed or marked.</summary>
    /// <returns>Where it is now, and whether it is to be seen in the window at all.</returns>
    public (ScreenRect? At, bool IsInView) BringTextIntoView(nint hWnd, string text, WindfallConfig config)
    {
        if (hWnd == nint.Zero || string.IsNullOrWhiteSpace(text) || WindowEnumerator.GetWindowInfo(hWnd, config) is not { IsPrivacyExcluded: false, IsMinimized: false } window) return (null, false);
        // A dialog of the window can have been read since.
        if (_registry.LatestSnapshot is not { } last || last.TargetWindow.Handle != hWnd.ToInt64()) last = InspectWindow(hWnd.ToInt64(), config);
        return ((ScreenRect?, bool)?)LiveElementReader.Bounded<object>(() =>
        {
            var isInView = false;
            // The biggest one that was read: a page, and not the line with its address.
            var written = last.Elements.Where(e => e.ControlType is "Document" or "Edit" && !RiskPolicyEngine.IsPasswordTarget(e)).OrderByDescending(e => e.ControlType == "Document").ThenByDescending(e => (long)e.Bounds.Width * e.Bounds.Height);
            if (written.Select(e => _registry.GetHandle(e.Id)?.TryGetCurrentPattern(TextPattern.Pattern, out var pattern) == true ? (Text: (TextPattern)pattern, e.Bounds) : default).FirstOrDefault(d => d.Text is not null) is not { Text: { } document } place) return (default(ScreenRect?), false);
            var inside = place.Bounds.Intersect(window.Bounds);
            var rest = document.DocumentRange;
            ScreenRect? Shown(System.Windows.Automation.Text.TextPatternRange words) => words.GetBoundingRectangles() is [var first, ..] && ToScreenRect(first) is { IsEmpty: false } r && inside.Contains(r.CenterX, r.CenterY) ? r : null;
            for (var i = 0; i < 20 && rest.FindText(text.Trim(), false, true) is { } found; i++)
            {
                if (Shown(found) is null)
                {
                    // What was in view need not be there after this.
                    isInView = false;
                    found.ScrollIntoView(true);
                    ScreenRect? before = null;
                    for (var until = Environment.TickCount64 + 900; Environment.TickCount64 < until; Thread.Sleep(50))
                    {
                        var now = Shown(found);
                        if (now is not null && now == before) return (now, true);
                        before = now;
                    }
                }
                else isInView = true;
                rest = rest.Clone();
                rest.MoveEndpointByRange(System.Windows.Automation.Text.TextPatternRangeEndpoint.Start, found, System.Windows.Automation.Text.TextPatternRangeEndpoint.End);
            }
            return (default(ScreenRect?), isInView);
        }, 4000) ?? (null, false);
    }

    /// <returns>Where it is now, or null when it did not come into view.</returns>
    internal static ScreenRect? ScrollTo(AutomationElement control)
    {
        try
        {
            var scrolling = Task.Run(() =>
            {
                // Nothing gets the keyboard by being looked for.
                if (!control.TryGetCurrentPattern(ScrollItemPattern.Pattern, out var pattern)) return false;
                ((ScrollItemPattern)pattern).ScrollIntoView();
                return true;
            });
            if (!scrolling.Wait(1000) || !scrolling.Result) return null;
            var top = LiveElementReader.TopWindowOf(control);
            var inside = top == nint.Zero ? default : WindowEnumerator.GetAccurateWindowBounds(top);
            // Many programs glide there. It is there when it stands still.
            ScreenRect? before = null;
            for (var until = Environment.TickCount64 + 900; Environment.TickCount64 < until; Thread.Sleep(50))
            {
                var now = control.Current.IsOffscreen ? default : ToScreenRect(control.Current.BoundingRectangle);
                if (!now.IsEmpty && now == before && (inside.IsEmpty || now.Intersects(inside))) return now;
                before = now;
            }
        }
        catch (Exception ex) when (ex is ElementNotAvailableException or System.Runtime.InteropServices.COMException or InvalidOperationException or AggregateException) { }
        return null;
    }

    /// <summary>How a control is set, where it says so, from an answer to <see cref="InOneCall"/>.</summary>
    internal static string? StateOf(AutomationElement told)
    {
        bool Has(AutomationProperty pattern) => told.GetCachedPropertyValue(pattern) is true;
        var isTree = told.Cached.ControlType == ControlType.TreeItem;
        var tick = Has(AutomationElement.IsTogglePatternAvailableProperty) && told.GetCachedPropertyValue(TogglePattern.ToggleStateProperty) is ToggleState state ? TickWord(state) : null;
        var picked = Has(AutomationElement.IsSelectionItemPatternAvailableProperty) && told.GetCachedPropertyValue(SelectionItemPattern.IsSelectedProperty) is true ? "selected" : null;
        var open = !Has(AutomationElement.IsExpandCollapsePatternAvailableProperty) ? null : told.GetCachedPropertyValue(ExpandCollapsePattern.ExpandCollapseStateProperty) switch
        {
            ExpandCollapseState.Expanded => "open",
            ExpandCollapseState.Collapsed when isTree => "closed",
            _ => null
        };
        return tick is null && picked is null && open is null ? null : string.Join(", ", new[] { tick, picked, open }.OfType<string>());
    }

    internal static string TickWord(ToggleState state) => state switch { ToggleState.On => "on", ToggleState.Off => "off", _ => "partly on" };

    /// <summary>Where a slider stands, and between what.</summary>
    private static string? RangeOf(AutomationElement told) =>
        told.GetCachedPropertyValue(AutomationElement.IsRangeValuePatternAvailableProperty) is true && told.GetCachedPropertyValue(RangeValuePattern.ValueProperty) is double now &&
        told.GetCachedPropertyValue(RangeValuePattern.MinimumProperty) is double from && told.GetCachedPropertyValue(RangeValuePattern.MaximumProperty) is double to && to > from
            ? string.Create(System.Globalization.CultureInfo.InvariantCulture, $"{now:0.##} ({from:0.##} to {to:0.##})")
            : null;

    private static UiaCapabilities CapabilitiesOf(AutomationElement told)
    {
        bool Has(AutomationProperty pattern) => told.GetCachedPropertyValue(pattern) is true;
        return (Has(AutomationElement.IsInvokePatternAvailableProperty) ? UiaCapabilities.Invoke : UiaCapabilities.None) |
               (Has(AutomationElement.IsValuePatternAvailableProperty) ? UiaCapabilities.Value : UiaCapabilities.None) |
               (Has(AutomationElement.IsSelectionItemPatternAvailableProperty) ? UiaCapabilities.SelectionItem : UiaCapabilities.None) |
               (Has(AutomationElement.IsTogglePatternAvailableProperty) ? UiaCapabilities.Toggle : UiaCapabilities.None) |
               (Has(AutomationElement.IsExpandCollapsePatternAvailableProperty) ? UiaCapabilities.ExpandCollapse : UiaCapabilities.None);
    }

    private static bool ShouldInclude(
        string typeName,
        string name,
        string? automationId,
        ScreenRect bounds,
        bool isFocusable,
        bool isPassword,
        int depth,
        bool includeNonInteractiveText)
    {
        if (depth == 0) return false;
        if (bounds.Width <= 1 || bounds.Height <= 1) return false;
        if (isPassword) return true;

        if (AlwaysKeepTypes.Contains(typeName))
            return !string.IsNullOrEmpty(name) || !string.IsNullOrEmpty(automationId) || isFocusable;

        if (typeName.Equals("Text", StringComparison.OrdinalIgnoreCase))
            return includeNonInteractiveText && !string.IsNullOrEmpty(name);

        if (InteractiveControlTypes.Contains(typeName) && isFocusable && !string.IsNullOrEmpty(name))
            return true;

        return false;
    }

    /// <summary>The hours of a timer: no kind of control that Windows has a name for, and yet something to go to and write in. The cells of a table are left out, for there can be thousands.</summary>
    private static bool IsFieldOfItsOwnKind(AutomationElement told, string typeName, string name, bool isFocusable) =>
        typeName == "Custom" && isFocusable && name.Length > 0 && told.GetCachedPropertyValue(AutomationElement.IsSelectionItemPatternAvailableProperty) is not true && told.GetCachedPropertyValue(AutomationElement.IsGridItemPatternAvailableProperty) is not true &&
        (told.GetCachedPropertyValue(AutomationElement.IsValuePatternAvailableProperty) is true || told.GetCachedPropertyValue(AutomationElement.IsRangeValuePatternAvailableProperty) is true);

    private static readonly CacheRequest ItsValue = ValueOnly();

    private static CacheRequest ValueOnly()
    {
        var one = new CacheRequest { TreeScope = TreeScope.Element };
        one.Add(ValuePattern.ValueProperty);
        return one;
    }

    private static string? TryReadValueSafe(AutomationElement element, string typeName, bool hasValue)
    {
        try
        {
            if (hasValue && element.GetUpdatedCache(ItsValue).GetCachedPropertyValue(ValuePattern.ValueProperty) is string { Length: > 0 } v)
                return v.Length > 160 ? v[..160] + "…" : v;

            // React / Electron / ProseMirror contenteditable Edit controls often expose TextPattern instead of ValuePattern.
            if (typeName.Equals("Edit", StringComparison.OrdinalIgnoreCase) &&
                element.TryGetCurrentPattern(TextPattern.Pattern, out var txtObj) &&
                txtObj is TextPattern tp)
            {
                var t = tp.DocumentRange?.GetText(240)?.Trim();
                if (!string.IsNullOrEmpty(t))
                    return t.Length > 160 ? t[..160] + "…" : t;
            }
        }
        catch { }
        return null;
    }

    internal static ScreenRect ToScreenRect(object? rectObj)
    {
        if (rectObj is Rect r && !r.IsEmpty && !double.IsInfinity(r.X) && !double.IsInfinity(r.Y) && !double.IsNaN(r.Width))
        {
            return new ScreenRect(
                (int)Math.Round(r.X),
                (int)Math.Round(r.Y),
                Math.Max(0, (int)Math.Round(r.Width)),
                Math.Max(0, (int)Math.Round(r.Height)));
        }
        return new ScreenRect(0, 0, 0, 0);
    }

    /// <summary>The kind of a control that came with <see cref="InOneCall"/>. A time in a browser says that it is a group, and has a value to be set like any other field.</summary>
    internal static string KindOf(AutomationElement told) =>
        NormalizeControlType(told.Cached.ControlType) is var kind && kind == "Group" &&
            told.GetCachedPropertyValue(AutomationElement.IsValuePatternAvailableProperty) is true && told.GetCachedPropertyValue(AutomationElement.IsInvokePatternAvailableProperty) is true ? "Edit" : kind;

    internal static string NormalizeControlType(ControlType? ct)
    {
        if (ct is null) return "Unknown";
        var prog = ct.ProgrammaticName;
        var dot = prog.LastIndexOf('.');
        return dot >= 0 ? prog[(dot + 1)..] : prog;
    }

    internal static bool IsChromiumOrElectronWindow(nint topHwnd, string proc)
    {
        if (topHwnd != nint.Zero)
        {
            var cls = new System.Text.StringBuilder(64);
            if (NativeMethods.GetClassName(topHwnd, cls, cls.Capacity) > 0 &&
                cls.ToString().StartsWith("Chrome_WidgetWin_", StringComparison.Ordinal))
            {
                return true;
            }
        }

        return proc.Equals("chrome", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("msedge", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("brave", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("vivaldi", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("antigravity", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("code", StringComparison.OrdinalIgnoreCase) ||
               proc.Equals("cursor", StringComparison.OrdinalIgnoreCase);
    }

    private static void TryWakeChromiumAccessibility(nint topHwnd)
    {
        if (topHwnd == nint.Zero) return;
        try
        {
            var sb = new System.Text.StringBuilder(128);
            NativeMethods.EnumChildWindows(topHwnd, (child, _) =>
            {
                if (!NativeMethods.IsWindowVisible(child))
                    return true;

                sb.Clear();
                if (NativeMethods.GetClassName(child, sb, sb.Capacity) > 0 &&
                    sb.ToString().StartsWith("Chrome_RenderWidgetHostHWND", StringComparison.Ordinal))
                {
                    NativeMethods.SendMessageTimeout(
                        child,
                        NativeMethods.WM_GETOBJECT,
                        nint.Zero,
                        NativeMethods.OBJID_CLIENT,
                        NativeMethods.SMTO_ABORTIFHUNG,
                        45,
                        out nuint _);
                }
                // Continue enumerating so multi-webview Electron apps (like Antigravity & VS Code) wake ALL renderers!
                return true;
            }, nint.Zero);
        }
        catch { }
    }
}

using System.Diagnostics;
using System.IO;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Threading;
using Windfall.Core.Audit;
using Windfall.Core.Ipc;
using Windfall.Core.Macros;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Mcp;
using Windfall.Native.Capture;
using Windfall.Native.Hooks;
using Windfall.Native.Input;
using Windfall.Native.Uia;
using Windfall.Native.Win32;
using Xunit;

namespace Windfall.Tests;

/// <summary>
/// Verifies Trick 1: opt-in thenLook ("controls", "text", "screenshot"), automatic controls after OpenUrl
/// and on early batch stop, Privacy Shield isolation, and zero UIA overhead on ordinary clicks when omitted.
/// </summary>
[Collection("RealWindow")]
public sealed class ThenLookTests : IDisposable
{
    private readonly LookTestWindow _window = new();
    private readonly ElementRegistry _registry = new();
    private readonly UiTreeInspector _inspector;
    private readonly ScreenCapturer _capturer;
    private readonly InputExecutor _executor;
    private readonly MacroStore _macros = new();
    private readonly GlobalInputGuard _guard = new();
    private readonly string _auditPath = Path.Combine(Path.GetTempPath(), $"windfall-thenlook-{Guid.NewGuid():N}.jsonl");

    public ThenLookTests()
    {
        _inspector = new UiTreeInspector(_registry);
        _capturer = new ScreenCapturer(_registry);
        _executor = new InputExecutor(_registry, _inspector, new RiskPolicyEngine(), _guard, new AuditLogger(_auditPath), _macros, _capturer)
        {
            ConfirmationHandler = (_, decision, _, _) =>
            {
                if (Environment.IsPrivilegedProcess && decision.Reason.Contains("runs as administrator")) return Task.FromResult(true);
                return Task.FromResult(false);
            }
        };
    }

    public void Dispose()
    {
        _window.Dispose();
        if (File.Exists(_auditPath)) File.Delete(_auditPath);
    }

    private UiTreeSnapshot Look() => _inspector.InspectWindow(_window.Handle, new WindfallConfig());
    private static UiElementNode Find(UiTreeSnapshot tree, string name) => tree.Elements.Single(e => e.Name == name);

    private Task<ActionBatchResult> Do(string? thenLook, params ActionStep[] steps) =>
        _executor.ExecuteBatchAsync(new ActionBatchRequest(steps, ThenLook: thenLook), SafetyMode.TieredLive, new WindfallConfig());

    private static int ParseId(string text, string name, string controlType = "Button")
    {
        var match = Regex.Match(text, $@"\[(\d+)\]\s+{Regex.Escape(controlType)}\s+""{Regex.Escape(name)}""");
        Assert.True(match.Success, $"Expected {controlType} \"{name}\" in:\n{text}");
        return int.Parse(match.Groups[1].Value);
    }

    [Fact]
    public async Task ThenLookControls_ReturnsNewViewControlsReadyToClickWithoutInspect()
    {
        var navId = Find(Look(), "Nästa sida").Id;

        var nav = await Do("controls", new ActionStep(ActionKind.InvokeOrClickId, ElementId: navId, TargetName: "Nästa sida"));

        Assert.True(nav.Succeeded, nav.Summary);
        Assert.NotNull(nav.Appeared);
        Assert.Null(nav.Screenshot);
        Assert.Contains("Slutför steg", nav.Appeared);
        // Non-interactive body text should stay out when only controls were requested.
        Assert.DoesNotContain("Statusrapport 2026-12-21", nav.Appeared);

        var finishId = ParseId(nav.Appeared!, "Slutför steg");
        var finished = await Do(null, new ActionStep(ActionKind.InvokeOrClickId, ElementId: finishId, TargetName: "Slutför steg"));

        Assert.True(finished.Succeeded, finished.Summary);
        Assert.Contains("Slutför steg", _window.PressedSoFar());
    }

    [Fact]
    public async Task ThenLookText_IncludesNonInteractiveTextFromTheUpdatedView()
    {
        var navId = Find(Look(), "Nästa sida").Id;

        var nav = await Do("text", new ActionStep(ActionKind.InvokeOrClickId, ElementId: navId, TargetName: "Nästa sida"));

        Assert.True(nav.Succeeded, nav.Summary);
        Assert.NotNull(nav.Appeared);
        Assert.Null(nav.Screenshot);
        Assert.Contains("Slutför steg", nav.Appeared);
        Assert.Contains("Statusrapport 2026-12-21", nav.Appeared);
    }

    [Fact]
    public async Task StepsThatStop_ComeBackWithThePictureThatWasAskedFor()
    {
        Look();
        var picture = new ScreenshotResult(false, Convert.ToBase64String([0xFF, 0xD8, 0xFF, 0xD9]), "image/jpeg", 480, 360, new ScreenRect(100, 100, 480, 360), 1, 1, "0123456789abcdef", 0, 0, null);
        _executor.ScreenshotRunner = (_, _) => picture;
        var missing = new ActionStep(ActionKind.ClickSemantic, TargetName: "Finns inte här");

        var seen = await Do("screenshot", missing);
        Assert.Equal((false, "element_not_found"), (seen.Succeeded, seen.Outcomes[0].Status));
        Assert.Same(picture, seen.Screenshot);
        Assert.Null(seen.Appeared);

        // Without one it is told what is there, as before. So it is when no picture can be taken.
        foreach (var asked in new[] { "controls", null })
        {
            var told = await Do(asked, missing);
            Assert.Null(told.Screenshot);
            Assert.StartsWith("Window: ", told.Appeared, StringComparison.Ordinal);
        }
        _executor.ScreenshotRunner = (_, _) => throw new InvalidOperationException();
        Assert.StartsWith("Window: ", (await Do("screenshot", missing)).Appeared, StringComparison.Ordinal);
    }

    [Fact]
    public async Task ThenLookScreenshot_ReturnsJpegAndMcpEmitsTextAndImageBlocks()
    {
        var quietId = Find(Look(), "Stilla knapp").Id;
        var stubBase64 = Convert.ToBase64String([0xFF, 0xD8, 0xFF, 0xD9]);
        ScreenshotRequest? capturedReq = null;
        _executor.ScreenshotRunner = (req, _) =>
        {
            capturedReq = req;
            return new ScreenshotResult(
                Unchanged: false,
                ImageBase64: stubBase64,
                MimeType: "image/jpeg",
                ImageWidth: 480,
                ImageHeight: 360,
                SourceBounds: new ScreenRect(100, 100, 480, 360),
                ScaleX: 1.0,
                ScaleY: 1.0,
                HashHex: "0123456789abcdef",
                RedactedWindowCount: 0,
                AnnotatedElementCount: 3,
                TargetWindow: new WindowInfo(_window.Handle, "Windfall ThenLook Test", "Windfall.Tests", Environment.ProcessId, new ScreenRect(100, 100, 480, 360), true, false, false, false));
        };

        var res = await Do("screenshot", new ActionStep(ActionKind.InvokeOrClickId, ElementId: quietId, TargetName: "Stilla knapp"));

        Assert.True(res.Succeeded, res.Summary);
        Assert.NotNull(capturedReq);
        Assert.Equal(_window.Handle, capturedReq!.WindowHandle);
        Assert.False(capturedReq.SkipIfUnchanged);
        Assert.NotNull(res.Screenshot);
        Assert.False(res.Screenshot!.Unchanged);
        Assert.Equal(stubBase64, res.Screenshot.ImageBase64);
        Assert.Equal("image/jpeg", res.Screenshot.MimeType);

        // Verify the MCP formatter strips base64 from the JSON text and emits an MCP image content block.
        var mcp = McpStdioServer.FormatActBatchResponse(new IpcResponse("1", true, IpcSerializer.ToNode(res)));
        Assert.False(mcp["isError"]!.GetValue<bool>());
        var content = Assert.IsType<JsonArray>(mcp["content"]);
        Assert.Equal(2, content.Count);
        Assert.Equal("text", content[0]!["type"]!.GetValue<string>());
        Assert.DoesNotContain("imageBase64", content[0]!["text"]!.GetValue<string>());
        Assert.Equal("image", content[1]!["type"]!.GetValue<string>());
        Assert.Equal("image/jpeg", content[1]!["mimeType"]!.GetValue<string>());
        Assert.Equal(stubBase64, content[1]!["data"]!.GetValue<string>());
    }

    [Fact]
    public async Task ThenLookScreenshot_CaptureErrorNeverFailsAlreadyExecutedBatch()
    {
        var quietId = Find(Look(), "Stilla knapp").Id;
        _executor.ScreenshotRunner = (_, _) => throw new System.ComponentModel.Win32Exception("Desktop capture unavailable");

        var res = await Do("screenshot", new ActionStep(ActionKind.InvokeOrClickId, ElementId: quietId, TargetName: "Stilla knapp"));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Null(res.Screenshot);
        Assert.Contains("Stilla knapp", _window.PressedSoFar());
    }

    [Fact]
    public async Task EarlyStopOnMissingControl_AutomaticallyReturnsCurrentWindowControls()
    {
        var before = Look();
        var quietId = Find(before, "Stilla knapp").Id;

        // Step 1 succeeds; Step 2 asks for a control that is not on screen, halting the batch early.
        var res = await Do(null,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: quietId, TargetName: "Stilla knapp"),
            new ActionStep(ActionKind.ClickSemantic, TargetName: "Obefintlig knapp", WindowHandle: _window.Handle));

        Assert.False(res.Succeeded);
        Assert.Equal(2, res.Outcomes.Count);
        Assert.Equal("element_not_found", res.Outcomes[1].Status);
        Assert.NotNull(res.Appeared);
        Assert.Contains("Nästa sida", res.Appeared);
        Assert.Contains("Stilla knapp", res.Appeared);

        // The [numbers] returned on early stop are live and immediately usable.
        var nextId = ParseId(res.Appeared!, "Nästa sida");
        var retry = await Do(null, new ActionStep(ActionKind.InvokeOrClickId, ElementId: nextId, TargetName: "Nästa sida"));
        Assert.True(retry.Succeeded, retry.Summary);
    }

    [Fact]
    public async Task EarlyStopOnNoVisibleChangeHaltingFollowUp_AutomaticallyReturnsControls()
    {
        Assert.True(await _window.BringToFrontAsync(waitForStillFrame: true), "LookTestWindow did not become foreground and visually settled.");
        var inertId = Find(Look(), "Händer inget").Id;

        // Step 1 is an inert button (ClickWatch sees no visible change); Step 2 is a blind key press, so batch stops early.
        var res = await Do(null,
            new ActionStep(ActionKind.InvokeOrClickId, ElementId: inertId, TargetName: "Händer inget"),
            new ActionStep(ActionKind.KeyCombo, Keys: "F13"));

        Assert.False(res.Succeeded);
        Assert.Single(res.Outcomes);
        Assert.Equal(false, res.Outcomes[0].Verified);
        Assert.NotNull(res.Appeared);
        Assert.Contains("Nästa sida", res.Appeared);
    }

    [Fact]
    public async Task OpenUrl_AutomaticallyReturnsControlsWhenSameWindowUpdatesTitle()
    {
        Assert.True(await _window.BringToFrontAsync(), "LookTestWindow did not become foreground and unobstructed.");
        _executor.OpenUrlRunner = (_, _) =>
        {
            _window.SimulateNavigation("Exempelsida — Öppnad", showSecondView: true);
            return Task.FromResult(new ActionStepOutcome(0, ActionKind.OpenUrl, true, false, false, "ok", "Opened https://example.com", null, true));
        };

        var res = await Do(null, new ActionStep(ActionKind.OpenUrl, Url: "https://example.com"));

        Assert.True(res.Succeeded, res.Summary);
        Assert.NotNull(res.Appeared);
        Assert.False(res.Appeared!.StartsWith("New window:", StringComparison.Ordinal));
        Assert.Contains("Exempelsida — Öppnad", res.Appeared);
        Assert.Contains("Slutför steg", res.Appeared);

        var finishId = ParseId(res.Appeared!, "Slutför steg");
        var clicked = await Do(null, new ActionStep(ActionKind.InvokeOrClickId, ElementId: finishId, TargetName: "Slutför steg"));
        Assert.True(clicked.Succeeded, clicked.Summary);
    }

    [Fact]
    public async Task OpenUrl_AutomaticallyReturnsNewWindowControlsWhenAnotherWindowComesInFront()
    {
        Assert.True(await _window.BringToFrontAsync(), "LookTestWindow did not become foreground and unobstructed.");
        _executor.OpenUrlRunner = (_, _) =>
        {
            _window.OpenBrowserLikeWindow("Sökresultat — Webb");
            return Task.FromResult(new ActionStepOutcome(0, ActionKind.OpenUrl, true, false, false, "ok", "Opened https://example.com", null, true));
        };

        var res = await Do(null, new ActionStep(ActionKind.OpenUrl, Url: "https://example.com"));

        Assert.True(res.Succeeded, res.Summary);
        Assert.NotNull(res.Appeared);
        Assert.StartsWith("New window: \"Sökresultat — Webb\"", res.Appeared);
        Assert.Contains("Öppna artikel", res.Appeared);
    }

    [Fact]
    public async Task PrivacyShieldWindow_NeverLeaksViaThenLookOrOpenUrlOrEarlyStop()
    {
        Assert.True(await _window.BringToFrontAsync(), "LookTestWindow did not become foreground and unobstructed.");
        _executor.OpenUrlRunner = (_, _) =>
        {
            _window.OpenBrowserLikeWindow("InPrivate — Hemlig bank");
            return Task.FromResult(new ActionStepOutcome(0, ActionKind.OpenUrl, true, false, false, "ok", "Opened https://example.com", null, true));
        };

        var screenshotCalled = false;
        _executor.ScreenshotRunner = (_, _) =>
        {
            screenshotCalled = true;
            throw new InvalidOperationException("Must not capture a Privacy Shield window.");
        };

        var openRes = await Do(null, new ActionStep(ActionKind.OpenUrl, Url: "https://example.com"));
        Assert.True(openRes.Succeeded, openRes.Summary);
        Assert.Null(openRes.Appeared);

        var shotRes = await Do("screenshot", new ActionStep(ActionKind.WaitMs, TimeoutMs: 10, WindowHandle: _window.ChildHandle));
        Assert.True(shotRes.Succeeded, shotRes.Summary);
        Assert.False(screenshotCalled);
        Assert.Null(shotRes.Screenshot);
        Assert.Null(shotRes.Appeared);

        var controlsRes = await Do("controls", new ActionStep(ActionKind.WaitMs, TimeoutMs: 10, WindowHandle: _window.ChildHandle));
        Assert.True(controlsRes.Succeeded, controlsRes.Summary);
        Assert.Null(controlsRes.Appeared);

        var stopRes = await Do(null, new ActionStep(ActionKind.ClickSemantic, TargetName: "Saknas", WindowHandle: _window.ChildHandle));
        Assert.False(stopRes.Succeeded);
        Assert.Null(stopRes.Appeared);
    }

    [Fact]
    public async Task OrdinaryClickWithoutThenLook_PerformsZeroExtraUiaWalks()
    {
        var before = Look();
        var quietId = Find(before, "Stilla knapp").Id;
        var snapBefore = before.SnapshotId;

        var res = await Do(null, new ActionStep(ActionKind.InvokeOrClickId, ElementId: quietId, TargetName: "Stilla knapp"));

        Assert.True(res.Succeeded, res.Summary);
        Assert.Null(res.Appeared);
        Assert.Null(res.Screenshot);
        Assert.Equal(snapBefore, _registry.LatestSnapshot!.SnapshotId);
    }

    [Fact]
    public async Task BatchSchemaAndPrompt_PreferOneBatchAndDiscourageRoutineScreenshots()
    {
        var server = new McpStdioServer(new WindfallPipeClient("windfall-test-unused-pipe"));
        using var input = new StringReader("""{"jsonrpc":"2.0","id":1,"method":"tools/list"}""" + "\n");
        using var output = new StringWriter();
        await server.RunAsync(input, output, CancellationToken.None);

        var root = JsonNode.Parse(output.ToString())!;
        var batch = root["result"]!["tools"]!.AsArray()
            .Single(t => t!["name"]!.GetValue<string>() == "desktop_act_batch")!;
        var desc = batch["description"]!.GetValue<string>();
        var thenLookDesc = batch["inputSchema"]!["properties"]!["thenLook"]!["description"]!.GetValue<string>();

        Assert.Contains("ONE batch", desc);
        Assert.Contains("avoid thenLook='screenshot' on routine steps", desc);
        Assert.Contains("Avoid 'screenshot' on routine steps", thenLookDesc);
        Assert.Contains("avoid thenLook=\"screenshot\" on routine steps", Windfall.Core.Assistants.AssistantPrompt.Rules);
    }

    [Fact]
    public async Task InspectAfterTransitionAsync_PollsSparseNewWindowUntilControlsPopulate()
    {
        _window.OpenSparseChildWindow("Laddar vy");
        var childHwnd = _window.ChildHandle;
        var populator = Task.Run(async () =>
        {
            await Task.Delay(200);
            _window.PopulateChildControls(8);
        });

        var snap = await _executor.InspectAfterTransitionAsync(childHwnd, includeText: false, waitIfSparse: true, new WindfallConfig(), CancellationToken.None);
        await populator;

        Assert.NotNull(snap);
        Assert.True(snap!.Elements.Count >= 6, $"Expected >= 6 controls after sparse-window settle, got {snap.Elements.Count}.");
    }

    [Fact]
    public async Task InspectAfterTransitionAsync_ReturnsNullWhenWindowTurnsPrivateOrCancelledMidPoll()
    {
        _window.OpenSparseChildWindow("Öppen flik");
        var childHwnd = _window.ChildHandle;

        // Flip to Privacy Shield mid-poll via title change.
        var flipper = Task.Run(async () =>
        {
            await Task.Delay(120);
            _window.SetChildTitle("Swedbank - Mina konton - Google Chrome");
        });
        var privateSnap = await _executor.InspectAfterTransitionAsync(childHwnd, includeText: false, waitIfSparse: true, new WindfallConfig(), CancellationToken.None);
        await flipper;
        Assert.Null(privateSnap);

        // Cancel mid-poll via cancellation token.
        _window.OpenSparseChildWindow("Stilla flik");
        using var cts = new CancellationTokenSource(120);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            _executor.InspectAfterTransitionAsync(_window.ChildHandle, includeText: false, waitIfSparse: true, new WindfallConfig(), cts.Token));
    }

    [Fact]
    public void FormatWindowControls_CapsAtSixtyElementsWhenRequested()
    {
        var window = new WindowInfo(1, "Test", "test", 10, new ScreenRect(0, 0, 800, 600), true, false, false, false);
        var elements = Enumerable.Range(1, 90)
            .Select(i => new UiElementNode(i, "Button", $"Knapp {i}", null, null, new ScreenRect(0, i * 20, 80, 18), true, true, false, false, 1, null, UiaCapabilities.Invoke))
            .ToArray();
        var snap = new UiTreeSnapshot(1, DateTimeOffset.UtcNow, window, elements, 90, false);

        var formatted = Windfall.Core.Formatting.UiTreeFormatter.FormatWindowControls(snap, maxElements: 60);
        Assert.Contains("Knapp 60", formatted);
        Assert.DoesNotContain("Knapp 61", formatted);
    }

    private sealed class LookTestWindow : IDisposable
    {
        private readonly Thread _thread;
        private readonly ManualResetEventSlim _ready = new();
        private Window _window = null!;
        private Window? _child;
        private StackPanel _firstView = null!;
        private StackPanel _secondView = null!;
        private TextBlock _counter = null!;
        private int _clicks;
        private readonly List<string> _pressed = [];

        public long Handle { get; private set; }
        public long ChildHandle { get; private set; }

        public LookTestWindow()
        {
            _thread = new Thread(() =>
            {
                NativeMethods.EnablePerMonitorDpiV2();
                _window = new Window
                {
                    Title = "Windfall ThenLook Test",
                    Width = 480,
                    Height = 360,
                    Left = 100,
                    Top = 100,
                    ShowActivated = false,
                    ShowInTaskbar = false,
                    Topmost = true,
                    WindowStartupLocation = WindowStartupLocation.Manual
                };

                var root = new StackPanel { Margin = new Thickness(12) };
                _counter = new TextBlock { Text = "Clicks: 0", Margin = new Thickness(0, 0, 0, 8) };
                root.Children.Add(_counter);

                _firstView = new StackPanel();
                var quiet = new Button { Content = "Stilla knapp", Height = 32, Margin = new Thickness(0, 0, 0, 6) };
                quiet.Click += (_, _) =>
                {
                    lock (_pressed) _pressed.Add("Stilla knapp");
                    _clicks++;
                    _counter.Text = $"Clicks: {_clicks}";
                };

                var inert = new Button { Content = "Händer inget", Height = 32, Margin = new Thickness(0, 0, 0, 6) };
                // Intentionally produces no visual change so ClickWatch reports Verified = false.

                var next = new Button { Content = "Nästa sida", Height = 32, Margin = new Thickness(0, 0, 0, 6) };
                next.Click += (_, _) =>
                {
                    lock (_pressed) _pressed.Add("Nästa sida");
                    _firstView.Visibility = Visibility.Collapsed;
                    _secondView.Visibility = Visibility.Visible;
                };

                _firstView.Children.Add(quiet);
                _firstView.Children.Add(inert);
                _firstView.Children.Add(next);

                _secondView = new StackPanel { Visibility = Visibility.Collapsed };
                _secondView.Children.Add(new TextBlock { Text = "Statusrapport 2026-12-21: allt klart", Margin = new Thickness(0, 0, 0, 8) });
                var finish = new Button { Content = "Slutför steg", Height = 32 };
                finish.Click += (_, _) =>
                {
                    lock (_pressed) _pressed.Add("Slutför steg");
                    _clicks++;
                    _counter.Text = $"Clicks: {_clicks}";
                };
                _secondView.Children.Add(finish);

                root.Children.Add(_firstView);
                root.Children.Add(_secondView);
                _window.Content = root;

                _window.ContentRendered += (_, _) =>
                {
                    Handle = new WindowInteropHelper(_window).Handle.ToInt64();
                    _ready.Set();
                };
                _window.Show();
                System.Windows.Threading.Dispatcher.Run();
            });
            _thread.SetApartmentState(ApartmentState.STA);
            _thread.IsBackground = true;
            _thread.Start();
            Assert.True(_ready.Wait(TimeSpan.FromSeconds(10)), "LookTestWindow did not open in time.");
        }

        public async Task<bool> BringToFrontAsync(bool waitForStillFrame = false)
        {
            var hWnd = new nint(Handle);
            WindowEnumerator.FocusWindow(hWnd);
            _window.Dispatcher.Invoke(() => { }, DispatcherPriority.Render);

            var sw = Stopwatch.StartNew();
            var config = new WindfallConfig();
            ScreenFrame? lastFrame = null;
            while (sw.Elapsed < TimeSpan.FromSeconds(2))
            {
                if (NativeMethods.GetForegroundWindow().ToInt64() == Handle &&
                    WindowEnumerator.GetWindowInfo(hWnd, config)?.Bounds is { IsEmpty: false } bounds &&
                    LiveElementReader.RootWindowAt(bounds.CenterX, bounds.CenterY).ToInt64() == Handle)
                {
                    if (!waitForStillFrame)
                    {
                        _window.Dispatcher.Invoke(() => { }, DispatcherPriority.Render);
                        return true;
                    }

                    var visible = bounds.Intersect(WindowEnumerator.GetVirtualScreenBounds());
                    var current = ClickWatch.TryCapture(visible);
                    if (current is not null && lastFrame is not null && !current.DiffersFrom(lastFrame))
                        return true;
                    lastFrame = current;
                }
                else
                {
                    lastFrame = null;
                }
                await Task.Delay(50);
            }
            return false;
        }

        public void SimulateNavigation(string newTitle, bool showSecondView) => _window.Dispatcher.Invoke(() =>
        {
            _window.Title = newTitle;
            if (showSecondView)
            {
                _firstView.Visibility = Visibility.Collapsed;
                _secondView.Visibility = Visibility.Visible;
            }
            _window.Activate();
        });

        public void OpenBrowserLikeWindow(string title) => _window.Dispatcher.Invoke(() =>
        {
            _child?.Close();
            var btn = new Button { Content = "Öppna artikel", Height = 32, Margin = new Thickness(12) };
            _child = new Window
            {
                Title = title,
                Width = 380,
                Height = 240,
                Left = 140,
                Top = 140,
                ShowInTaskbar = false,
                Topmost = true,
                WindowStartupLocation = WindowStartupLocation.Manual,
                Content = new StackPanel { Children = { btn } }
            };
            _child.Show();
            ChildHandle = new WindowInteropHelper(_child).Handle.ToInt64();
            _child.Activate();
        });

        public void OpenSparseChildWindow(string title) => _window.Dispatcher.Invoke(() =>
        {
            _child?.Close();
            _child = new Window
            {
                Title = title,
                Width = 380,
                Height = 260,
                Left = 140,
                Top = 140,
                WindowStyle = WindowStyle.None,
                ResizeMode = ResizeMode.NoResize,
                ShowInTaskbar = false,
                Topmost = true,
                WindowStartupLocation = WindowStartupLocation.Manual,
                Content = new StackPanel()
            };
            _child.Show();
            ChildHandle = new WindowInteropHelper(_child).Handle.ToInt64();
            _child.Activate();
        });

        public void SetChildTitle(string title) => _window.Dispatcher.Invoke(() => { if (_child is not null) _child.Title = title; });

        public void PopulateChildControls(int count) => _window.Dispatcher.Invoke(() =>
        {
            if (_child?.Content is not StackPanel panel) return;
            for (var i = 1; i <= count; i++)
                panel.Children.Add(new Button { Content = $"Laddad knapp {i}", Height = 24, Margin = new Thickness(4) });
        });

        public IReadOnlyList<string> PressedSoFar() { lock (_pressed) return [.. _pressed]; }

        public void Dispose()
        {
            try
            {
                _window.Dispatcher.Invoke(() =>
                {
                    _child?.Close();
                    _window.Close();
                    _window.Dispatcher.InvokeShutdown();
                });
            }
            catch { }
            _thread.Join(TimeSpan.FromSeconds(3));
            _ready.Dispose();
        }
    }
}

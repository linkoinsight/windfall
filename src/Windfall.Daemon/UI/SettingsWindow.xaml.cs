using System.Windows;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;
using Windfall.Core.Assistants;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Hooks;
using ComboBox = System.Windows.Controls.ComboBox;
using KeyEventArgs = System.Windows.Input.KeyEventArgs;
using Shortcut = Windfall.Native.Hooks.Shortcut;

namespace Windfall.Daemon.UI;

/// <summary>What the settings window needs from the rest of Windfall.</summary>
public interface ISettingsHost
{
    WindfallConfig Config { get; }

    /// <summary>Takes effect at once and is remembered.</summary>
    void Change(Func<WindfallConfig, WindfallConfig> change, params string[] names);

    /// <summary>The next thing said, as the speech engine spelled it, or null when nothing was.</summary>
    Task<string?> HearOnceAsync(CancellationToken ct);

    /// <summary>Lets the talk shortcut through while a new one is being chosen.</summary>
    bool ShortcutPaused { set; }

    /// <summary>How many millions of bytes have to be fetched for this choice. 0 when it is here.</summary>
    int SpeechToFetch(SpokenLanguages chosen);

    /// <summary>The same for the voice that answers are read in.</summary>
    int VoiceToFetch { get; }

    /// <summary>How much of it has arrived, from 0 to 1, while it is on its way.</summary>
    double? VoiceCame { get; }

    SpokenLanguages Hears(SpokenLanguages chosen);

    /// <summary>The assistants on this computer.</summary>
    IReadOnlyList<Assistant> Assistants { get; }

    /// <summary>Gets an assistant that is not here yet, has the user sign in to it, and uses it from then on. The window is told how it goes, and can be closed meanwhile.</summary>
    void Connect(Connectable what);

    /// <summary>What is going on while one is being connected. Null when none is.</summary>
    (Connectable What, string Text)? Connecting { get; }

    /// <summary>The newer version that is here and has not taken over yet, or null.</summary>
    string? NewVersion { get; }

    /// <summary>The window is told when there is one.</summary>
    void LookForNewVersion();

    /// <summary>Ends Windfall and starts the new one.</summary>
    void Update();

    /// <summary>The models of the assistant in use. Takes a few seconds, for it has to be started to tell.</summary>
    Task<IReadOnlyList<AssistantModel>> ModelsAsync();

    /// <summary>How much of the user's plan is used, from those that tell.</summary>
    Task<IReadOnlyList<PlanLimit>> PlanAsync();

    /// <summary>Whether Windfall is started when the user signs in to Windows.</summary>
    bool StartsWithWindows { get; set; }

    void ShowActivity();

    /// <summary>Opens the place where faults and bad answers are told to those who make Windfall.</summary>
    void ReportProblem();

    void ShowApps();

    void ShowRoutines();

    void ShowMemory();

    /// <summary>Whether there is a browser that Windfall can use in the background.</summary>
    bool CanWorkBeside { get; }

    /// <summary>The sites the user has signed in to there, or null when they have not opened it.</summary>
    IReadOnlyList<string>? BrowserSignIns { get; }

    /// <summary>Opens it where the user can see it, to sign in.</summary>
    Task ShowBrowserAsync();

    Task ClearBrowserAsync();
}

public partial class SettingsWindow : Window
{
    private static readonly (int Seconds, string Text)[] Silences = [(15, "15 seconds"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes"), (0, "Never")];

    private static readonly (SpokenLanguages Which, string Text)[] Languages = [(SpokenLanguages.English, "English only"), (SpokenLanguages.Swedish, "English and Swedish"), (SpokenLanguages.Many, "English and 24 more")];

    private static readonly (SafetyMode Mode, string Text, string Why)[] Safeties =
    [
        (SafetyMode.TieredLive, "Before risky steps", "Asks before it sends, pays, deletes, installs or runs a command."),
        (SafetyMode.FullLive, "Only the serious ones", "Asks before it pays or deletes. Sends and posts without asking."),
        (SafetyMode.DryRun, "Do nothing, just tell", "Says what it would do, and does nothing.")
    ];

    private readonly ISettingsHost _host;
    private Offered[] _assistants = [];
    private (string? Id, string Name)[] _models = [(null, "Automatic")];
    private bool _ready;
    private int _fetch;
    private CancellationTokenSource? _hearing;
    private bool _choosingKeys, _typed;
    private string? _keysNote;

    public SettingsWindow(ISettingsHost host)
    {
        _host = host;
        InitializeComponent();
        Look.Dress(this);
        MaxHeight = SystemParameters.WorkArea.Height;

        var config = host.Config;
        Phrase.Text = config.WakePhrase;
        Wakes.IsChecked = config.EnableWakeWord;
        ShowKeys();
        Quiet.ItemsSource = Silences.Select(s => s.Text).ToArray();
        Quiet.SelectedIndex = Math.Max(0, Array.FindIndex(Silences, s => s.Seconds == config.EndSessionAfterSeconds));
        Speech.ItemsSource = Languages.Select(s => s.Text).ToArray();
        // Until the user chooses, it is the one that goes with the languages in Windows.
        Speech.SelectedIndex = Array.FindIndex(Languages, l => l.Which == host.Hears(config.SpeechLanguages));
        TellSpeech();
        Safety.ItemsSource = Safeties.Select(s => s.Text).ToArray();
        Safety.SelectedIndex = Math.Max(0, Array.FindIndex(Safeties, s => s.Mode == config.DefaultSafetyMode));
        SafetyNote.Text = Safeties[Safety.SelectedIndex].Why;

        var any = ShowAssistants();
        TellConnecting();

        TellAloud();
        Stays.IsChecked = config.KeepLeafOnScreen;
        Tells.IsChecked = config.TellAboutComputer;
        Updates.IsChecked = config.KeepUpToDate;
        // The Store does it by itself.
        if (StoreApp.Family is not null) UpdatesRow.Visibility = Visibility.Collapsed;
        Starts.IsChecked = host.StartsWithWindows;
        BrowserRow.Visibility = host.CanWorkBeside ? Visibility.Visible : Visibility.Collapsed;
        ShowSignIns();
        Version.Text = $"Windfall {WindfallPaths.Version}. Your voice stays on this PC.";
        TellVersion();
        host.LookForNewVersion();
        _ready = true;
        if (any && host.Connecting is null) Loaded += (_, _) => FetchModels();

        Closed += (_, _) =>
        {
            _hearing?.Cancel();
            _host.ShortcutPaused = false;
            // Typed and not tried. One that was tried and not heard is not kept.
            if (_typed) SavePhrase(Phrase.Text.Trim(), []);
        };
    }

    public void TellVersion()
    {
        if (_host.NewVersion is not { } newer) return;
        NewVersion.Text = $"Windfall {newer} is here";
        NewerNote.Text = _host.Config.KeepUpToDate ? "It takes a few seconds, and is done by itself while you are away." : "It takes a few seconds.";
        Newer.Visibility = Visibility.Visible;
    }

    private void OnUpdate(object sender, RoutedEventArgs e) => _host.Update();

    /// <summary>Those that are here, and after them those that could be.</summary>
    /// <returns>Whether there is one to use.</returns>
    private bool ShowAssistants()
    {
        var config = _host.Config;
        var found = _host.Assistants;
        var isOwn = !string.IsNullOrWhiteSpace(config.AssistantCommand);
        var coming = _host.Connecting?.What.Id;
        // One that has been taken off the computer, or that nobody is signed in to, is shown as what it is, so that another can be chosen.
        var gone = coming is null && config.Assistant is { Length: > 0 } chosen && found.All(a => !a.Id.Equals(chosen, StringComparison.OrdinalIgnoreCase)) ? chosen : null;
        _assistants = isOwn ? [new(null, "My own")]
            : ToChoose(found, gone, gone is not null && config.NotSignedIn.Contains(gone, StringComparer.OrdinalIgnoreCase), coming);
        var ready = _ready;
        _ready = false;
        var shown = new ListCollectionView(_assistants);
        shown.GroupDescriptions!.Add(new PropertyGroupDescription(nameof(Offered.Where)));
        Who.ItemsSource = shown;
        Who.SelectedIndex = Math.Max(0, Array.FindIndex(_assistants, a => coming is null ? a.ToConnect is null && a.Id is not null && a.Id.Equals(config.Assistant, StringComparison.OrdinalIgnoreCase) : a.Id == coming));
        _ready = ready;
        // Nothing to choose between is nothing to ask about.
        if (_assistants.Length == 1) (Who.Visibility, OnlyOne.Visibility, OnlyOne.Text) = (Visibility.Collapsed, Visibility.Visible, _assistants[0].Name);
        var any = found.Count > 0 || isOwn;
        WhoNote.Text = any ? SignedIn : "The AI you already have does the thinking. Everyday things work without one.";
        ModelRow.Visibility = any ? Visibility.Visible : Visibility.Collapsed;
        ShowModels(null);
        return any;
    }

    /// <summary>One line of the list.</summary>
    /// <param name="Where">What stands above those that belong together. Nothing, for one that belongs to neither.</param>
    internal sealed record Offered(string? Id, string Name, Connectable? ToConnect = null, string Where = "") { public override string ToString() => Name; }

    /// <param name="gone">The one that was chosen, when it cannot be used.</param>
    /// <param name="coming">The one that is being connected.</param>
    internal static Offered[] ToChoose(IReadOnlyList<Assistant> found, string? gone, bool isSignedOut, string? coming) =>
    [
        .. gone is null ? [] : new[] { new Offered(gone, $"{AssistantCatalog.NameOf(gone)} ({(isSignedOut ? "not signed in" : "not found")})") },
        .. found.Count == 0 && gone is null ? new[] { new Offered(null, "Choose yours") } : [],
        .. found.Select(a => new Offered(a.Id, a.Name, null, "On this computer")),
        .. Connector.Besides(found).Select(c => new Offered(c.Id, c.Id == coming ? c.Name : $"{c.Name}…", c, "Available to connect"))
    ];

    /// <summary>For somebody who has just asked for something that takes one.</summary>
    public void OfferAssistants() => Dispatcher.BeginInvoke(() => Who.IsDropDownOpen = Who.IsEnabled, System.Windows.Threading.DispatcherPriority.ContextIdle);

    /// <summary>While one is being connected there is nothing to choose.</summary>
    public void TellConnecting()
    {
        if (_host.Connecting is not { Text: var text }) return;
        if (Who.IsEnabled) ShowAssistants();
        ++_fetch;
        Who.IsEnabled = false;
        // It holds the models of the one before.
        ModelRow.Visibility = Visibility.Collapsed;
        WhoNote.Text = text;
    }

    /// <param name="wrong">Why it was not, or null.</param>
    public void TellConnected(string? wrong)
    {
        Who.IsEnabled = true;
        var any = ShowAssistants();
        if (any) FetchModels(wrong);
        if (wrong is not null) WhoNote.Text = wrong;
    }

    private void OnPhraseTyped(object sender, TextChangedEventArgs e)
    {
        if (!_ready) return;
        _typed = true;
        Note(WakePhrase.Problem(Phrase.Text));
        Try.IsEnabled = WakePhrase.Problem(Phrase.Text) is null;
    }

    /// <summary>The phrase is tried before it is trusted: how the speech engine spells it is remembered along with it.</summary>
    private async void OnTry(object sender, RoutedEventArgs e)
    {
        if (_hearing is { } running) { running.Cancel(); return; }
        using var hearing = _hearing = new CancellationTokenSource(TimeSpan.FromSeconds(25));
        var phrase = Phrase.Text.Trim();
        _typed = false;
        var heard = new List<string>();
        Try.Content = "Cancel";
        try
        {
            while (heard.Count < 2)
            {
                Note(heard.Count == 0 ? $"Say “{phrase}” now." : "Good. Once more.");
                if (await _host.HearOnceAsync(hearing.Token) is not { } said || hearing.IsCancellationRequested) break;
                // "Hey Nova" heard as "Hey Norway" is the same phrase to this person's microphone. "What time is it" is not.
                if (new WakePhrase(phrase).TryStrip(said, out var rest) ? rest.Length == 0 : SoundsRelated(phrase, said)) heard.Add(said);
                else Note($"Heard “{said.Trim()}”. Try again.");
                if (heard.Count == 0) await Task.Delay(1200, hearing.Token);
            }
        }
        catch (OperationCanceledException) { /* Closed, cancelled, or nobody said anything. */ }
        finally { _hearing = null; }

        Try.Content = "Test";
        if (heard.Count < 2) { Note($"Not heard, so “{_host.Config.WakePhrase}” still wakes Windfall."); return; }
        SavePhrase(phrase, [.. heard.Where(h => !new WakePhrase(phrase).TryStrip(h, out _)).Distinct()]);
        Note($"From now on, say “{phrase}”.");
    }

    private void Note(string? text)
    {
        PhraseNote.Text = text ?? "";
        PhraseNote.Visibility = text is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private static bool SoundsRelated(string phrase, string said)
    {
        var (a, b) = (Letters.Fold(Letters.Plain(phrase)).Replace(" ", ""), Letters.Fold(Letters.Plain(said)).Replace(" ", ""));
        return b.Length >= 4 && WakePhrase.Problem(said) is null && Letters.Distance(a, b, a.Length) <= Math.Max(2, a.Length / 2);
    }

    private void SavePhrase(string phrase, string[] heardAs)
    {
        if (WakePhrase.Problem(phrase) is null)
            _host.Change(c => c with { WakePhrase = phrase, WakeHeardAs = heardAs }, nameof(WindfallConfig.WakePhrase), nameof(WindfallConfig.WakeHeardAs));
    }

    private void OnWakes(object sender, RoutedEventArgs e) =>
        _host.Change(c => c with { EnableWakeWord = Wakes.IsChecked == true }, nameof(WindfallConfig.EnableWakeWord));

    private void OnKeys(object sender, RoutedEventArgs e)
    {
        if (_choosingKeys) { StopChoosing(); return; }
        _choosingKeys = true;
        _host.ShortcutPaused = true;
        Keys.Content = "Cancel";
        _keysNote ??= KeysNote.Text;
        KeysNote.Text = "Press the keys you want.";
        Caps.Children.Clear();
        Keys.Focus();
    }

    private void OnKeyChosen(object sender, KeyEventArgs e)
    {
        if (!_choosingKeys) return;
        e.Handled = true;
        var key = e.Key == Key.System ? e.SystemKey : e.Key;
        if (key is Key.LeftCtrl or Key.RightCtrl or Key.LeftAlt or Key.RightAlt or Key.LeftShift or Key.RightShift or Key.LWin or Key.RWin) return;
        if (key == Key.Escape) { StopChoosing(); return; }

        var modifiers = Keyboard.Modifiers;
        var name = key is >= Key.D0 and <= Key.D9 ? ((int)key - (int)Key.D0).ToString() : key.ToString();
        var chosen = Shortcut.Parse(string.Join('+', new[]
        {
            modifiers.HasFlag(ModifierKeys.Control) ? "Ctrl" : null, modifiers.HasFlag(ModifierKeys.Alt) ? "Alt" : null, modifiers.HasFlag(ModifierKeys.Shift) ? "Shift" : null,
            Keyboard.IsKeyDown(Key.LWin) || Keyboard.IsKeyDown(Key.RWin) ? "Win" : null, name
        }.Where(p => p is not null)));
        if (chosen is null) { KeysNote.Text = "Add Ctrl, Alt or the Windows key, or use a key such as F9."; return; }
        if (chosen.ToString() != _host.Config.Hotkey && chosen.IsTaken()) { KeysNote.Text = $"{Spaced(chosen)} belongs to another program. Try other keys."; return; }

        _host.Change(c => c with { Hotkey = chosen.ToString() }, nameof(WindfallConfig.Hotkey));
        StopChoosing();
    }

    private void OnKeysLeft(object sender, KeyboardFocusChangedEventArgs e) => StopChoosing();

    private void StopChoosing()
    {
        if (!_choosingKeys) return;
        _choosingKeys = false;
        _host.ShortcutPaused = false;
        Keys.Content = "Change";
        KeysNote.Text = _keysNote;
        ShowKeys();
    }

    private static string Spaced(Shortcut keys) => keys.ToString().Replace("+", " + ");

    /// <summary>Drawn as the keys on the keyboard.</summary>
    private void ShowKeys()
    {
        Caps.Children.Clear();
        foreach (var key in (Shortcut.Parse(_host.Config.Hotkey) ?? Shortcut.Default).ToString().Split('+'))
        {
            var cap = new Border { CornerRadius = new CornerRadius(5), BorderThickness = new Thickness(1, 1, 1, 2), Padding = new Thickness(8, 2, 8, 3), Margin = new Thickness(4, 0, 0, 0), Child = new TextBlock { Text = key, FontSize = 12 } };
            cap.SetResourceReference(Border.BorderBrushProperty, "Firm");
            cap.SetResourceReference(Border.BackgroundProperty, "Wash");
            Caps.Children.Add(cap);
        }
    }

    /// <summary>The wheel of the mouse moves the page. Over a list that is closed it would change what has been chosen there, such as what Windfall asks about, and nobody would notice.</summary>
    private void OnWheel(object sender, MouseWheelEventArgs e)
    {
        var at = e.OriginalSource as DependencyObject;
        while (at is not (null or ComboBox)) at = at is Visual ? VisualTreeHelper.GetParent(at) : LogicalTreeHelper.GetParent(at);
        if (at is not ComboBox { IsDropDownOpen: false }) return;
        e.Handled = true;
        var page = (ScrollViewer)sender;
        page.ScrollToVerticalOffset(page.VerticalOffset - e.Delta / 2.0);
    }

    private bool _isChoosing;

    private void OnWhoOpened(object? sender, EventArgs e) => _isChoosing = true;

    // With the Enter key the list closes first, and is chosen from right after that. The next key comes later.
    private void OnWhoClosed(object? sender, EventArgs e) => Dispatcher.BeginInvoke(() => _isChoosing = Who.IsDropDownOpen);

    private void OnWho(object sender, SelectionChangedEventArgs e)
    {
        if (!_ready || Who.SelectedItem is not Offered chosen) return;
        if (chosen.ToConnect is { } what)
        {
            // An arrow key goes to the next one in a closed list too, and that is nobody asking for a program to be fetched.
            if (_isChoosing) { Dispatcher.BeginInvoke(() => _host.Connect(what)); return; }
            _ready = false;
            Who.SelectedItem = e.RemovedItems.Count > 0 ? e.RemovedItems[0] : _assistants[0];
            _ready = true;
            return;
        }
        if (chosen.Id is null) return;
        // One assistant's models are not another's.
        _host.Change(c => c with { Assistant = chosen.Id, AssistantModel = null }, nameof(WindfallConfig.Assistant), nameof(WindfallConfig.AssistantModel));
        ShowModels(null);
        WhoNote.Text = SignedIn;
        FetchModels();
    }

    private const string SignedIn = "Uses the account you are signed in with.";

    /// <param name="wrong">What the user has just been told, and should have time to read.</param>
    private async void FetchModels(string? wrong = null)
    {
        var mine = ++_fetch;
        IReadOnlyList<AssistantModel> models = [];
        try { models = await _host.ModelsAsync(); }
        catch (Exception ex) when (ex is not OutOfMemoryException) { /* "Automatic" works without knowing them. */ }
        if (!IsLoaded || mine != _fetch) return;
        ShowModels(models);
        IReadOnlyList<PlanLimit> plan = [];
        try { plan = await _host.PlanAsync(); }
        catch (Exception ex) when (ex is not OutOfMemoryException) { /* It is good to know, and nothing depends on it. */ }
        if (IsLoaded && mine == _fetch && plan.Count > 0 && wrong is null) WhoNote.Text = $"{SignedIn} Used of it: {string.Join(", ", plan.Select(l => $"{char.ToLower(l.Name[0])}{l.Name[1..]} {l.Percent:0} %"))}.";
    }

    /// <param name="models">Null while they are being fetched.</param>
    private void ShowModels(IReadOnlyList<AssistantModel>? models)
    {
        ModelNote.Text = models is null ? "Looking up what there is to choose from…" : "Automatic chooses for you: less thought for small things, more for big jobs.";
        models ??= [];
        var chosen = _host.Config.AssistantModel;
        var ready = _ready;
        _ready = false;
        _models = [(null, "Automatic"), .. models.Select(m => ((string?)m.Id, m.Name))];
        if (chosen is not null && models.All(m => m.Id != chosen)) _models = [.. _models, (chosen, chosen)];
        Model.ItemsSource = _models.Select(m => m.Name).ToArray();
        Model.SelectedIndex = Math.Max(0, Array.FindIndex(_models, m => m.Id == chosen));
        _ready = ready;
    }

    private void OnModel(object sender, SelectionChangedEventArgs e)
    {
        if (_ready && Model.SelectedIndex >= 0) _host.Change(c => c with { AssistantModel = _models[Model.SelectedIndex].Id }, nameof(WindfallConfig.AssistantModel));
    }

    private void OnQuiet(object sender, SelectionChangedEventArgs e)
    {
        if (_ready) _host.Change(c => c with { EndSessionAfterSeconds = Silences[Quiet.SelectedIndex].Seconds }, nameof(WindfallConfig.EndSessionAfterSeconds));
    }

    private void OnSpeech(object sender, SelectionChangedEventArgs e)
    {
        if (!_ready) return;
        TellSpeech();
        _host.Change(c => c with { SpeechLanguages = Languages[Speech.SelectedIndex].Which }, nameof(WindfallConfig.SpeechLanguages));
    }

    /// <param name="fetched">How much of it has arrived, from 0 to 1, while it is on its way.</param>
    public void TellSpeech(double? fetched = null)
    {
        var chosen = Languages[Speech.SelectedIndex].Which;
        var what = chosen switch
        {
            SpokenLanguages.English => "Small and quick, and hears no other language.",
            SpokenLanguages.Swedish => "The one that hears Swedish best. It hears which one you speak.",
            _ => "European languages. It hears which one you speak."
        };
        SpeechNote.Text = fetched is { } share ? $"{what} Fetching it, {share:P0}." : _host.SpeechToFetch(chosen) is > 0 and var size ? $"{what} Fetches {size} MB once." : what;
    }

    private void OnSafety(object sender, SelectionChangedEventArgs e)
    {
        if (!_ready) return;
        SafetyNote.Text = Safeties[Safety.SelectedIndex].Why;
        _host.Change(c => c with { DefaultSafetyMode = Safeties[Safety.SelectedIndex].Mode }, nameof(WindfallConfig.DefaultSafetyMode));
    }

    public void TellAloud()
    {
        Aloud.IsChecked = _host.Config.EnableLocalTts;
        const string What = "In a natural voice, in the language they are in.";
        AloudNote.Text = _host.VoiceCame is { } share ? $"{What} Fetching it, {share:P0}." : _host.VoiceToFetch is > 0 and var size ? $"{What} Fetches {size} MB once." : What;
    }

    private void OnAloud(object sender, RoutedEventArgs e) =>
        _host.Change(c => c with { EnableLocalTts = Aloud.IsChecked == true }, nameof(WindfallConfig.EnableLocalTts));

    private void OnStays(object sender, RoutedEventArgs e) =>
        _host.Change(c => c with { KeepLeafOnScreen = Stays.IsChecked == true }, nameof(WindfallConfig.KeepLeafOnScreen));

    private void OnTells(object sender, RoutedEventArgs e) =>
        // Whoever has the switch before them has read what it is about.
        _host.Change(c => c with { TellAboutComputer = Tells.IsChecked == true, KnowsWhatGoesAlong = true }, nameof(WindfallConfig.TellAboutComputer), nameof(WindfallConfig.KnowsWhatGoesAlong));

    private void OnUpdates(object sender, RoutedEventArgs e) =>
        _host.Change(c => c with { KeepUpToDate = Updates.IsChecked == true }, nameof(WindfallConfig.KeepUpToDate));

    private void OnStarts(object sender, RoutedEventArgs e)
    {
        _host.StartsWithWindows = Starts.IsChecked == true;
        // Shown as it became, which an administrator can have decided.
        Starts.IsChecked = _host.StartsWithWindows;
    }

    private void OnMore(object sender, RoutedEventArgs e)
    {
        Rest.Visibility = More.IsChecked == true ? Visibility.Visible : Visibility.Collapsed;
        UpdateLayout();
        // It grows downwards, and a small screen ends.
        var screen = SystemParameters.WorkArea;
        if (Top + ActualHeight > screen.Bottom) Top = Math.Max(screen.Top, screen.Bottom - ActualHeight);
    }

    private void OnActivity(object sender, RoutedEventArgs e) => _host.ShowActivity();

    private void OnProblem(object sender, RoutedEventArgs e) => _host.ReportProblem();

    private void OnRoutines(object sender, RoutedEventArgs e) => _host.ShowRoutines();

    private void OnMemory(object sender, RoutedEventArgs e) => _host.ShowMemory();

    private void OnApps(object sender, RoutedEventArgs e) => _host.ShowApps();

    private async void OnBrowser(object sender, RoutedEventArgs e)
    {
        Browser.IsEnabled = false;
        try
        {
            await _host.ShowBrowserAsync();
            ShowSignIns();
        }
        catch (Exception ex) when (ex is System.IO.IOException or System.ComponentModel.Win32Exception) { BrowserNote.Text = ex.Message; }
        finally { Browser.IsEnabled = true; }
    }

    private async void OnClearBrowser(object sender, RoutedEventArgs e)
    {
        SignOut.IsEnabled = false;
        try
        {
            await _host.ClearBrowserAsync();
            ShowSignIns();
        }
        catch (Exception ex) when (ex is System.IO.IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception) { SignInsNote.Text = ex.Message; }
        finally { SignOut.IsEnabled = true; }
    }

    private void ShowSignIns()
    {
        var sites = _host.BrowserSignIns;
        SignInsRow.Visibility = sites is null ? Visibility.Collapsed : Visibility.Visible;
        SignOut.Content = sites?.Count == 1 ? "Sign out" : "Sign out of all";
        SignInsNote.Inlines.Clear();
        if (sites is null or []) { SignInsNote.Inlines.Add("You may be signed in to sites there"); return; }
        SignInsNote.Inlines.Add("Signed in to ");
        var named = sites.Take(3).ToArray();
        for (var i = 0; i < named.Length; i++)
        {
            if (i > 0) SignInsNote.Inlines.Add(i == sites.Count - 1 ? " and " : ", ");
            var site = new System.Windows.Documents.Run(named[i]) { FontWeight = FontWeights.SemiBold };
            site.SetResourceReference(System.Windows.Documents.TextElement.ForegroundProperty, "Ink");
            SignInsNote.Inlines.Add(site);
        }
        if (sites.Count > 3) SignInsNote.Inlines.Add($" and {sites.Count - 3} more");
    }
}

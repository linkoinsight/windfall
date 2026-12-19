using System.Diagnostics;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using Windfall.Core.Languages;
using Windfall.Core.Models;
using Windfall.Core.Safety;
using Windfall.Native.Hooks;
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
}

public partial class SettingsWindow : Window
{
    private static readonly (int Seconds, string Text)[] Silences = [(15, "15 seconds"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes"), (0, "Never")];

    private static readonly (SafetyMode Mode, string Text, string Why)[] Safeties =
    [
        (SafetyMode.TieredLive, "Before risky steps", "Asks before it sends, pays, deletes, installs or runs something."),
        (SafetyMode.FullLive, "Only the serious ones", "Asks only before what costs money or cannot be undone."),
        (SafetyMode.DryRun, "Do nothing, just tell", "Says what it would do, and does nothing.")
    ];

    private static readonly (BrainGear Gear, string Text)[] Gears = [(BrainGear.Auto, "Automatic"), (BrainGear.Lite, "Quick"), (BrainGear.Pro, "Thorough")];

    private const string Hint = "Press “Say it” to try it out.";

    private readonly ISettingsHost _host;
    private readonly bool _ready;
    private CancellationTokenSource? _hearing;
    private bool _choosingKeys, _typed;

    public SettingsWindow(ISettingsHost host)
    {
        _host = host;
        InitializeComponent();
        Look.Dress(this);

        var config = host.Config;
        Phrase.Text = config.WakePhrase;
        Wakes.IsChecked = config.EnableWakeWord;
        Keys.Content = Spaced(Shortcut.Parse(config.Hotkey) ?? Shortcut.Default);
        Quiet.ItemsSource = Silences.Select(s => s.Text).ToArray();
        Quiet.SelectedIndex = Math.Max(0, Array.FindIndex(Silences, s => s.Seconds == config.EndSessionAfterSeconds));
        Safety.ItemsSource = Safeties.Select(s => s.Text).ToArray();
        Safety.SelectedIndex = Math.Max(0, Array.FindIndex(Safeties, s => s.Mode == config.DefaultSafetyMode));
        SafetyNote.Text = Safeties[Safety.SelectedIndex].Why;
        Thinking.ItemsSource = Gears.Select(g => g.Text).ToArray();
        Thinking.SelectedIndex = Math.Max(0, Array.FindIndex(Gears, g => g.Gear == config.DefaultBrainGear));
        Aloud.IsChecked = config.EnableLocalTts;
        Stays.IsChecked = config.KeepLeafOnScreen;
        PhraseNote.Text = Hint;
        _ready = true;

        Closed += (_, _) =>
        {
            _hearing?.Cancel();
            _host.ShortcutPaused = false;
            // Typed and not tried. One that was tried and not heard is not kept.
            if (_typed) SavePhrase(Phrase.Text.Trim(), []);
        };
    }

    private void OnPhraseTyped(object sender, TextChangedEventArgs e)
    {
        if (!_ready) return;
        _typed = true;
        PhraseNote.Text = WakePhrase.Problem(Phrase.Text) ?? Hint;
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
                PhraseNote.Text = heard.Count == 0 ? $"Say “{phrase}” now." : "Good. Once more.";
                if (await _host.HearOnceAsync(hearing.Token) is not { } said || hearing.IsCancellationRequested) break;
                // "Hey Nova" heard as "Hey Norway" is the same phrase to this person's microphone. "What time is it" is not.
                if (new WakePhrase(phrase).TryStrip(said, out var rest) ? rest.Length == 0 : SoundsRelated(phrase, said)) heard.Add(said);
                else PhraseNote.Text = $"Heard “{said.Trim()}”. Try again.";
                if (heard.Count == 0) await Task.Delay(1200, hearing.Token);
            }
        }
        catch (OperationCanceledException) { /* Closed, cancelled, or nobody said anything. */ }
        finally { _hearing = null; }

        Try.Content = "Say it";
        if (heard.Count < 2) { PhraseNote.Text = "Not changed. Press “Say it” to try again."; return; }
        SavePhrase(phrase, [.. heard.Where(h => !new WakePhrase(phrase).TryStrip(h, out _)).Distinct()]);
        PhraseNote.Text = $"From now on, say “{phrase}”.";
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
        _choosingKeys = true;
        _host.ShortcutPaused = true;
        Keys.Content = "Press the keys…";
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
        KeysNote.Text = "Starts and ends listening from anywhere.";
        StopChoosing();
    }

    private void OnKeysLeft(object sender, KeyboardFocusChangedEventArgs e) => StopChoosing();

    private void StopChoosing()
    {
        if (!_choosingKeys) return;
        _choosingKeys = false;
        _host.ShortcutPaused = false;
        Keys.Content = Spaced(Shortcut.Parse(_host.Config.Hotkey) ?? Shortcut.Default);
    }

    private static string Spaced(Shortcut keys) => keys.ToString().Replace("+", " + ");

    private void OnQuiet(object sender, SelectionChangedEventArgs e)
    {
        if (_ready) _host.Change(c => c with { EndSessionAfterSeconds = Silences[Quiet.SelectedIndex].Seconds }, nameof(WindfallConfig.EndSessionAfterSeconds));
    }

    private void OnSafety(object sender, SelectionChangedEventArgs e)
    {
        if (!_ready) return;
        SafetyNote.Text = Safeties[Safety.SelectedIndex].Why;
        _host.Change(c => c with { DefaultSafetyMode = Safeties[Safety.SelectedIndex].Mode }, nameof(WindfallConfig.DefaultSafetyMode));
    }

    private void OnThinking(object sender, SelectionChangedEventArgs e)
    {
        if (_ready) _host.Change(c => c with { DefaultBrainGear = Gears[Thinking.SelectedIndex].Gear }, nameof(WindfallConfig.DefaultBrainGear));
    }

    private void OnAloud(object sender, RoutedEventArgs e) =>
        _host.Change(c => c with { EnableLocalTts = Aloud.IsChecked == true }, nameof(WindfallConfig.EnableLocalTts));

    private void OnStays(object sender, RoutedEventArgs e) =>
        _host.Change(c => c with { KeepLeafOnScreen = Stays.IsChecked == true }, nameof(WindfallConfig.KeepLeafOnScreen));

    private void OnFolder(object sender, RoutedEventArgs e) =>
        Process.Start(new ProcessStartInfo { FileName = WindfallPaths.DataDir, UseShellExecute = true });
}

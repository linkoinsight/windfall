using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Threading;
using Windfall.Core.Assistants;
using Windfall.Core.Languages;
using Windfall.Core.Safety;
using Windfall.Daemon.UI;
using Xunit;

namespace Windfall.Tests;

// It opens windows, and one that opens at the same moment takes the keys from the tests that type.
[Collection("RealWindow")]
public sealed class SettingsWindowTests
{
    /// <summary>The rest of Windfall, as far as the window needs it.</summary>
    public class Host : DispatchProxy
    {
        public List<string> Connected { get; } = [];
        public WindfallConfig Config { get; set; } = new() { Assistant = "claude" };

        protected override object? Invoke(MethodInfo? asked, object?[]? given)
        {
            switch (asked!.Name)
            {
                case "get_Config": return Config;
                case "get_Assistants": return new Assistant[] { new("claude", "Claude Code", "npx", []), new("opencode", "OpenCode", "opencode", []) };
                case "Hears": return SpokenLanguages.English;
                case "Change": Config = ((Func<WindfallConfig, WindfallConfig>)given![0]!)(Config); return null;
                case "Connect": Connected.Add(((Connectable)given![0]!).Id); return null;
                case "ModelsAsync": return Task.FromResult<IReadOnlyList<AssistantModel>>([]);
                case "PlanAsync": return Task.FromResult<IReadOnlyList<PlanLimit>>([]);
            }
            var back = asked.ReturnType;
            return back == typeof(void) ? null : back == typeof(Task) ? Task.CompletedTask : back.IsValueType ? Activator.CreateInstance(back) : null;
        }
    }

    private static Task InWindow(Func<SettingsWindow, Host, Task> test)
    {
        var done = new TaskCompletionSource();
        var thread = new Thread(() =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherSynchronizationContext());
            Dispatcher.CurrentDispatcher.BeginInvoke(async () =>
            {
                SettingsWindow? window = null;
                try
                {
                    var host = DispatchProxy.Create<ISettingsHost, Host>();
                    window = new SettingsWindow(host) { WindowStartupLocation = WindowStartupLocation.Manual, Left = -5000, Top = 0, ShowActivated = false, ShowInTaskbar = false };
                    window.Show();
                    await test(window, (Host)host);
                    done.SetResult();
                }
                catch (Exception ex) { done.SetException(ex); }
                finally { window?.Close(); Dispatcher.CurrentDispatcher.InvokeShutdown(); }
            });
            Dispatcher.Run();
        });
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        return done.Task;
    }

    private static Task Settled() => Dispatcher.CurrentDispatcher.InvokeAsync(() => { }, DispatcherPriority.ApplicationIdle).Task;

    [Fact]
    public Task OneThatHasToBeFetched_IsFetchedOnlyWhenItIsChosenInTheOpenList() => InWindow(async (window, host) =>
    {
        var who = (ComboBox)window.FindName("Who");
        var codex = who.Items.Cast<SettingsWindow.Offered>().Single(o => o.Id == "codex");
        Assert.Equal(["On this computer", "Available to connect"], who.Items.Groups.Cast<System.Windows.Data.CollectionViewGroup>().Select(g => g.Name));

        // As an arrow key does it.
        who.SelectedItem = codex;
        await Settled();
        Assert.Empty(host.Connected);
        Assert.Equal("Claude Code", who.SelectedItem.ToString());

        // As the Enter key does it: the list closes first.
        who.IsDropDownOpen = true;
        await Settled();
        who.IsDropDownOpen = false;
        who.SelectedItem = codex;
        await Settled();
        Assert.Equal(["codex"], host.Connected);
        Assert.Equal("claude", host.Config.Assistant);
    });

    [Fact]
    public Task ALetterInTheOpenList_GoesToTheNextOne_AndFetchesNothing() => InWindow(async (window, host) =>
    {
        var who = (ComboBox)window.FindName("Who");
        who.IsDropDownOpen = true;
        await Settled();
        var letter = new TextCompositionEventArgs(Keyboard.PrimaryDevice, new TextComposition(InputManager.Current, who, "g")) { RoutedEvent = UIElement.TextInputEvent };
        who.RaiseEvent(letter);
        await Settled();
        Assert.True(letter.Handled);
        Assert.Equal(("Claude Code", 0), (who.SelectedItem.ToString(), host.Connected.Count));
        var next = who.Items.Cast<SettingsWindow.Offered>().First(o => o.Name.StartsWith('G'));
        Assert.True(((ComboBoxItem)who.ItemContainerGenerator.ContainerFromItem(next)).IsHighlighted);
        who.IsDropDownOpen = false;
        await Settled();
        Assert.Empty(host.Connected);
    });

    [Fact]
    public Task AnotherThatIsHere_IsUsedAtOnce() => InWindow(async (window, host) =>
    {
        var who = (ComboBox)window.FindName("Who");
        who.SelectedItem = who.Items.Cast<SettingsWindow.Offered>().Single(o => o.Id == "opencode");
        await Settled();
        Assert.Equal(("opencode", 0), (host.Config.Assistant, host.Connected.Count));
    });

    [Theory]
    [InlineData("Who")]
    [InlineData("Safety")]
    public Task TheWheel_ChangesNothingInAListThatIsClosed(string name) => InWindow(async (window, host) =>
    {
        var list = (ComboBox)window.FindName(name);
        var (before, config) = (list.SelectedItem, host.Config);
        list.Focus();
        var wheel = new MouseWheelEventArgs(InputManager.Current.PrimaryMouseDevice, 0, -120) { RoutedEvent = UIElement.PreviewMouseWheelEvent };
        list.RaiseEvent(wheel);
        await Settled();
        Assert.True(wheel.Handled);
        Assert.Equal((before, config), (list.SelectedItem, host.Config));
    });
}

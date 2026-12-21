using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Windfall.Core.Formatting;
using Windfall.Core.Ipc;
using Windfall.Core.Memory;
using Windfall.Core.Models;
using Xunit;

namespace Windfall.Tests;

/// <summary>What Windfall answers an assistant goes between two programs as text. These are the answers about windows, sent and read as they are.</summary>
public sealed class WhatIsSentTests
{
    private static readonly WindowInfo Chrome = new(5, "Booli - Google Chrome", "chrome", 42, new ScreenRect(0, 0, 1920, 1128), true, false, false, false);

    private static T Sent<T>(T answer) =>
        IpcSerializer.FromNode<T>(IpcSerializer.Deserialize<IpcResponse>(IpcSerializer.Serialize(new IpcResponse("1", true, IpcSerializer.ToNode(answer))))!.Result)!;

    [Fact]
    public void TheWindows_AndWhatIsInThem_ArriveAsTheyWere()
    {
        var link = new UiElementNode(7, "Hyperlink", "Sparade sökningar", null, "https://www.booli.se/sparade/sokningar", new ScreenRect(1321, 160, 230, 37), true, true, false, false, 6, null, UiaCapabilities.Invoke);
        var seen = new UiTreeSnapshot(3, DateTimeOffset.UtcNow, Chrome, [link], 166, false);

        Assert.Equal([Chrome], Sent<IReadOnlyList<WindowInfo>>([Chrome]));
        Assert.Equal(link, Assert.Single(Sent(seen).Elements));
        Assert.Contains("Sparade sökningar", UiTreeFormatter.ToCompactText(Sent(seen)));
        Assert.Equal(Chrome, Sent(new WorldSnapshot(DateTimeOffset.UtcNow, Chrome, [Chrome], seen, null, [])).ActiveUiTree!.TargetWindow);
        Assert.Equal(Chrome, Sent(new ScreenshotResult(false, "AAAA", "image/jpeg", 10, 10, new ScreenRect(0, 0, 10, 10), 1, 1, "ab", 0, 0, Chrome)).TargetWindow);
        Assert.Contains("Booli", Chrome.ToString());

        // ActionBatchResult omits "appeared" when null and preserves it intact when populated.
        var plain = new ActionBatchResult(true, false, false, false, false, 12, "Done", []);
        Assert.DoesNotContain("appeared", IpcSerializer.Serialize(plain));
        Assert.Null(Sent(plain).Appeared);

        var appearedText = UiTreeFormatter.FormatAppearedControls(Chrome, [link]);
        var withAppeared = plain with { Appeared = appearedText };
        Assert.Equal(appearedText, Sent(withAppeared).Appeared);
        Assert.Contains("[7] Hyperlink \"Sparade sökningar\"", appearedText);

        var many = Enumerable.Range(1, 50).Select(i => link with { Id = i, Name = $"Item {i}" }).ToList();
        var capped = UiTreeFormatter.FormatAppearedWindow(seen with { Elements = many }, maxElements: 10);
        Assert.StartsWith("New window: \"Booli - Google Chrome\"", capped);
        Assert.Contains("+40 more controls", capped);

        var secret = link with { Id = 99, ControlType = "Edit", Name = "Password", Value = "hunter2", IsPassword = true };
        var secretText = UiTreeFormatter.FormatAppearedControls(Chrome, [secret]);
        Assert.DoesNotContain("hunter2", secretText);
        Assert.Contains("[REDACTED_PASSWORD]", secretText);
    }

    [Fact]
    public void NothingThatIsSent_HoldsItself()
    {
        var options = new JsonSerializerOptions(IpcSerializer.Options) { TypeInfoResolver = new DefaultJsonTypeInfoResolver() };
        var kinds = typeof(WindowInfo).Assembly.GetExportedTypes().Where(t => t.Namespace == typeof(WindowInfo).Namespace && !t.IsEnum && !t.IsAbstract).Append(typeof(MemoryFact)).ToArray();
        Assert.Contains(typeof(UiTreeSnapshot), kinds);
        Assert.All(kinds, kind => Follow(kind, []));

        void Follow(Type type, Type[] above)
        {
            type = Nullable.GetUnderlyingType(type) ?? type;
            Assert.False(above.Contains(type), $"{string.Join(" > ", above.Select(t => t.Name))} > {type.Name} never ends.");
            var about = options.GetTypeInfo(type);
            if (about.Kind is JsonTypeInfoKind.Enumerable or JsonTypeInfoKind.Dictionary) Follow(about.ElementType!, [.. above, type]);
            foreach (var property in about.Properties.Where(p => p.Get is not null)) Follow(property.PropertyType, [.. above, type]);
        }
    }
}

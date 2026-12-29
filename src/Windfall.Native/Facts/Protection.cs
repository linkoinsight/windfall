using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using Microsoft.Win32;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>What protects the computer, as Windows Security sees it. Windows Server has no such thing.</summary>
internal static class Protection
{
    private const uint Firewall = 1, Antivirus = 4;

    public static string? Now()
    {
        if (Health(Antivirus) is not { } antivirus) return null;
        var programs = ComputerFacts.Try(Programs);
        using var defender = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows Defender\Signature Updates");
        // Beside another one that is on, Defender rests, and how old it is says nothing.
        var definitions = programs is not null && Regex.IsMatch(programs, @"\bDefender[^,]* is on") && defender?.GetValue("SignaturesLastUpdated") is byte[] { Length: 8 } time
            ? $" (Defender's definitions are from {DateTime.FromFileTime(BitConverter.ToInt64(time)).ToString("yyyy-MM-dd", CultureInfo.InvariantCulture)})" : "";
        return $"Protection: antivirus {antivirus}{(programs is null ? "" : $": {programs}")}{definitions}. Firewall {Health(Firewall) ?? "unknown"}";
    }

    private static string? Health(uint what) => WscGetSecurityProviderHealth(what, out var health) != 0 ? null : health switch { 0 => "good", 1 => "not watched by Windows", 2 => "NOT good", 3 => "paused", _ => null };

    private static string? Programs()
    {
        var list = (IProductList)new ProductList();
        list.Initialize(Antivirus);
        var programs = new List<string>();
        for (uint i = 0; i < list.Count; i++)
        {
            var one = list.Item(i);
            programs.Add($"{Named(one.Name)} is {one.State switch { 0 => "on", 1 => "off", 2 => "paused", _ => "expired" }}{(one.State == 0 ? one.Signatures == 1 ? " and up to date" : " and OUT OF DATE" : "")}");
        }
        return string.Join(", ", programs);
    }

    [DllImport("wscapi.dll")]
    private static extern int WscGetSecurityProviderHealth(uint providers, out int health);

    [ComImport, Guid("17072F7B-9ABE-4A74-A261-1EB76B55107A")]
    private class ProductList;

    [ComImport, Guid("722A338C-6E8E-4E72-AC27-1417FB0C81C2"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
    private interface IProductList
    {
        void Initialize(uint provider);
        int Count { get; }
        IProduct Item(uint number);
    }

    [ComImport, Guid("8C38232E-3A45-4A27-92B0-1A16A975F669"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
    private interface IProduct
    {
        string Name { [return: MarshalAs(UnmanagedType.BStr)] get; }
        int State { get; }
        int Signatures { get; }
    }
}

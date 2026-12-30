using System.Collections.Concurrent;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>How the computer is connected, and the other devices it has met on the same network. Nothing is sent out to look for more of them.</summary>
internal static unsafe partial class Network
{
    /// <param name="Number">What Windows calls it for addresses of the older kind, or 0.</param>
    internal sealed record Way(NetworkInterfaceType Type, string Description, int Number, bool HasRouter, IPAddress? Own = null, IPAddress? Router = null)
    {
        public string Kind => Type switch { NetworkInterfaceType.Wireless80211 => "wireless", NetworkInterfaceType.Wwanpp or NetworkInterfaceType.Wwanpp2 => "mobile network", _ => "wired" };
    }

    private sealed record Device(IPAddress Address, byte[] Hardware)
    {
        public string Key => $"{Address} {Convert.ToHexString(Hardware)}";
    }

    // What a device is called, or null when nobody knew. It holds for a day, and only for that very device: on the next network somebody else's has its address.
    private static readonly ConcurrentDictionary<string, (string? Name, long At)> Names = new();
    private static int _isAsking;
    // Those that nobody knows can take seconds each. What there was no time for is asked about the next time.
    private const int AskingMs = 20_000;

    /// <param name="isOn">Whether the user still lets Windfall read this.</param>
    public static string Connection(Func<bool> isOn)
    {
        var (way, vpn) = Look();
        var devices = way is null ? null : Devices(way);
        AskForNames(devices ?? [], isOn);
        return $"{Line(way, vpn)}{(devices is null ? "" : $". Other devices seen on the network: {devices.Count}")}";
    }

    public static string Everything(Func<bool> isOn)
    {
        var (way, vpn) = Look();
        if (way is null) return Line(way, vpn);
        var devices = Devices(way);
        AskForNames(devices ?? [], isOn);
        var rows = new List<string>
        {
            $"{Line(way, vpn)}{(NetworkName() is { } name ? $". The network is called \"{name}\"" : "")}",
            $"This computer: {way.Own?.ToString() ?? "not known"}. The router: {way.Router?.ToString() ?? "not known"}",
            devices is null ? "Which other devices there are could not be read"
                : $"Other devices this computer has met lately, {devices.Count} in all. There can be more that it has not met. Names come a moment after a device is first seen, and many have none"
        };
        rows.AddRange((devices ?? []).Select(d =>
            $"{d.Address}{(Names.TryGetValue(d.Key, out var known) && known.Name is { } called ? $" \"{called}\"" : "")}, {((d.Hardware[0] & 2) != 0 ? "a private hardware address as phones make them up" : $"the maker's part of its hardware address: {string.Join(':', d.Hardware.Take(3).Select(b => b.ToString("X2")))}")}"));
        return string.Join('\n', rows);
    }

    private static string Line(Way? way, string? vpn) =>
        $"Connection: {way?.Kind ?? "none"}{(way is null || HasInternet() is not { } internet ? "" : internet ? ", the internet can be reached" : ", but the internet CANNOT be reached")}, {(vpn is null ? "no sign of a VPN (some leave none)" : $"a VPN or something like it is on (\"{Named(vpn, 60)}\")")}";

    [GeneratedRegex(@"VPN|\bTAP\b|WireGuard|Wintun|AnyConnect|PANGP|Fortinet", RegexOptions.IgnoreCase)]
    private static partial Regex Vpn();

    [GeneratedRegex("Virtual|Hyper-V|VMware", RegexOptions.IgnoreCase)]
    private static partial Regex MadeUp();

    private static (Way? Way, string? Vpn) Look()
    {
        // Which one Windows would take for an address on the internet. Nothing is sent to find that out.
        var first = GetBestInterface(0x08080808, out var best) == 0 ? best : -1;
        return Choose(NetworkInterface.GetAllNetworkInterfaces().Where(n => n.OperationalStatus == OperationalStatus.Up && n.NetworkInterfaceType != NetworkInterfaceType.Loopback).Select(one =>
        {
            var about = one.GetIPProperties();
            var routers = about.GatewayAddresses.Select(g => g.Address).ToArray();
            return new Way(one.NetworkInterfaceType, one.Description, one.Supports(NetworkInterfaceComponent.IPv4) ? about.GetIPv4Properties().Index : 0, routers.Length > 0,
                about.UnicastAddresses.Select(a => a.Address).FirstOrDefault(a => a.AddressFamily == AddressFamily.InterNetwork),
                routers.FirstOrDefault(a => a.AddressFamily == AddressFamily.InterNetwork && !a.Equals(IPAddress.Any)));
        }), first);
    }

    /// <returns>The way to the network they are in, and what a VPN on top of it is called.</returns>
    internal static (Way? Way, string? Vpn) Choose(IEnumerable<Way> all, int first)
    {
        // 53 is a connection that some program has made up, which is how the newer VPNs do it. Windows has tunnels of its own for the newer kind of addresses, and those are none unless everything goes through them.
        bool IsVpn(Way way) => Vpn().IsMatch(way.Description) || way.Type is NetworkInterfaceType.Ppp or (NetworkInterfaceType)53 || IsTunnel(way) && way.Number == first && first > 0;
        static bool IsTunnel(Way way) => way.Type == NetworkInterfaceType.Tunnel;
        var ways = all.ToArray();
        var way = ways.Where(w => w.HasRouter && !IsVpn(w) && !IsTunnel(w))
            // Behind a VPN it is not known which one is used. A real one comes before one that a program for virtual computers has made, and with both a wired and a wireless one Windows takes the wired one.
            .OrderByDescending(w => w.Number == first).ThenBy(w => MadeUp().IsMatch(w.Description)).ThenByDescending(w => w.Kind == "wired").FirstOrDefault();
        // Everything goes through one that leads to no router: whatever that is, it lies between them and the network.
        var between = way is null || first <= 0 || way.Number == first ? null : ways.FirstOrDefault(w => w.Number == first && !w.HasRouter);
        return (way, (ways.OrderByDescending(w => w.Number == first).FirstOrDefault(IsVpn) ?? between)?.Description);
    }

    /// <returns>Null when it cannot be known, which is something else than none.</returns>
    private static List<Device>? Devices(Way way)
    {
        var devices = new List<Device>();
        if (way.Number == 0 || GetIpNetTable2((ushort)AddressFamily.InterNetwork, out var table) != 0) return null;
        try
        {
            var rows = (Row*)((byte*)table + 8);
            for (var i = 0; i < *(int*)table; i++)
            {
                var row = rows + i;
                // Those that answered once. What is permanent is no device but a way to speak to all of them.
                if (row->Number != way.Number || row->State is < 2 or > 5 || row->HardwareLength != 6) continue;
                var device = new Device(new IPAddress(new ReadOnlySpan<byte>(row->Address + 4, 4)), new ReadOnlySpan<byte>(row->Hardware, 6).ToArray());
                if (!device.Address.Equals(way.Router) && device.Hardware.Any(b => b != 0) && (device.Hardware[0] & 1) == 0) devices.Add(device);
            }
        }
        finally { FreeMibTable(table); }
        return [.. devices.OrderBy(d => d.Address.GetAddressBytes()[^1])];
    }

    /// <summary>
    /// Asks the name server, most often the router, what they are called, one after the other on a thread of its own: Windows gives no way to end such a question, and many at once would take the threads the answer is waiting for.
    /// </summary>
    private static void AskForNames(List<Device> devices, Func<bool> isOn)
    {
        var unknown = devices.Where(d => IsAtHome(d.Address) && !(Names.TryGetValue(d.Key, out var known) && Environment.TickCount64 - known.At < TimeSpan.FromDays(1).TotalMilliseconds)).Take(40).ToArray();
        if (unknown.Length == 0 || Interlocked.Exchange(ref _isAsking, 1) == 1) return;
        new Thread(() =>
        {
            try
            {
                var begun = Environment.TickCount64;
                foreach (var device in unknown.TakeWhile(_ => isOn() && Environment.TickCount64 - begun < AskingMs))
                {
                    string? name = null;
                    try { name = Dns.GetHostEntry(device.Address).HostName is { Length: > 0 } came && came != device.Address.ToString() ? Named(came, 60) : null; }
                    catch (Exception ex) when (ex is SocketException or ArgumentException) { /* It has none. */ }
                    Names[device.Key] = (name, Environment.TickCount64);
                }
            }
            finally { Volatile.Write(ref _isAsking, 0); }
        }) { IsBackground = true, Name = "Windfall names" }.Start();
    }

    // Only about addresses that are used within a network. One outside is no device of theirs.
    private static bool IsAtHome(IPAddress address) => address.GetAddressBytes() is [10, ..] or [192, 168, ..] or [172, >= 16 and < 32, ..];

    // Windows' own list of networks. Unlike the functions for wireless ones, it does not ask the user for their location (learn.microsoft.com/windows/win32/nativewifi/wi-fi-access-location-changes).
    private static dynamic? List() => Type.GetTypeFromCLSID(new Guid("DCB00C01-570F-4A9B-8D69-199FDBA5723B")) is { } type ? Activator.CreateInstance(type) : null;

    private static bool? HasInternet()
    {
        try { return List()?.IsConnectedToInternet; }
        catch (Exception ex) when (ex is COMException or InvalidCastException or Microsoft.CSharp.RuntimeBinder.RuntimeBinderException) { return null; }
    }

    private static string? NetworkName() => ComputerFacts.Try(() =>
    {
        const int Connected = 1;
        foreach (dynamic network in List()!.GetNetworks(Connected)) return Named((string)network.GetName(), 60);
        return null;
    });

    [StructLayout(LayoutKind.Explicit, Size = 88)]
    private struct Row
    {
        [FieldOffset(0)] public fixed byte Address[28];
        [FieldOffset(28)] public int Number;
        [FieldOffset(40)] public fixed byte Hardware[32];
        [FieldOffset(72)] public int HardwareLength;
        [FieldOffset(76)] public int State;
    }

    [DllImport("iphlpapi.dll")]
    private static extern int GetBestInterface(uint address, out int number);

    [DllImport("iphlpapi.dll")]
    private static extern int GetIpNetTable2(ushort family, out nint table);

    [DllImport("iphlpapi.dll")]
    private static extern void FreeMibTable(nint table);
}

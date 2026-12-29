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
    private sealed record Way(string Kind, int Number, IPAddress? Own, IPAddress? Router);
    private sealed record Device(IPAddress Address, byte[] Hardware);

    // What a device is called, or null when nobody knew. It holds for a day.
    private static readonly ConcurrentDictionary<IPAddress, (string? Name, long At)> Names = new();
    private static int _isAsking;
    // Those that nobody knows can take seconds each. What there was no time for is asked about the next time.
    private const int AskingMs = 20_000;

    public static string Connection()
    {
        var (way, hasVpn) = Look();
        var devices = way is null ? [] : Devices(way);
        AskForNames(devices);
        return $"Connection: {way?.Kind ?? "none"}{(way is null || HasInternet() is not { } internet ? "" : internet ? ", the internet can be reached" : ", but the internet CANNOT be reached")}, {(hasVpn ? "a VPN is on" : "no VPN")}" +
            (way is null ? "" : $". Other devices seen on the network: {devices.Count}");
    }

    public static string Everything()
    {
        var (way, hasVpn) = Look();
        if (way is null) return Connection();
        var devices = Devices(way);
        var rows = new List<string>
        {
            $"{Connection().Split(". ")[0]}{(NetworkName() is { } name ? $". The network is called \"{name}\"" : "")}",
            $"This computer: {way.Own}. The router: {way.Router}",
            $"Other devices this computer has met lately, {devices.Count} in all. There can be more that it has not met. Names come a moment after a device is first seen, and many have none"
        };
        rows.AddRange(devices.Select(d =>
            $"{d.Address}{(Names.TryGetValue(d.Address, out var known) && known.Name is { } called ? $" \"{called}\"" : "")}, hardware address {string.Join(':', d.Hardware.Select(b => b.ToString("X2")))}{((d.Hardware[0] & 2) != 0 ? ", a private address as phones make them up" : "")}"));
        return string.Join('\n', rows);
    }

    [GeneratedRegex(@"\bVPN\b|\bTAP-|WireGuard|Wintun|AnyConnect|PANGP|Fortinet", RegexOptions.IgnoreCase)]
    private static partial Regex Vpn();

    private static (Way? Way, bool HasVpn) Look()
    {
        Way? way = null;
        var hasVpn = false;
        // Which one Windows would take for an address on the internet. Nothing is sent to find that out.
        var first = GetBestInterface(0x08080808, out var best) == 0 ? best : -1;
        foreach (var one in NetworkInterface.GetAllNetworkInterfaces().Where(n => n.OperationalStatus == OperationalStatus.Up && n.NetworkInterfaceType is not (NetworkInterfaceType.Loopback or NetworkInterfaceType.Tunnel)))
        {
            // 53 is a connection that some program has made up, which is how the newer VPNs do it.
            if (one.NetworkInterfaceType is NetworkInterfaceType.Ppp or (NetworkInterfaceType)53 || Vpn().IsMatch(one.Description)) { hasVpn = true; continue; }
            var about = one.GetIPProperties();
            var router = about.GatewayAddresses.Select(g => g.Address).FirstOrDefault(a => a.AddressFamily == AddressFamily.InterNetwork && !a.Equals(IPAddress.Any));
            if (router is null && about.GatewayAddresses.Count == 0) continue;
            var kind = one.NetworkInterfaceType switch { NetworkInterfaceType.Wireless80211 => "wireless", NetworkInterfaceType.Wwanpp or NetworkInterfaceType.Wwanpp2 => "mobile network", _ => "wired" };
            var number = router is null ? 0 : about.GetIPv4Properties().Index;
            // Behind a VPN it is not known, and with both a wired and a wireless one Windows takes the wired one.
            if (way is not null && number != first && (way.Number == first || kind != "wired")) continue;
            way = new Way(kind, number, about.UnicastAddresses.Select(a => a.Address).FirstOrDefault(a => a.AddressFamily == AddressFamily.InterNetwork), router);
        }
        return (way, hasVpn);
    }

    private static List<Device> Devices(Way way)
    {
        var devices = new List<Device>();
        if (way.Number == 0 || GetIpNetTable2((ushort)AddressFamily.InterNetwork, out var table) != 0) return devices;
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
    private static void AskForNames(List<Device> devices)
    {
        var unknown = devices.Select(d => d.Address).Where(a => IsAtHome(a) && !(Names.TryGetValue(a, out var known) && Environment.TickCount64 - known.At < TimeSpan.FromDays(1).TotalMilliseconds)).Take(40).ToArray();
        if (unknown.Length == 0 || Interlocked.Exchange(ref _isAsking, 1) == 1) return;
        new Thread(() =>
        {
            try
            {
                var begun = Environment.TickCount64;
                foreach (var address in unknown.TakeWhile(_ => Environment.TickCount64 - begun < AskingMs))
                {
                    string? name = null;
                    try { name = Dns.GetHostEntry(address).HostName is { Length: > 0 } came && came != address.ToString() ? Named(came, 60) : null; }
                    catch (Exception ex) when (ex is SocketException or ArgumentException) { /* It has none. */ }
                    Names[address] = (name, Environment.TickCount64);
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

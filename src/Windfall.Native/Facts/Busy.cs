using System.Runtime.InteropServices;
using static Windfall.Core.Assistants.AssistantPrompt;

namespace Windfall.Native.Facts;

/// <summary>What keeps the computer busy. Asked of Windows for all programs at once: one by one, those that run as administrator would not answer.</summary>
internal static unsafe class Busy
{
    private const double GB = 1024.0 * 1024 * 1024;

    private sealed record Look(long At, IReadOnlyDictionary<(nint Id, long Begun), (string Name, long Worked, long Memory)> Programs);
    private sealed record Use(string Name, double Share, double Memory);

    private static readonly Lock One = new();
    private static Look? _before;

    public static string Now(Func<string, bool> isPrivate) => InShort(Since(), isPrivate);

    private static string InShort(IReadOnlyList<Use> programs, Func<string, bool> isPrivate)
    {
        var memory = new Memory { Size = (uint)sizeof(Memory) };
        GlobalMemoryStatusEx(ref memory);
        return FormattableString.Invariant($"Busy: processor {Rounded(programs.Sum(p => p.Share))} %, memory {(memory.All - memory.Free) / GB:0.0} of {memory.All / GB:0.0} GB in use. ") +
            $"Most memory: {Told(programs.OrderByDescending(p => p.Memory).Take(5), p => FormattableString.Invariant($"{p.Memory:0.0} GB"))}. " +
            $"Most processor: {Told(programs.OrderByDescending(p => p.Share).Take(3).Where(p => Rounded(p.Share) > 0), p => $"{Rounded(p.Share)} %")}";

        string Told(IEnumerable<Use> some, Func<Use, string> how) =>
            string.Join(", ", some.Select(p => $"{(isPrivate(p.Name) ? "a private program" : Named(p.Name, 40))} {how(p)}")) is { Length: > 0 } told ? told : "nothing worth telling";
    }

    /// <summary>True when what waits in the memory takes nothing from what they are doing. An assistant that waits takes a quarter of a gigabyte.</summary>
    public static bool HasRoom()
    {
        var memory = new Memory { Size = (uint)sizeof(Memory) };
        return GlobalMemoryStatusEx(ref memory) && HasRoom(memory.Free, memory.All);
    }

    internal static bool HasRoom(ulong free, ulong all) => free >= 3 * GB && free >= all / 5;

    /// <summary>All programs that run, those with the most memory first.</summary>
    public static string Everything(Func<string, bool> isPrivate)
    {
        var programs = Since();
        var told = programs.Where(p => !isPrivate(p.Name)).OrderByDescending(p => p.Memory).ToArray();
        return $"{InShort(programs, isPrivate)}\nAll that run, those with the most memory first{Programs.Kept(programs.Count - told.Length)}: " +
            string.Join(", ", told.Take(200).Select(p => p.Memory >= 0.05 ? FormattableString.Invariant($"{Named(p.Name, 40)} {p.Memory:0.0} GB") : Named(p.Name, 40)));
    }

    private static int Rounded(double percent) => (int)Math.Round(percent / 5) * 5;

    /// <summary>What each program has done since the look before this one, which was taken when the user began to speak. A program that runs many times is one.</summary>
    private static IReadOnlyList<Use> Since()
    {
        lock (One)
        {
            var now = Take();
            if (_before is not { } before || now.At - before.At > 60_000 || now.At - before.At < 100)
            {
                Thread.Sleep(100);
                (before, now) = (now, Take());
            }
            _before = now;
            var span = (now.At - before.At) * (double)TimeSpan.TicksPerMillisecond * Environment.ProcessorCount;
            return [.. now.Programs.GroupBy(p => p.Value.Name, StringComparer.OrdinalIgnoreCase).Select(g => new Use(g.Key,
                g.Sum(p => before.Programs.TryGetValue(p.Key, out var then) ? p.Value.Worked - then.Worked : p.Key.Begun > 0 ? p.Value.Worked : 0) / span * 100, g.Sum(p => p.Value.Memory) / GB))];
        }
    }

    private static Look Take()
    {
        // There can be more of them the next moment.
        for (var size = 1 << 20; size < 1 << 26; size *= 2)
        {
            var room = NativeMemory.Alloc((nuint)size);
            try
            {
                var came = NtQuerySystemInformation(5, room, (uint)size, out _);
                if (came == TooSmall) continue;
                Marshal.ThrowExceptionForHR(came);
                var all = new Dictionary<(nint, long), (string, long, long)>();
                for (var one = (Process*)room; ; one = (Process*)((byte*)one + one->Next))
                {
                    // Number 0 is the processor doing nothing.
                    if (one->Id != 0)
                    {
                        var name = new string(one->Name, 0, one->NameBytes / 2);
                        all[(one->Id, one->Begun)] = (name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? name[..^4] : name, one->InPrograms + one->InWindows, one->OwnMemory);
                    }
                    if (one->Next == 0) return new Look(Environment.TickCount64, all);
                }
            }
            finally { NativeMemory.Free(room); }
        }
        throw new InvalidOperationException("Windows did not tell what runs.");
    }

    private const int TooSmall = unchecked((int)0xC0000004);

    // As in .NET's own Process class. What Microsoft's page calls reserved is named here as System Informer names it.
    [StructLayout(LayoutKind.Explicit)]
    private struct Process
    {
        [FieldOffset(0)] public uint Next;
        [FieldOffset(8)] public long OwnMemory;
        [FieldOffset(32)] public long Begun;
        [FieldOffset(40)] public long InPrograms;
        [FieldOffset(48)] public long InWindows;
        [FieldOffset(56)] public ushort NameBytes;
        [FieldOffset(64)] public char* Name;
        [FieldOffset(80)] public nint Id;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Memory { public uint Size, Load; public ulong All, Free, AllPaged, FreePaged, AllVirtual, FreeVirtual, FreeMore; }

    [DllImport("ntdll.dll")]
    private static extern int NtQuerySystemInformation(int what, void* room, uint size, out uint needed);

    [DllImport("kernel32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool GlobalMemoryStatusEx(ref Memory memory);
}

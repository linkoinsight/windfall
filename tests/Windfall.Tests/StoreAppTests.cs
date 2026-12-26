using System.IO;
using System.Xml.Linq;
using Xunit;
using Windfall.Core.Safety;

namespace Windfall.Tests;

/// <summary>What the program and its description for the Microsoft Store have to agree on. That it works as one is tried by hand, signed and installed.</summary>
public sealed class StoreAppTests
{
    [Fact]
    public void InstalledInAnotherWay_ItKeepsItsThingsWhereItAlwaysHas()
    {
        Assert.Null(StoreApp.Family);
        Assert.Equal(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Windfall"), WindfallPaths.DataDir);
    }

    [Fact]
    public void WhatStartsIt_AndWhatStartsItWithWindows_AreInTheDescription()
    {
        var folder = AppContext.BaseDirectory;
        while (!File.Exists(Path.Combine(folder, "Windfall.sln"))) folder = Path.GetDirectoryName(folder)!;
        var all = XDocument.Load(Path.Combine(folder, "store", "AppxManifest.xml")).Descendants().ToArray();
        Assert.Equal(Path.GetFileName(StoreApp.Itself), all.Single(e => e.Name.LocalName == "ExecutionAlias").Attribute("Alias")?.Value);
        // StoreStartup asks for it by this name.
        Assert.Equal("Windfall", all.Single(e => e.Name.LocalName == "StartupTask").Attribute("TaskId")?.Value);
        var maker = File.ReadAllText(Path.Combine(folder, "scripts", "pack-store.ps1"));
        foreach (var picture in all.Attributes().Select(a => a.Value).Concat(all.Where(e => e.Name.LocalName == "Logo").Select(e => e.Value)).Where(v => v.EndsWith(".png")))
            Assert.Contains($"\"{Path.GetFileNameWithoutExtension(picture)}\"", maker);
    }
}

using System.IO.Compression;
using System.Text;
using OpenRails.Web.Content;
using OpenRails.Web.Parsing;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class LocomotiveSoundScriptAssetLocatorTests
{
    [Fact]
    public void PrefersSoundScriptInTheRollingStockFolder()
    {
        using var store = CreateStore(
            ("TRAINS/TRAINSET/Test/SOUND/engine.sms", "local"),
            ("SOUND/engine.sms", "global"));

        var result = new LocomotiveSoundScriptAssetLocator().Locate(
            store, "TRAINS/TRAINSET/Test/engine.eng", ["engine.sms"]);

        var asset = Assert.Single(result);
        Assert.True(asset.Found);
        Assert.Equal("TRAINS/TRAINSET/Test/SOUND/engine.sms", asset.AssetPath);
    }

    [Fact]
    public void FallsBackToGlobalSoundFolder()
    {
        using var store = CreateStore(("SOUND/engine.sms", "global"));

        var result = new LocomotiveSoundScriptAssetLocator().Locate(
            store, "TRAINS/TRAINSET/Test/engine.eng", ["engine.sms"]);

        var asset = Assert.Single(result);
        Assert.True(asset.Found);
        Assert.Equal("SOUND/engine.sms", asset.AssetPath);
    }

    [Fact]
    public void ReportsMissingScriptsAndRejectsUnsafeOrNonSmsReferences()
    {
        using var store = CreateStore();

        var result = new LocomotiveSoundScriptAssetLocator().Locate(
            store, "TRAINS/TRAINSET/Test/engine.eng",
            ["missing.sms", "../outside.sms", "/root.sms", "C:\\outside.sms", "not-a-script.wav"]);

        var asset = Assert.Single(result);
        Assert.False(asset.Found);
        Assert.Equal("TRAINS/TRAINSET/Test/SOUND/missing.sms", asset.AssetPath);
    }

    private static ZipContentStore CreateStore(params (string Path, string Content)[] files)
    {
        var memory = new MemoryStream();
        using (var archive = new ZipArchive(memory, ZipArchiveMode.Create, leaveOpen: true))
        {
            foreach (var file in files)
            {
                var entry = archive.CreateEntry(file.Path);
                using var writer = new StreamWriter(entry.Open(), Encoding.UTF8);
                writer.Write(file.Content);
            }
        }
        memory.Position = 0;
        return new ZipContentStore(memory);
    }
}

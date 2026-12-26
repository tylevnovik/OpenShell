using System.IO.Compression;
using FluentAssertions;
using OpenShell.Operations;
using OpenShell.TestUtils;
using Xunit;
using static OpenShell.Core.Tests.CliE2E.NativeDesktopComplianceTests;

namespace OpenShell.Core.Tests.CliE2E;

public sealed class ArchiveDesktopComplianceTests
{
    private static void Archive(string path, params (string Name, string Text)[] items)
    {
        using var zip = ZipFile.Open(path, ZipArchiveMode.Create);
        foreach (var (name, text) in items)
        {
            using var writer = new StreamWriter(zip.CreateEntry(name).Open());
            writer.Write(text);
        }
    }

    [Fact]
    public async Task MissingInputAndSelfReplacementKeepTheOriginal()
    {
        using var root = new TempDir();
        var file = root.CreateFile("原件.zip", "keep");
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "command", path = root.FullPath, text = "Compress-Archive missing.txt 原件.zip" },
            new { id = 2, op = "command", path = root.FullPath, text = "Compress-Archive 原件.zip 原件.zip" });
        replies.Should().OnlyContain(r => r.GetProperty("data").GetProperty("exitCode").GetInt32() != 0);
        File.ReadAllText(file).Should().Be("keep");
        Directory.GetFileSystemEntries(root.FullPath).Should().ContainSingle();
    }

    [Fact]
    public async Task UpdateKeepsOtherEntriesAndEmptyDirectories()
    {
        using var root = new TempDir();
        var file = root.GetFullPath("数据.zip");
        Archive(file, ("示例/一.txt","old"), ("其他.txt", "keep"));
        root.CreateDirectory("示例/空文件夹");
        root.CreateFile("示例/一.txt", "new");
        var result = await CliProcessRunner.RunCommandAsync("Compress-Archive 示例 数据.zip -Update", root.FullPath);
        result.ExitCode.Should().Be(0, result.Stderr);
        using var archive = ZipFile.OpenRead(file);
        archive.GetEntry("示例/空文件夹/").Should().NotBeNull();
        archive.Entries.Count(e => e.FullName == "示例/一.txt").Should().Be(1);
        using var updated = new StreamReader(archive.GetEntry("示例/一.txt")!.Open());
        using var kept = new StreamReader(archive.GetEntry("其他.txt")!.Open());
        updated.ReadToEnd().Should().Be("new");
        kept.ReadToEnd().Should().Be("keep");
    }

    [Fact]
    public async Task ExpandUsesTheActivePaneDirectory()
    {
        using var root = new TempDir();
        var current = root.CreateDirectory("工作目录");
        Archive(Path.Combine(current,"示例.zip"), ("内容.txt","ok"));
        var result = await Exchange(root.FullPath,
            new { id = 1, op = "command", path = current, text = "Expand-Archive 示例.zip" });
        result[0].GetProperty("data").GetProperty("exitCode").GetInt32().Should().Be(0);
        File.Exists(root.GetFullPath("内容.txt")).Should().BeFalse();
        File.ReadAllText(Path.Combine(current,"内容.txt")).Should().Be("ok");
    }

    [Fact]
    public async Task IncompleteExtractDoesNotExposeAPartialFolder()
    {
        using var root = new TempDir();
        var file = root.GetFullPath("ambiguous.zip");
        Archive(file, ("same.txt", "first"), ("same.txt", "second"));
        var result = await CliProcessRunner.RunCommandAsync("Expand-Archive ambiguous.zip target", root.FullPath);
        result.ExitCode.Should().NotBe(0);
        Path.Exists(root.GetFullPath("target")).Should().BeFalse();
        Directory.GetFileSystemEntries(root.FullPath).Should().ContainSingle();
    }

    private sealed class StopAfterWrite(CancellationTokenSource stop) : IProgress<OperationProgress>
    {
        public void Report(OperationProgress value) => stop.Cancel();
    }

    [Fact]
    public async Task CancellingMidStreamLeavesNoPartialArchiveOrReplacedContents()
    {
        using var root = new TempDir();
        var input = root.CreateFile("sample.txt", new string('A', 300000));
        var archive = root.GetFullPath("test.zip");
        using var compress = new CancellationTokenSource();
        var writer = new LocalArchive(new StopAfterWrite(compress));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            writer.CompressAsync([input], archive, ct: compress.Token));
        File.Exists(archive).Should().BeFalse();
        Directory.GetFileSystemEntries(root.FullPath).Should().ContainSingle();

        await new LocalArchive().CompressAsync([input], archive);
        var output = root.CreateDirectory("output");
        var keep = root.CreateFile("output/sample.txt", "keep");
        using var extract = new CancellationTokenSource();
        var reader = new LocalArchive(new StopAfterWrite(extract));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() =>
            reader.ExtractAsync(archive, output, overwrite: true, requireNew: false, ct: extract.Token));
        File.ReadAllText(keep).Should().Be("keep");
        Directory.GetFileSystemEntries(output).Should().ContainSingle();
    }

    [Fact]
    public async Task BridgeArchiveActions()
    {
        using var root = new TempDir();
        var a = root.CreateFile("中文 , ' $PWD.txt","one");
        var b = root.CreateDirectory("空格 目录");
        root.CreateFile("空格 目录/data.txt", "two");
        var archive = root.GetFullPath("演示.zip");
        var target = root.GetFullPath("还原");
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "compress", paths = new[] { a,b }, destination = archive },
            new { id = 2, op = "undo" }, new { id = 3, op = "redo" },
            new { id = 4, op = "extract", path = archive, destination = target },
            new { id = 5, op = "undo" }, new { id = 6, op = "redo" },
            new { id = 7, op = "extract", path = archive, destination = target },
            new { id = 8, op = "compress", paths = new[] { a }, destination = archive });
        replies.Take(6).Should().OnlyContain(r => r.GetProperty("ok").GetBoolean());
        replies.Skip(6).Should().OnlyContain(r => !r.GetProperty("ok").GetBoolean());
        File.ReadAllText(Path.Combine(target,Path.GetFileName(a))).Should().Be("one");
        File.ReadAllText(Path.Combine(target,"空格 目录","data.txt")).Should().Be("two");
        File.ReadAllText(a).Should().Be("one");
        File.Exists(archive).Should().BeTrue();
    }
}

using System.Text.Json;
using FluentAssertions;
using OpenShell.Preview;
using OpenShell.TestUtils;
using Xunit;

namespace OpenShell.Core.Tests.CliE2E;

/// <summary>原生桌面与真实 CLI 进程的契约，所有写操作限定在一次性目录。</summary>
public sealed class NativeDesktopComplianceTests
{
    [Fact]
    public async Task OrdinaryCommandStillWritesPlainText()
    {
        var result = await CliProcessRunner.RunCommandAsync("Get-Date -Format yyyy");
        result.ExitCode.Should().Be(0, result.Stderr);
        result.Stdout.Trim().Should().MatchRegex(@"^\d{4}\r?\n\s*-- 1 ");
    }

    [Fact]
    public void ImageDecoderBoundsPixels()
    {
        ImagePreviewer.CanAllocate(4096, 4096).Should().BeTrue();
        ImagePreviewer.CanAllocate(0, 1024).Should().BeFalse();
        ImagePreviewer.CanAllocate(8192, 8192).Should().BeFalse();
        ImagePreviewer.CanAllocate(int.MaxValue, int.MaxValue).Should().BeFalse();
        typeof(ImagePreviewer).Assembly.GetReferencedAssemblies()
            .Should().NotContain(x => x.Name == "SixLabors.ImageSharp");
    }

    internal static async Task<JsonElement[]> Exchange(string cwd, params object[] messages)
    {
        var input = string.Concat(messages.Select(m => JsonSerializer.Serialize(m) + "\n"));
        var result = await CliProcessRunner.RunAsync(["--desktop-bridge"], cwd, standardInput: input);
        result.ExitCode.Should().Be(0, result.Stderr);
        var responses = result.Stdout.Split('\n', StringSplitOptions.RemoveEmptyEntries)
            .Select(line => JsonSerializer.Deserialize<JsonElement>(line)).ToArray();
        responses.Should().HaveCount(messages.Length);
        responses.Select(x => x.GetProperty("id").GetInt32()).Should().Equal(Enumerable.Range(1, messages.Length));
        return responses;
    }

    [Fact]
    public async Task BridgePreservesSessionAndFrames()
    {
        using var root = new TempDir();
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "hello" },
            new { id = 2, op = "unknown" },
            new { id = 3, op = "command", text = "Get-Date -Format yyyy" });
        replies[0].GetProperty("data").GetProperty("version").GetInt32().Should().Be(1);
        replies[1].GetProperty("ok").GetBoolean().Should().BeFalse();
        replies[2].GetProperty("data").GetProperty("output").GetString()!.Trim().Should().MatchRegex(@"^\d{4}\r?\n\s*-- 1 ");
    }

    [Fact]
    public async Task BridgeReturnsSubsecondStamps()
    {
        using var root = new TempDir();
        var file = root.CreateFile("coast.png", "v1");
        File.SetLastWriteTimeUtc(file, DateTime.UnixEpoch.AddDays(20000).AddTicks(1234567));
        var stamp = new DateTimeOffset(File.GetLastWriteTimeUtc(file));
        var replies = await Exchange(root.FullPath, new { id = 1, op = "list", path = root.FullPath });
        var row = replies[0].GetProperty("data").GetProperty("items")[0];
        row.GetProperty("modified").GetInt64().Should().Be(stamp.ToUnixTimeSeconds());
        row.GetProperty("modifiedNanos").GetInt64().Should().Be(stamp.UtcTicks % TimeSpan.TicksPerSecond * 100);
    }

    [Fact]
    public async Task BridgeListsProviderItems()
    {
        using var root = new TempDir();
        Directory.CreateDirectory(Path.Combine(root.FullPath, "中文 ' & $"));
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "list", path = "fs::" + root.FullPath },
            new { id = 2, op = "list", path = "env::/" });
        var row = replies[0].GetProperty("data").GetProperty("items")[0];
        row.GetProperty("name").GetString().Should().Be("中文 ' & $");
        row.GetProperty("dir").GetBoolean().Should().BeTrue();
        replies[1].GetProperty("data").GetProperty("items").GetArrayLength().Should().BePositive();
    }

    [Fact]
    public async Task BridgeReadsRealPreviewsAndSearches()
    {
        using var root = new TempDir();
        var folder = Directory.CreateDirectory(Path.Combine(root.FullPath, "示例"));
        var text = Path.Combine(folder.FullName, "测试笔记.md");
        var code = Path.Combine(folder.FullName, "code.cs");
        var image = Path.Combine(folder.FullName, "sample.png");
        await File.WriteAllTextAsync(text, "# 一次真实的预览");
        await File.WriteAllTextAsync(code, "public class Sample {}");
        using (var bitmap = new SkiaSharp.SKBitmap(4, 4))
        {
            using var encoded = bitmap.Encode(SkiaSharp.SKEncodedImageFormat.Png, 100);
            await File.WriteAllBytesAsync(image, encoded.ToArray());
        }
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "preview", path = text },
            new { id = 2, op = "preview", path = code },
            new { id = 3, op = "preview", path = image },
            new { id = 4, op = "search", path = root.FullPath, text = "笔记" });
        foreach (var reply in replies) reply.GetProperty("ok").GetBoolean().Should().BeTrue(reply.ToString());
        replies[0].GetProperty("data").GetProperty("text").GetString().Should().Contain("一次真实的预览");
        replies[1].GetProperty("data").GetProperty("text").GetString().Should().Contain("Sample").And.NotContain("\u001b");
        replies[2].GetProperty("data").GetProperty("png").GetString().Should().StartWith("iVBOR");
        replies[3].GetProperty("data").GetProperty("items")[0].GetProperty("name").GetString().Should().Be("测试笔记.md");
    }

    [Fact]
    public async Task BridgeBrowsesAndExtractsArchive()
    {
        using var root = new TempDir();
        var directory = Directory.CreateDirectory(Path.Combine(root.FullPath, "before.zip.old"));
        var archive = Path.Combine(directory.FullName, "资料.ZIP");
        using (var zip = System.IO.Compression.ZipFile.Open(archive, System.IO.Compression.ZipArchiveMode.Create))
        {
            using var writer = new StreamWriter(zip.CreateEntry("目录/海岸.txt").Open());
            writer.Write("归档正文");
        }
        var path = $"zip::{archive}";
        var inside = $"{path}/目录/海岸.txt";
        var destination = Path.Combine(root.FullPath, "副本.txt");
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "list", path },
            new { id = 2, op = "search", path, text = "海岸" },
            new { id = 3, op = "preview", path = inside },
            new { id = 4, op = "copy", path = inside, destination },
            new { id = 5, op = "list", path = $"zip::{Path.Combine(root.FullPath, "missing.zip")}" });
        replies[0].GetProperty("data").GetProperty("items").GetArrayLength().Should().Be(1);
        replies[1].GetProperty("data").GetProperty("items")[0].GetProperty("name").GetString().Should().Be("海岸.txt");
        replies[2].GetProperty("data").GetProperty("text").GetString().Should().Contain("归档正文");
        replies[3].GetProperty("ok").GetBoolean().Should().BeTrue(replies[3].ToString());
        File.ReadAllText(destination).Should().Be("归档正文");
        replies[4].GetProperty("ok").GetBoolean().Should().BeFalse();
    }

    [Fact]
    public async Task FileActionsTreatNamesLiterally()
    {
        using var root = new TempDir();
        var path = Path.Combine(root.FullPath, "a ' ; $中文.txt");
        var renamed = Path.Combine(root.FullPath, "b [2].txt");
        await File.WriteAllTextAsync(path, "preserved");
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "rename", path, name = "b [2].txt" },
            new { id = 2, op = "trash", path = renamed },
            new { id = 3, op = "undo" });
        replies.Should().OnlyContain(x => x.GetProperty("ok").GetBoolean());
        File.Exists(path).Should().BeFalse();
        File.ReadAllText(renamed).Should().Be("preserved");
    }

    [Fact]
    public async Task FileActionsRejectUnsafeTargets()
    {
        using var root = new TempDir();
        var source = Path.Combine(root.FullPath, "source");
        var destination = Path.Combine(root.FullPath, "existing");
        await File.WriteAllTextAsync(source, "source");
        await File.WriteAllTextAsync(destination, "keep");
        var replies = await Exchange(root.FullPath,
            new { id = 1, op = "rename", path = source, name = "../escape" },
            new { id = 2, op = "copy", path = source, destination },
            new { id = 3, op = "trash", path = "" });
        replies.Should().OnlyContain(x => !x.GetProperty("ok").GetBoolean());
        File.ReadAllText(destination).Should().Be("keep");
        File.ReadAllText(source).Should().Be("source");
    }
}

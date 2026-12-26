using FluentAssertions;
using OpenShell.Paths;
using OpenShell.Preview;
using OpenShell.TestUtils;
using Xunit;
using EnumerationOptions = OpenShell.Paths.EnumerationOptions;

namespace OpenShell.Providers.FileSystem.Tests;

/// <summary>桌面子进程从安装目录启动，不能假定每次浏览的目录都已被索引。</summary>
public sealed class DesktopEnumerationComplianceTests
{
    private static async Task<string[]> Walk(string root, int depth)
    {
        var result = new List<string>();
        var provider = new FileSystemProvider();
        await foreach (var item in provider.GetChildrenAsync(new ItemPath("fs", root),
                           new EnumerationOptions { Recurse = true, MaxDepth = depth }))
            result.Add(item.Name);
        return result.ToArray();
    }

    [Fact]
    public async Task SearchDoesNotLoseUnindexedItems()
    {
        using var temp = new TempDir();
        var root = new ItemPath("fs", temp.CreateDirectory("project"));
        var inside = temp.CreateFile("project/note1.md");
        var outside = temp.CreateFile("project-other/note2.md");
        temp.CreateFile("project/sub/note3.md");
        using var index = new UsnJournalIndexer(temp.GetFullPath("index"));
        var providers = new ProviderRegistry();
        providers.Register(new FileSystemProvider());
        var service = new FileNameSearchService(providers, index);

        async Task<string[]> Search(bool recurse, bool hidden, int max = 10)
        {
            var found = new List<string>();
            await foreach (var item in service.SearchAsync(root, "note",
                               new SearchOptions(recurse, max, hidden, false)))
                found.Add(item.Name);
            return found.ToArray();
        }
        (await Search(true, false)).Should().BeEquivalentTo("note1.md", "note3.md");
        foreach (var file in new[] { inside, outside, temp.GetFullPath("project/note4.md") })
            index.Files[file] = new(file, Path.GetFileName(file), 1, DateTime.UtcNow.Ticks);
        (await Search(true, true)).Should().BeEquivalentTo("note1.md", "note3.md");
        (await Search(false, true)).Should().Equal("note1.md");
        (await Search(true, true, 1)).Should().HaveCount(1);
    }

    [Fact]
    public async Task WalkHonorsDepth()
    {
        using var temp = new TempDir();
        temp.CreateFile("a/b/c/record");
        (await Walk(temp.FullPath, 0)).Should().Equal("a");
        (await Walk(temp.FullPath, 1)).Should().Equal("a", "b");
        (await Walk(temp.FullPath, 2)).Should().Equal("a", "b", "c");
        (await Walk(temp.FullPath, -1)).Should().Equal("a", "b", "c", "record");
    }

    [Fact]
    public async Task WalkDoesNotDescendThroughLinks()
    {
        using var temp = new TempDir();
        var root = temp.CreateDirectory("from");
        var target = temp.CreateDirectory("other");
        temp.CreateFile("other/out-of-scope.txt");
        var link = Path.Combine(root, "link");
        try { Directory.CreateSymbolicLink(link, target); }
        catch (UnauthorizedAccessException) when (OperatingSystem.IsWindows())
        {
            // 未启用开发者模式时使用无需提升的目录联接。仅在隔离临时目录中创建。
            var process = new System.Diagnostics.ProcessStartInfo("powershell.exe")
                { UseShellExecute = false, CreateNoWindow = true };
            process.ArgumentList.Add("-NoProfile");
            process.ArgumentList.Add("-NonInteractive");
            process.ArgumentList.Add("-Command");
            process.ArgumentList.Add("New-Item -ItemType Junction -Path $env:OS_LINK -Target $env:OS_TARGET -ErrorAction Stop | Out-Null");
            process.Environment["OS_LINK"] = link;
            process.Environment["OS_TARGET"] = target;
            using var child = System.Diagnostics.Process.Start(process)!;
            await child.WaitForExitAsync();
            child.ExitCode.Should().Be(0);
        }
        (await Walk(root, -1)).Should().Equal("link");
    }
}

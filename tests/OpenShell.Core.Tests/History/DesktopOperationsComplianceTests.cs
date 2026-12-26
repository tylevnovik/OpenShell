using FluentAssertions;
using OpenShell.History;
using OpenShell.Operations;
using OpenShell.Paths;
using OpenShell.Providers;
using OpenShell.Providers.FileSystem;
using OpenShell.TestUtils;
using Xunit;

namespace OpenShell.Core.Tests.History;

/// <summary>真实文件、回收、日志均位于同一隔离的临时目录。</summary>
public sealed class DesktopOperationsComplianceTests
{
    private static OperationEngine Engine(ITrashService? trash = null)
    {
        var providers = new ProviderRegistry();
        providers.Register(new FileSystemProvider());
        return new OperationEngine(providers, trash);
    }

    [Fact]
    public async Task TrashSurvivesRepeatedUndo()
    {
        using var dir = new TempDir();
        var file = dir.CreateFile("manifest.json", "original");
        var trash = new FileTrashService(dir.CreateDirectory("trash"));
        var journalPath = dir.GetFullPath("journal.jsonl");
        await using (var journal = new FileOperationJournal(journalPath))
        {
            var ops = new JournalingOperationEngine(Engine(trash), journal);
            var undo = new InMemoryUndoService(ops, journal, trash);
            (await ops.DeleteAsync(ItemPath.Parse(file))).IsSuccess.Should().BeTrue();
            for (var n = 0; n < 2; n++)
            {
                (await undo.UndoAsync()).Should().NotBeNull();
                File.ReadAllText(file).Should().Be("original");
                (await undo.RedoAsync()).Should().NotBeNull();
                File.Exists(file).Should().BeFalse();
            }
        }
        await using var reopened = new FileOperationJournal(journalPath);
        var resumed = new InMemoryUndoService(Engine(trash), reopened, trash);
        (await resumed.UndoAsync()).Should().NotBeNull();
        File.ReadAllText(file).Should().Be("original");
    }

    [Fact]
    public async Task MissingTrashNeverReportsSuccess()
    {
        using var dir = new TempDir();
        var trash = new FileTrashService(dir.CreateDirectory("trash"));
        await Assert.ThrowsAsync<FileNotFoundException>(() => trash.RestoreAsync(Guid.NewGuid()).AsTask());
    }

    [Fact]
    public async Task PartialMoveKeepsSource()
    {
        using var dir = new TempDir();
        var source = dir.CreateDirectory("before");
        var dest = dir.CreateDirectory("after");
        var original = dir.CreateFile("before/item.txt", "source");
        var existing = dir.CreateFile("after/item.txt", "target");
        await using var journal = new FileOperationJournal(dir.GetFullPath("journal.jsonl"));
        var engine = new JournalingOperationEngine(Engine(), journal);
        var result = await engine.MoveAsync(ItemPath.Parse(source), ItemPath.Parse(dest));
        result.Status.Should().NotBe(OperationStatus.Success);
        File.ReadAllText(original).Should().Be("source");
        File.ReadAllText(existing).Should().Be("target");
        (await journal.ReadRecentAsync()).Should().BeEmpty();
    }

    [Fact]
    public async Task UndoRefusesNewContents()
    {
        using var dir = new TempDir();
        var trash = new FileTrashService(dir.CreateDirectory("trash"));
        await using var journal = new FileOperationJournal(dir.GetFullPath("journal.jsonl"));
        var engine = new JournalingOperationEngine(Engine(trash), journal);
        var undo = new InMemoryUndoService(engine, journal, trash);
        await engine.CreateDirectoryAsync(ItemPath.Parse(dir.GetFullPath("new")));
        var addedLater = dir.CreateFile("new/keep.txt", "keep");
        (await undo.UndoAsync()).Should().BeNull();
        File.ReadAllText(addedLater).Should().Be("keep");
        var file = dir.CreateFile("existing.txt", "keep");
        await engine.TouchAsync(ItemPath.Parse(file));
        (await undo.UndoAsync()).Should().BeNull();
        File.ReadAllText(file).Should().Be("keep");
    }

    private sealed class InlineProgress(Action progress) : IProgress<OperationProgress>
    {
        public void Report(OperationProgress value)
        {
            if (!value.IsCompleted) progress();
        }
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task PauseDuringTransferPreservesAtomicCopy(bool cancel)
    {
        using var root = new TempDir();
        using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(15));
        var input = root.CreateFile("输入.txt", new string('a', 8192));
        var output = root.GetFullPath("副本.txt");
        var gate = new PauseSignal();
        var paused = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        var count = 0;
        var task = Engine().CopyAsync(ItemPath.Parse(input), ItemPath.Parse(output),
            new CopyOptions { Pause = gate, BufferSize = 1024, RequireNew = true }, new InlineProgress(() =>
            {
                if (Interlocked.Increment(ref count) != 1) return;
                gate.Pause();
                paused.TrySetResult();
            }), cts.Token).AsTask();
        await paused.Task.WaitAsync(cts.Token);
        task.IsCompleted.Should().BeFalse();
        File.Exists(output).Should().BeFalse();
        if (cancel) cts.Cancel();
        else gate.Resume();
        var result = await task;
        result.Status.Should().Be(cancel ? OperationStatus.Cancelled : OperationStatus.Success);
        count.Should().Be(cancel ? 1 : 8);
        if (!cancel) File.ReadAllText(output).Should().Be(File.ReadAllText(input));
        else Directory.EnumerateFileSystemEntries(root.FullPath).Should().Equal(input);
    }

    [Fact]
    public async Task SameVolumeMoveKeepsOpenHandleAndDirectoryIdentity()
    {
        using var dir = new TempDir();
        var before = dir.CreateFile("old.txt", "123");
        var after = dir.GetFullPath("new.txt");
        using var handle = new FileStream(before, FileMode.Open, FileAccess.ReadWrite, FileShare.ReadWrite | FileShare.Delete);
        var moved = await Engine().MoveAsync(ItemPath.Parse(before), ItemPath.Parse(after));
        Assert.Equal(OperationStatus.Success, moved.Status);
        handle.WriteByte((byte)'4');
        handle.Flush();
        handle.Dispose();
        Assert.Equal("423", File.ReadAllText(after));
        Assert.Equal(0, moved.BytesTransferred);
        var folder = dir.CreateDirectory("from");
        var other = dir.GetFullPath("to");
        dir.CreateFile("from/inner.txt", "ok");
        var result = await Engine().MoveAsync(ItemPath.Parse(folder), ItemPath.Parse(other));
        Assert.Equal(OperationStatus.Success, result.Status);
        Assert.Equal(0, result.BytesTransferred);
        Assert.True(dir.FileExists("to/inner.txt"));
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task CancelledCopyNeverExposesPartialOrTruncatesExistingFile(bool force)
    {
        using var dir = new TempDir();
        using var cts = new CancellationTokenSource();
        var before = dir.CreateFile("in.txt", new string('y', 32000));
        var after = force ? dir.CreateFile("out.txt", "mine") : dir.GetFullPath("out.txt");
        var result = await Engine().CopyAsync(ItemPath.Parse(before), ItemPath.Parse(after),
            new CopyOptions { Force = force, BufferSize = 1024 }, new InlineProgress(cts.Cancel), cts.Token);
        Assert.Equal(OperationStatus.Cancelled, result.Status);
        if (force) Assert.Equal("mine", File.ReadAllText(after));
        else Assert.False(File.Exists(after));
        Assert.Equal(force ? 2 : 1, Directory.GetFileSystemEntries(dir.FullPath).Length);
    }

    [Fact]
    public async Task RacingCreatorWinsWithoutOverwrite()
    {
        using var dir = new TempDir();
        var before = dir.CreateFile("source/input.txt", new string('x', 3000));
        var after = dir.GetFullPath("output.txt");
        var result = await Engine().CopyAsync(ItemPath.Parse(before), ItemPath.Parse(after),
            new CopyOptions { BufferSize = 128 }, new InlineProgress(() =>
            {
                if (!File.Exists(after)) File.WriteAllText(after, "external");
            }));
        Assert.Equal(OperationStatus.Failed, result.Status);
        Assert.Equal("external", File.ReadAllText(after));
        Assert.Equal(2, Directory.GetFileSystemEntries(dir.FullPath).Length);
    }

    [Fact]
    public async Task InvalidBufferCannotMoveOrEmptySource()
    {
        using var dir = new TempDir();
        var before = dir.CreateFile("before.txt", "unique");
        var after = dir.GetFullPath("new.txt");
        var result = await Engine().MoveAsync(ItemPath.Parse(before), ItemPath.Parse(after), new MoveOptions { BufferSize = 0 });
        Assert.Equal(OperationStatus.Failed, result.Status);
        Assert.Equal("unique", File.ReadAllText(before));
        Assert.False(File.Exists(after));
    }

    [Fact]
    public async Task FolderCanBeTrashedRestoredAndMovedAcrossRoots()
    {
        using var dir = new TempDir();
        // CI 单盘仍验证带空子目录的往返。第二卷显式指定，只在其下新建本次测试的随机目录。
        var root = Path.GetFullPath(Environment.GetEnvironmentVariable("OPENSHELL_TEST_SECOND_ROOT") ?? dir.FullPath);
        var second = Path.Combine(root, "openshell-transfer-" + Guid.NewGuid().ToString("N"));
        Assert.False(Path.Exists(second));
        Directory.CreateDirectory(second);
        try
        {
            var before = dir.CreateDirectory("源目录");
            dir.CreateDirectory("源目录/empty");
            var file = dir.CreateFile("源目录/测量.txt", "original");
            var trash = new FileTrashService(Path.Combine(second, "trash"));
            var entry = await trash.MoveToTrashAsync(ItemPath.Parse(before));
            Assert.False(Directory.Exists(before));
            await trash.RestoreAsync(entry.Id);
            Assert.Equal("original", File.ReadAllText(file));
            Assert.True(dir.DirectoryExists("源目录/empty"));
            var after = Path.Combine(second, "files");
            var result = await Engine().MoveAsync(ItemPath.Parse(before), ItemPath.Parse(after));
            Assert.Equal(OperationStatus.Success, result.Status);
            Assert.False(Directory.Exists(before));
            Assert.True(Directory.Exists(Path.Combine(after, "empty")));
            Assert.Equal("original", File.ReadAllText(Path.Combine(after, "测量.txt")));
        }
        finally
        {
            Assert.Equal(root.TrimEnd(Path.DirectorySeparatorChar), Path.GetDirectoryName(Path.GetFullPath(second))!.TrimEnd(Path.DirectorySeparatorChar));
            Directory.Delete(second, true);
        }
    }

    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task CrossVolumeCopyPreservesNewOrChangedSourceEntries(bool add)
    {
        using var dir = new TempDir();
        var source = dir.CreateDirectory("before");
        var original = dir.CreateFile("before/contents", "original");
        var after = dir.GetFullPath("after");
        var progress = new InlineProgress(() =>
        {
            if (add) dir.CreateFile("before/extra.txt", "new");
            else File.AppendAllText(original, "changed");
        });
        await Assert.ThrowsAsync<IOException>(() =>
            LocalTransfer.CopyThenRemoveAsync(source, after, false, progress, null, default));
        Assert.False(Path.Exists(after));
        Assert.Equal(add ? "original" : "originalchanged", File.ReadAllText(original));
        if (add) Assert.Equal("new", File.ReadAllText(dir.GetFullPath("before/extra.txt")));
        Assert.Single(Directory.GetFileSystemEntries(dir.FullPath));
    }

    [Fact]
    public async Task CreateNewDoesNotReuseExistingFoldersOrUpdateTimestamps()
    {
        using var dir = new TempDir();
        var source = dir.CreateDirectory("source");
        dir.CreateFile("source/item", "input");
        var after = dir.CreateDirectory("after");
        var file = dir.CreateFile("after/other", "external");
        var earlier = DateTime.UtcNow.AddDays(-1);
        File.SetLastWriteTimeUtc(file, earlier);
        var before = File.GetLastWriteTimeUtc(file);
        var ops = Engine();
        Assert.Equal(OperationStatus.Failed,
            (await ops.CopyAsync(ItemPath.Parse(source), ItemPath.Parse(after), new CopyOptions { RequireNew = true })).Status);
        Assert.Equal(OperationStatus.Failed,
            (await ops.CreateDirectoryAsync(ItemPath.Parse(after), new CreateDirectoryOptions { RequireNew = true })).Status);
        Assert.Equal(OperationStatus.Failed,
            (await ops.TouchAsync(ItemPath.Parse(file), new TouchOptions { RequireNew = true })).Status);
        Assert.Equal(before, File.GetLastWriteTimeUtc(file));
        Assert.Single(Directory.GetFileSystemEntries(after));
        Assert.Equal("external", File.ReadAllText(file));
    }

    [Fact]
    public async Task JournalPreservesOtherWriters()
    {
        using var dir = new TempDir();
        var path = dir.GetFullPath("journal.jsonl");
        var a = new OperationJournalEntry { Operation = "a", Sources = [], Destinations = [] };
        var b = a with { EntryId = Guid.NewGuid(), Operation = "b" };
        await using (var one = new FileOperationJournal(path))
        await using (var two = new FileOperationJournal(path))
        {
            await one.AppendAsync(a);
            await two.AppendAsync(b);
            await one.MarkUndoneAsync(a.EntryId);
        }
        await using var read = new FileOperationJournal(path);
        var entries = await read.ReadRecentAsync();
        entries.Select(e => e.Operation).Should().Equal("a", "b");
        entries[0].IsUndone.Should().BeTrue();
        entries[1].IsUndone.Should().BeFalse();
    }
}

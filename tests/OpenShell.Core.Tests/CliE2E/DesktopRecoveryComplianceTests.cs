using System.Text.Json;
using FluentAssertions;
using OpenShell.Operations;
using OpenShell.Paths;
using OpenShell.TestUtils;
using Xunit;

namespace OpenShell.Core.Tests.CliE2E;

public sealed class DesktopRecoveryComplianceTests
{
    private static async Task<JsonElement[]> Send(TempDir dir, params object[] messages)
    {
        var stdin = string.Concat(messages.Select(m => JsonSerializer.Serialize(m) + "\n"));
        var result = await CliProcessRunner.RunAsync(["--desktop-bridge"], dir.FullPath,
            standardInput: stdin, openShellHome: dir.GetFullPath("state"));
        result.ExitCode.Should().Be(0, result.Stderr);
        var replies = result.Stdout.Split('\n', StringSplitOptions.RemoveEmptyEntries)
            .Select(line => JsonSerializer.Deserialize<JsonElement>(line)).ToArray();
        replies.Should().HaveCount(messages.Length);
        return replies;
    }

    private static JsonElement Entries(JsonElement reply)
    {
        reply.GetProperty("ok").GetBoolean().Should().BeTrue(reply.ToString());
        return reply.GetProperty("data").GetProperty("recoverable");
    }

    [Fact]
    public async Task RestoreSelectedLeavesOtherUndoIntactAcrossRestart()
    {
        using var dir = new TempDir();
        var a = dir.CreateFile("一/manifest.json", "original");
        var b = dir.CreateFile("二/manifest.json", "second");
        var replies = await Send(dir, new { id = 1, op = "trash", path = a },
            new { id = 2, op = "trash", path = b }, new { id = 3, op = "recovery" });
        var entries = Entries(replies[2]);
        entries.GetArrayLength().Should().Be(2);
        entries.ToString().Should().NotContain("trashPath").And.NotContain("payload");
        var older = entries.EnumerateArray().Single(x => x.GetProperty("path").GetString() == ItemPath.Parse(a).Display);
        older.GetProperty("size").GetInt64().Should().Be(8);
        older.GetProperty("time").GetInt64().Should().BePositive();
        var trashId = older.GetProperty("id").GetGuid();
        var restore = await Send(dir, new { id = 1, op = "restore", trashId }, new { id = 2, op = "recovery" });
        Entries(restore[1]).GetArrayLength().Should().Be(1);
        restore[0].GetProperty("canUndo").GetBoolean().Should().BeTrue();
        File.ReadAllText(a).Should().Be("original");
        File.Exists(b).Should().BeFalse();
        var undo = await Send(dir, new { id = 1, op = "undo" }, new { id = 2, op = "recovery" });
        Entries(undo[1]).GetArrayLength().Should().Be(0);
        undo[0].GetProperty("canUndo").GetBoolean().Should().BeFalse();
        File.ReadAllText(b).Should().Be("second");
    }

    [Fact]
    public async Task ConflictPreservesBothVersionsAndRetryIsExplicit()
    {
        using var dir = new TempDir();
        var file = dir.CreateFile("log.txt", "v1");
        var replies = await Send(dir, new { id = 1, op = "trash", path = file }, new { id = 2, op = "recovery" });
        var trashId = Entries(replies[1])[0].GetProperty("id").GetGuid();
        File.WriteAllText(file, "v2");
        var conflict = await Send(dir, new { id = 1, op = "restore", trashId, confirmed = true },
            new { id = 2, op = "restore", trashId = "unknown" }, new { id = 3, op = "recovery" });
        conflict[0].GetProperty("ok").GetBoolean().Should().BeFalse();
        conflict[1].GetProperty("ok").GetBoolean().Should().BeFalse();
        Entries(conflict[2]).GetArrayLength().Should().Be(1);
        File.ReadAllText(file).Should().Be("v2");
        File.Move(file, dir.GetFullPath("v2.txt"));
        var done = await Send(dir, new { id = 1, op = "restore", trashId }, new { id = 2, op = "restore", trashId });
        done[0].GetProperty("ok").GetBoolean().Should().BeTrue();
        done[0].GetProperty("canUndo").GetBoolean().Should().BeFalse();
        done[1].GetProperty("ok").GetBoolean().Should().BeFalse();
        File.ReadAllText(file).Should().Be("v1");
    }

    [Fact]
    public async Task OnlyActualRecoverablePayloadsAreListed()
    {
        using var dir = new TempDir();
        var trash = new FileTrashService(dir.CreateDirectory("trash"));
        var folder = dir.CreateDirectory("notes");
        dir.CreateFile("notes/one", "retained");
        var saved = await trash.MoveToTrashAsync(ItemPath.Parse(folder));
        var missing = await trash.MoveToTrashAsync(ItemPath.Parse(dir.CreateFile("gone", "lost")));
        File.Delete(missing.TrashPath.InternalPath);
        dir.CreateFile("trash/invalid/manifest.json", "{}");
        dir.CreateFile("trash/invalid/test.txt", "extra");
        var list = await trash.ListAsync();
        list.Should().ContainSingle().Which.TrashPath.Should().Be(saved.TrashPath);
        await trash.RestoreAsync(saved.Id);
        File.ReadAllText(Path.Combine(folder, "one")).Should().Be("retained");
    }

    [Fact]
    public async Task OnlySupportedRecordDirectoriesAppearAndLegacyIdsRestore()
    {
        using var dir = new TempDir();
        var folder = dir.CreateDirectory("trash");
        var trash = new FileTrashService(folder);
        var source = dir.CreateFile("one.txt", "legacy");
        var saved = await trash.MoveToTrashAsync(ItemPath.Parse(source));
        var record = Directory.GetDirectories(folder).Single();
        var broken = Path.Combine(folder, "unknown");
        Directory.Move(record, broken);
        (await trash.ListAsync()).Should().BeEmpty();
        Directory.Move(broken, record[..^24]);
        (await trash.ListAsync()).Should().ContainSingle();
        await trash.RestoreAsync(saved.Id);
        File.ReadAllText(source).Should().Be("legacy");
    }

    [Fact]
    public async Task RecoveryPagesDoNotLoseOlderVersions()
    {
        using var dir = new TempDir();
        var trash = new FileTrashService(dir.CreateDirectory("state/trash"));
        for (var n = 0; n < 43; n++)
            await trash.MoveToTrashAsync(ItemPath.Parse(dir.CreateFile("log", n.ToString())));
        var response = await Send(dir, new { id = 1, op = "recovery", offset = -1 },
            new { id = 2, op = "recovery", offset = int.MaxValue });
        var first = Entries(response[0]);
        var second = Entries(response[1]);
        first.GetArrayLength().Should().Be(40);
        second.GetArrayLength().Should().Be(3);
        first.EnumerateArray().Concat(second.EnumerateArray())
            .Select(x => x.GetProperty("id").GetGuid()).Distinct().Should().HaveCount(43);
    }

    [Fact]
    public async Task IrreversibleDeleteDoesNotAdvertiseUndo()
    {
        using var dir = new TempDir();
        var file = dir.CreateFile("empty", "");
        var replies = await Send(dir, new { id = 1, op = "delete", path = file, confirmed = true },
            new { id = 2, op = "recovery" });
        replies[0].GetProperty("ok").GetBoolean().Should().BeTrue();
        replies[0].GetProperty("canUndo").GetBoolean().Should().BeFalse();
        Entries(replies[1]).GetArrayLength().Should().Be(0);
    }
}

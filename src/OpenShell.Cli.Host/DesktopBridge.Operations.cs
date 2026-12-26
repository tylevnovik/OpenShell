using Microsoft.Extensions.DependencyInjection;
using OpenShell.Operations;
using OpenShell.Paths;
using OpenShell.Providers;

namespace OpenShell.Cli.Host;

internal sealed partial class DesktopBridge
{
    private async Task<object> RecoveryAsync(int offset, CancellationToken ct)
    {
        const int pageSize = 40;
        var records = await host.Services.GetRequiredService<ITrashService>().ListAsync(ct);
        var total = records.Count;
        offset = Math.Clamp(offset, 0, Math.Max(0, total - 1)) / pageSize * pageSize;
        var recoverable = records.OrderByDescending(e => e.TrashedAt).ThenBy(e => e.Id)
            .Skip(offset).Take(pageSize).Select(e => new
            {
                e.Id, path = e.OriginalPath.Display, time = e.TrashedAt.ToUnixTimeSeconds(),
                size = e.SizeBytes, dir = Directory.Exists(e.TrashPath.InternalPath)
            });
        return new { recoverable, total, offset, pageSize };
    }

    private async Task<object> MutateAsync(Request r, CancellationToken ct, TransferProgress? transfer = null)
    {
        if (r.Op is "compress" or "extract")
            return await ArchiveAsync(r, ct, transfer);
        if (r.Op is "undo" or "redo")
        {
            var entry = r.Op == "undo" ? await _undo.UndoAsync(ct: ct) : await _undo.RedoAsync(ct: ct);
            if (entry is null) throw new InvalidOperationException($"Cannot {r.Op}.");
            return new { operation = entry.Operation };
        }
        if (r.Op is not ("copy" or "move" or "trash" or "delete" or "rename" or "mkdir" or "touch"))
            throw new InvalidDataException($"Unknown operation: {r.Op}.");

        var source = ReadPath(r.Path);
        if (r.Op != "copy") CheckTarget(source);
        if (r.Op == "delete" && !r.Confirmed) throw new InvalidOperationException("Permanent deletion requires confirmation.");
        var engine = host.Services.GetRequiredService<IOperationEngine>();
        var target = source;
        switch (r.Op)
        {
            case "move":
            case "copy":
                target = ReadPath(r.Destination);
                CheckTarget(target);
                if (source.Provider == target.Provider)
                {
                    var comparison = OperatingSystem.IsWindows() && source.Provider == "fs"
                        ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
                    if ((target.InternalPath.TrimEnd('/') + "/").StartsWith(source.InternalPath.TrimEnd('/') + "/", comparison))
                        throw new IOException("The destination cannot be inside the source.");
                }
                break;
            case "rename":
                var name = Required(r.Name);
                CheckName(name);
                target = source.GetParent().Combine(name);
                break;
        }

        if (r.Op is not ("trash" or "delete"))
        {
            var reader = _providers.ResolveCapability<IItemProvider>(target)
                ?? throw new NotSupportedException($"Cannot check destination on {target.Provider}.");
            if (await reader.GetItemAsync(target, ct) is not null)
                throw new IOException($"Destination already exists: {target.Display}");
        }
        // 使用与 CLI 一致的带日志装饰器的引擎。路径不经过脚本解析、变量或通配符展开。
        var result = r.Op switch
        {
            "copy" => await engine.CopyAsync(source, target,
                new CopyOptions { StopOnError = true, RequireNew = true, Pause = transfer?.Pause }, transfer, ct),
            "move" => await engine.MoveAsync(source, target,
                new MoveOptions { StopOnError = true, Pause = transfer?.Pause }, transfer, ct),
            "rename" => await engine.RenameAsync(source, r.Name!, cancellationToken: ct),
            "trash" or "delete" => await engine.DeleteAsync(source, new DeleteOptions
                { UseTrash = r.Op == "trash", StopOnError = true }, cancellationToken: ct),
            "mkdir" => await engine.CreateDirectoryAsync(source, new CreateDirectoryOptions { CreateIntermediate = false, RequireNew = true }, ct),
            "touch" => await engine.TouchAsync(source, new TouchOptions { RequireNew = true }, ct),
            _ => throw new InvalidOperationException()
        };
        if (result.Status == OperationStatus.Cancelled) throw new OperationCanceledException(ct);
        if (result.Status != OperationStatus.Success) throw new OperationException(result);
        return new { path = target.Display, result.ItemsAffected, result.BytesTransferred };
    }

    private async Task<object> ArchiveAsync(Request r, CancellationToken ct, TransferProgress? transfer)
    {
        var target = ReadPath(r.Destination);
        CheckTarget(target);
        var sources = r.Op == "compress"
            ? (r.Paths ?? []).Select(ReadPath).ToArray()
            : [ReadPath(r.Path)];
        if (sources.Length == 0 || sources.Any(s => s.Provider != "fs"))
            throw new ArgumentException("Choose local files and folders.");
        var zip = r.Op == "compress" ? target : sources[0];
        if (!zip.InternalPath.EndsWith(".zip", StringComparison.OrdinalIgnoreCase))
            throw new ArgumentException("Expected a ZIP archive.");

        var archive = new LocalArchive(transfer, transfer?.Pause);
        var result = r.Op == "compress"
            ? await archive.CompressAsync(sources.Select(s => s.InternalPath).ToArray(), target.InternalPath, ct: ct)
            : await archive.ExtractAsync(sources[0].InternalPath, target.InternalPath, ct: ct);
        // 只对成功发布的全新目标登记撤销。重做从隔离回收区取回这一份结果。
        await host.Services.GetRequiredService<IOperationJournal>().AppendAsync(new OperationJournalEntry
        {
            Operation = r.Op,
            Sources = sources,
            Destinations = [target],
            ReverseOperation = "delete",
            Undo = new UndoInfo("delete", new Dictionary<string, string>
            {
                ["path"] = target.Display, ["recoverable"] = bool.TrueString
            })
        }, CancellationToken.None);
        return new { path = target.Display, result.ItemsAffected, result.BytesTransferred };
    }

    private static void CheckTarget(ItemPath path)
    {
        if (path.Provider != "fs")
            throw new NotSupportedException("Desktop writes require a local file destination.");
        var native = Path.TrimEndingDirectorySeparator(Path.GetFullPath(path.InternalPath));
        if (Path.GetDirectoryName(native) is null ||
            native.StartsWith(@"\\?\", StringComparison.Ordinal) || native.StartsWith(@"\\.\", StringComparison.Ordinal))
            throw new ArgumentException("A drive root or device cannot be changed.");
        CheckName(Path.GetFileName(native));
    }

    private static void CheckName(string name)
    {
        if (name.Length == 0 || name is "." or ".." || name.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0 ||
            name.Contains('\\') || name.Contains('/') || name != name.TrimEnd(' ', '.'))
            throw new ArgumentException("Expected one valid item name.");
    }
}

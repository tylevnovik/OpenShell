using System.IO.Compression;

namespace OpenShell.Operations;

/// <summary>一次本地 ZIP 操作。新归档和新目录都在同卷完成后才发布。</summary>
public sealed class LocalArchive(IProgress<OperationProgress>? progress = null, PauseSignal? pause = null)
{
    private sealed record Source(string Path, string Name, bool IsDirectory, long Size, DateTime Modified);
    private readonly byte[] _buffer = new byte[81920];

    public async Task<OperationResult> CompressAsync(IReadOnlyList<string> paths, string destination,
        CompressionLevel level = CompressionLevel.Optimal, bool update = false, bool requireNew = true,
        CancellationToken ct = default)
    {
        if (paths.Count == 0) throw new ArgumentException("No files selected.");
        var output = Path.GetFullPath(destination);
        var original = new FileInfo(output);
        if (requireNew && Path.Exists(output)) throw new IOException($"Destination exists: {output}");
        var exists = original.Exists;
        var length = exists ? original.Length : 0;
        var modified = original.LastWriteTimeUtc;
        var entries = new Dictionary<string, Source>(StringComparer.Ordinal);
        // 在创建暂存目录前完成枚举。允许将包放在被压缩目录内，但不将原有输出放进新包。
        foreach (var raw in paths)
        {
            var path = Path.TrimEndingDirectorySeparator(Path.GetFullPath(raw));
            if (Same(path, output)) throw new IOException("An archive cannot replace its input.");
            var name = Path.GetFileName(path);
            if (name.Length == 0) throw new IOException("Select a folder below the drive root.");
            var stack = new Stack<(string Path, string Name)>();
            stack.Push((path, name));
            while (stack.TryPop(out var current))
            {
                await CheckAsync(ct).ConfigureAwait(false);
                if (Same(current.Path, output)) continue;
                var info = new FileInfo(current.Path);
                if (!info.Exists && !Directory.Exists(current.Path))
                    throw new FileNotFoundException($"Path not found: {current.Path}", current.Path);
                var attrs = info.Attributes;
                if (attrs.HasFlag(FileAttributes.ReparsePoint))
                    throw new IOException($"Cannot archive a link: {current.Path}");
                if (current.Name.Contains('\\')) throw new IOException("A ZIP name cannot contain a backslash.");
                var directory = attrs.HasFlag(FileAttributes.Directory);
                var entry = new Source(current.Path, current.Name + (directory ? "/" : ""),
                    directory, directory ? 0 : info.Length, info.LastWriteTimeUtc);
                if (!entries.TryAdd(current.Name, entry))
                    throw new IOException($"Duplicate archive path: {current.Name}");
                if (!directory) continue;
                foreach (var child in Directory.EnumerateFileSystemEntries(current.Path))
                {
                    ct.ThrowIfCancellationRequested();
                    stack.Push((child, $"{current.Name}/{Path.GetFileName(child)}"));
                }
            }
        }

        using var stage = new LocalStage(output);
        long bytes = 0;
        using (var zip = ZipFile.Open(stage.Payload, ZipArchiveMode.Create))
        {
            if (update && exists)
            {
                // 顺序读取未替换的条目，避免 Update 模式将大型修改项保存在内存中。
                using var prior = ZipFile.OpenRead(output);
                foreach (var old in prior.Entries)
                {
                    await CheckAsync(ct).ConfigureAwait(false);
                    if (entries.ContainsKey(old.FullName.TrimEnd('/'))) continue;
                    var item = zip.CreateEntry(old.FullName, level);
                    item.LastWriteTime = old.LastWriteTime;
                    item.ExternalAttributes = old.ExternalAttributes;
                    if (old.FullName.EndsWith('/')) continue;
                    await using var input = old.Open();
                    await using var target = item.Open();
                    await CopyAsync(input, target, old.Name, old.Length, ct).ConfigureAwait(false);
                }
            }
            foreach (var item in entries.Values)
            {
                await CheckAsync(ct).ConfigureAwait(false);
                var entry = zip.CreateEntry(item.Name, level);
                if (item.Modified.Year is > 1980 and < 2107) entry.LastWriteTime = item.Modified.ToLocalTime();
                if (item.IsDirectory) continue;
                await using var input = ReadFile(item.Path);
                await using var target = entry.Open();
                await CopyAsync(input, target, item.Name, item.Size, ct).ConfigureAwait(false);
                if (File.GetLastWriteTimeUtc(item.Path) != item.Modified)
                    throw new IOException($"Source changed: {item.Path}");
                bytes += item.Size;
            }
        }
        await CheckAsync(ct).ConfigureAwait(false);
        original.Refresh();
        if (exists && (!original.Exists || original.Length != length || original.LastWriteTimeUtc != modified))
            throw new IOException($"Archive changed: {output}");
        stage.Publish(overwrite: exists && !requireNew);
        return OperationResult.Successful(entries.Count, bytes);
    }

    public async Task<OperationResult> ExtractAsync(string archive, string destination,
        bool overwrite = false, bool requireNew = true, CancellationToken ct = default)
    {
        var source = Path.GetFullPath(archive);
        var output = Path.GetFullPath(destination);
        var merge = Directory.Exists(output);
        if (requireNew && Path.Exists(output)) throw new IOException($"Destination exists: {output}");
        using var zip = ZipFile.OpenRead(source);
        using var stage = merge ? null : new LocalStage(output);
        var root = stage?.Payload ?? output;
        Directory.CreateDirectory(root);
        RejectLink(root);
        long bytes = 0;
        var seen = new HashSet<string>(OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal);
        foreach (var item in zip.Entries)
        {
            await CheckAsync(ct).ConfigureAwait(false);
            var name = item.FullName.Replace('\\', '/');
            var directory = name.EndsWith('/');
            var components = name.TrimEnd('/').Split('/');
            if (components.Any(InvalidComponent)) throw new IOException($"Invalid archive name: {name}");
            var target = root;
            for (var i = 0; i < components.Length; i++)
            {
                target = Path.Combine(target, components[i]);
                if (i + 1 == components.Length && !directory) break;
                RejectLink(target);
                Directory.CreateDirectory(target);
                RejectLink(target);
            }
            if (!seen.Add(target)) throw new IOException($"Duplicate archive path: {name}");
            if (directory) continue;
            if (Same(target, source)) throw new IOException("Cannot replace the source archive.");
            RejectLink(target);
            var replace = File.Exists(target);
            if (replace && !overwrite) throw new IOException($"File already exists: {target}");
            // 合并模式下也不直接截断旧文件。新建整个目录时外层暂存区已提供隔离。
            using var part = merge ? new LocalStage(target) : null;
            var file = part?.Payload ?? target;
            await using (var input = item.Open())
            await using (var stream = new FileStream(file, FileMode.CreateNew, FileAccess.Write, FileShare.None, _buffer.Length, true))
                await CopyAsync(input, stream, item.Name, item.Length, ct).ConfigureAwait(false);
            File.SetLastWriteTimeUtc(file, item.LastWriteTime.UtcDateTime);
            await CheckAsync(ct).ConfigureAwait(false);
            part?.Publish(overwrite: replace && overwrite);
            bytes += item.Length;
        }
        await CheckAsync(ct).ConfigureAwait(false);
        stage?.Publish();
        return OperationResult.Successful(seen.Count, bytes);
    }

    private static readonly char[] InvalidChars = Path.GetInvalidFileNameChars();
    private static bool InvalidComponent(string part) =>
        part is "" or "." or ".." || part.IndexOfAny(InvalidChars) >= 0 || Path.IsPathRooted(part) ||
        (OperatingSystem.IsWindows() && (part.EndsWith(' ') || part.EndsWith('.')));

    private static void RejectLink(string path)
    {
        if (new FileInfo(path).LinkTarget is not null)
            throw new IOException($"Cannot extract through a link: {path}");
    }

    private static bool Same(string a, string b) =>
        string.Equals(a, b, OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal);

    private FileStream ReadFile(string path) =>
        new(path, FileMode.Open, FileAccess.Read, FileShare.Read, _buffer.Length, FileOptions.Asynchronous | FileOptions.SequentialScan);

    private Task CheckAsync(CancellationToken ct)
    {
        ct.ThrowIfCancellationRequested();
        return pause?.WaitAsync(ct) ?? Task.CompletedTask;
    }

    private async Task CopyAsync(Stream from, Stream into, string name, long expected, CancellationToken ct)
    {
        long written = 0;
        while (true)
        {
            await CheckAsync(ct).ConfigureAwait(false);
            var count = await from.ReadAsync(_buffer, ct).ConfigureAwait(false);
            if (count == 0) break;
            written += count;
            if (written > expected) throw new IOException($"Unexpected length: {name}");
            await into.WriteAsync(_buffer.AsMemory(0, count), ct).ConfigureAwait(false);
            progress?.Report(new OperationProgress(written, expected, null) { ItemName = name });
        }
        if (written != expected) throw new IOException($"Incomplete data: {name}");
    }
}

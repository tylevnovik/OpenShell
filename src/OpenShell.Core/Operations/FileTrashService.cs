using System.Text.Json;
using System.Text.Json.Serialization;
using OpenShell.Paths;

namespace OpenShell.Operations;

/// <summary>
/// 基于 <c>~/.openshell/trash/{timestamp}/</c> 目录的 <see cref="ITrashService"/> 默认实现。Per ADR-0020 §4.
/// Trash 目录结构:
/// <code>
/// ~/.openshell/trash/
/// └── 2026-07-07T15-30-00-{guid}/
///     ├── manifest.json   # 含 Id, OriginalPath, TrashedAt
///     └── file.txt        # 原 file/dir 内容
/// </code>
/// 默认仅支持 fs provider 路径 (直接用 <see cref="Directory"/>/<see cref="File"/> 移动);
/// 非 fs provider 抛 <see cref="NotSupportedException"/> (TODO: 跨 provider 抽取内容到 trash)。
/// Purge 默认 7 天自动清理 (ADR-0020 §4 约束)。
/// </summary>
public sealed class FileTrashService : ITrashService
{
    /// <summary>默认 Trash 保留期。Per ADR-0020 §4.</summary>
    public static readonly TimeSpan DefaultTtl = TimeSpan.FromDays(7);

    private readonly string _trashRoot;
    private readonly JsonSerializerOptions _jsonOptions;

    /// <summary>构造 FileTrashService。</summary>
    /// <param name="trashRoot">Trash 根目录, 默认 <see cref="OpenShell.OpenShellPaths.Trash"/>。</param>
    public FileTrashService(string? trashRoot = null)
    {
        _trashRoot = trashRoot ?? OpenShell.OpenShellPaths.Trash;
        _jsonOptions = new JsonSerializerOptions
        {
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
            PropertyNameCaseInsensitive = true,
        };
    }

    /// <inheritdoc />
    public async ValueTask<TrashEntry> MoveToTrashAsync(ItemPath path, CancellationToken cancellationToken = default)
    {
        // M5: 仅支持 fs provider; 非 fs 留 TODO。
        if (path.Provider != "fs")
        {
            throw new NotSupportedException(
                $"Trash currently only supports fs provider, got '{path.Provider}'. " +
                "TODO: implement cross-provider trash via IContentProvider extraction.");
        }

        var fsPath = Path.GetFullPath(ToFsPath(path));
        path = new ItemPath("fs", fsPath);
        if (!File.Exists(fsPath) && !Directory.Exists(fsPath))
        {
            throw new FileNotFoundException($"Not found: {path.Display}", fsPath);
        }

        var id = Guid.NewGuid();
        var trashedAt = DateTimeOffset.UtcNow;
        var timestamp = trashedAt.UtcDateTime.ToString("yyyy-MM-ddTHH-mm-ss");
        // 加 guid 后缀避免同秒级 trash 目录冲突。
        var dirName = $"{timestamp}-{id:N}";
        var trashDir = Path.Combine(_trashRoot, dirName);
        Directory.CreateDirectory(trashDir);

        var name = GetFileNameOrDirName(fsPath);
        // 文件名不能和回收元数据重合，同时沿用旧记录的单载荷目录格式。
        var trashContentPath = Path.Combine(trashDir,
            name.Equals("manifest.json", StringComparison.OrdinalIgnoreCase) ? "payload" : name);
        if (!OperatingSystem.IsWindows())
            File.SetUnixFileMode(trashDir, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);

        // 写 manifest.json (含 Id / OriginalPath / TrashedAt)。
        var manifest = new TrashManifest
        {
            Id = id,
            OriginalPath = path.Display,
            TrashedAt = trashedAt,
            Name = name,
        };
        var manifestPath = Path.Combine(trashDir, "manifest.json");
        var manifestJson = JsonSerializer.Serialize(manifest, _jsonOptions);
        try
        {
            // 先完成记录落盘，避免取消或磁盘写满后原件已移动而无法恢复。
            await File.WriteAllTextAsync(manifestPath, manifestJson, cancellationToken).ConfigureAwait(false);
            cancellationToken.ThrowIfCancellationRequested();
            await LocalTransfer.MoveAsync(fsPath, trashContentPath, false, null, null, cancellationToken).ConfigureAwait(false);
        }
        catch
        {
            // 跨卷复制已经发布但清理原位置失败时，必须保留副本和还原信息。
            if (Path.Exists(trashContentPath)) throw;
            try { File.Delete(manifestPath); Directory.Delete(trashDir); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* 保留现场 */ }
            throw;
        }

        var trashItemPath = new ItemPath
        {
            Provider = "fs",
            InternalPath = trashContentPath.Replace('\\', '/'),
        };

        long? size = TryGetSize(trashContentPath);
        return new TrashEntry
        {
            Id = id,
            OriginalPath = path,
            TrashPath = trashItemPath,
            TrashedAt = trashedAt,
            SizeBytes = size,
        };
    }

    // 历史版本仅用 ID 前八位作为目录后缀。
    private static bool MatchesId(string dir, string token) =>
        dir.EndsWith("-" + token, StringComparison.OrdinalIgnoreCase) ||
        dir.EndsWith("-" + token[..8], StringComparison.OrdinalIgnoreCase);

    /// <inheritdoc />
    public async ValueTask RestoreAsync(Guid trashEntryId, CancellationToken cancellationToken = default)
    {
        if (!Directory.Exists(_trashRoot)) throw new FileNotFoundException("Trash directory not found.");

        var token = trashEntryId.ToString("N");
        foreach (var dir in Directory.EnumerateDirectories(_trashRoot))
        {
            cancellationToken.ThrowIfCancellationRequested();
            if (!MatchesId(dir, token)) continue;
            var entry = ReadEntry(dir);
            if (entry is null || entry.Id != trashEntryId) continue;
            var original = ToFsPath(entry.OriginalPath);
            var parent = Path.GetDirectoryName(original)!;
            if (Path.Exists(original)) throw new IOException($"Destination already exists: {original}");
            Directory.CreateDirectory(parent);
            await LocalTransfer.MoveAsync(ToFsPath(entry.TrashPath), original, false, null, null, cancellationToken)
                .ConfigureAwait(false);

            try { File.Delete(Path.Combine(dir, "manifest.json")); Directory.Delete(dir); }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* 已成功还原 */ }
            return;
        }
        throw new FileNotFoundException($"Trash entry {trashEntryId} not found.");
    }

    /// <inheritdoc />
    public ValueTask PurgeAsync(TimeSpan ttl, CancellationToken cancellationToken = default)
    {
        if (!Directory.Exists(_trashRoot)) return ValueTask.CompletedTask;

        var cutoff = DateTimeOffset.UtcNow - ttl;

        foreach (var dir in Directory.GetDirectories(_trashRoot))
        {
            cancellationToken.ThrowIfCancellationRequested();
            var manifestPath = Path.Combine(dir, "manifest.json");
            if (!File.Exists(manifestPath))
            {
                // 无 manifest: 按目录修改时间判断。
                try
                {
                    var dirInfo = new DirectoryInfo(dir);
                    if (dirInfo.LastWriteTimeUtc < cutoff.UtcDateTime)
                    {
                        Directory.Delete(dir, recursive: true);
                    }
                }
                catch (IOException) { /* ignore */ }
                continue;
            }

            TrashManifest? manifest;
            try
            {
                var text = File.ReadAllText(manifestPath);
                manifest = JsonSerializer.Deserialize<TrashManifest>(text, _jsonOptions);
            }
            catch (JsonException) { continue; }
            catch (IOException) { continue; }

            if (manifest is null) continue;
            if (manifest.TrashedAt < cutoff)
            {
                try { Directory.Delete(dir, recursive: true); }
                catch (IOException) { /* ignore */ }
            }
        }

        return ValueTask.CompletedTask;
    }

    /// <inheritdoc />
    public ValueTask<IReadOnlyList<TrashEntry>> ListAsync(CancellationToken cancellationToken = default)
    {
        var entries = new List<TrashEntry>();
        if (Directory.Exists(_trashRoot))
        {
            foreach (var dir in Directory.EnumerateDirectories(_trashRoot))
            {
                cancellationToken.ThrowIfCancellationRequested();
                if (ReadEntry(dir) is { } entry) entries.Add(entry);
            }
        }
        return ValueTask.FromResult<IReadOnlyList<TrashEntry>>(entries);
    }

    // 列表和真正还原时使用同一份校验。缺件、无效清单或有歧义的目录留在原地。
    private TrashEntry? ReadEntry(string dir)
    {
        try
        {
            var file = new FileInfo(Path.Combine(dir, "manifest.json"));
            if (!file.Exists || file.Length > 256 * 1024 ||
                (file.Attributes & FileAttributes.ReparsePoint) != 0 ||
                (File.GetAttributes(dir) & FileAttributes.ReparsePoint) != 0) return null;
            var manifest = JsonSerializer.Deserialize<TrashManifest>(File.ReadAllText(file.FullName), _jsonOptions);
            if (manifest is null || manifest.Id == Guid.Empty || string.IsNullOrWhiteSpace(manifest.OriginalPath))
                return null;
            if (!MatchesId(dir, manifest.Id.ToString("N"))) return null;
            var original = manifest.OriginalPath.StartsWith("fs::", StringComparison.OrdinalIgnoreCase)
                ? new ItemPath("fs", manifest.OriginalPath[4..]) : ItemPath.Parse(manifest.OriginalPath);
            var target = ToFsPath(original);
            if (original.Provider != "fs" || !Path.IsPathFullyQualified(target) ||
                Path.GetDirectoryName(target) is null || GetFileNameOrDirName(target) != manifest.Name)
                return null;

            var entries = Directory.EnumerateFileSystemEntries(dir)
                .Where(e => Path.GetFileName(e) != "manifest.json").Take(2).ToArray();
            if (entries.Length != 1) return null;
            var expected = manifest.Name.Equals("manifest.json", StringComparison.OrdinalIgnoreCase)
                ? "payload" : manifest.Name;
            if (Path.GetFileName(entries[0]) != expected) return null;
            return new TrashEntry
            {
                Id = manifest.Id,
                OriginalPath = original,
                TrashPath = new ItemPath("fs", entries[0]),
                TrashedAt = manifest.TrashedAt,
                SizeBytes = TryGetSize(entries[0]),
            };
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or JsonException or ArgumentException)
        {
            return null;
        }
    }

    /// <inheritdoc />
    public ValueTask EmptyAsync(CancellationToken cancellationToken = default)
    {
        if (!Directory.Exists(_trashRoot)) return ValueTask.CompletedTask;

        foreach (var dir in Directory.GetDirectories(_trashRoot))
        {
            cancellationToken.ThrowIfCancellationRequested();
            try { Directory.Delete(dir, recursive: true); }
            catch (IOException) { /* ignore */ }
        }

        return ValueTask.CompletedTask;
    }

    // D-700: 与 FileSystemProvider 对齐，使用平台分隔符（内部路径统一为 '/'）。
    private static string ToFsPath(ItemPath path) => path.InternalPath.Replace('/', Path.DirectorySeparatorChar);

    private static string GetFileNameOrDirName(string fsPath)
    {
        var trimmed = fsPath.TrimEnd('\\', '/');
        var name = Path.GetFileName(trimmed);
        return string.IsNullOrEmpty(name) ? "item" : name;
    }

    private static long? TryGetSize(string path)
    {
        try
        {
            // 移动完成后不再递归遍历整个目录，也不跟随符号链接。
            if (Directory.Exists(path)) return null;
            if (File.Exists(path))
            {
                return new FileInfo(path).Length;
            }
        }
        catch { /* ignore */ }
        return null;
    }

    /// <summary>Trash manifest 元数据, 持久化为 manifest.json。</summary>
    private sealed class TrashManifest
    {
        public Guid Id { get; set; }
        public string OriginalPath { get; set; } = string.Empty;
        public DateTimeOffset TrashedAt { get; set; }
        public string Name { get; set; } = string.Empty;
    }
}

using System.ComponentModel;
using System.Runtime.InteropServices;

namespace OpenShell.Operations;

/// <summary>本地目标的同卷暂存区。只有整个操作成功才将内容发布到用户指定的名称。</summary>
internal sealed class LocalStage : IDisposable
{
    private readonly string _folder;
    private readonly string _destination;
    public string Payload { get; }

    public LocalStage(string destination)
    {
        _destination = Path.GetFullPath(destination);
        var parent = Path.GetDirectoryName(_destination) ?? throw new IOException("Destination has no parent.");
        Directory.CreateDirectory(parent);
        _folder = Path.Combine(parent, ".openshell-" + Guid.NewGuid().ToString("N") + ".tmp");
        if (Path.Exists(_folder)) throw new IOException("Staging path already exists.");
        if (OperatingSystem.IsWindows()) Directory.CreateDirectory(_folder);
        else Directory.CreateDirectory(_folder, UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute);
        Payload = Path.Combine(_folder, "content");
    }

    public void Publish(bool overwrite = false)
    {
        if (Directory.Exists(Payload)) Directory.Move(Payload, _destination);
        else File.Move(Payload, _destination, overwrite);
    }

    public void Dispose()
    {
        try { Directory.Delete(_folder, recursive: true); }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException) { /* 清理失败不覆盖实际操作结果。 */ }
    }
}

/// <summary>同卷走原生改名。跨卷先在目标卷完成复制，检查源目录没有变化后再发布。</summary>
internal static class LocalTransfer
{
    private const int NotSameDevice = 17;
    private const int UnixCrossDevice = 18;

    public static void GuardDestination(string source, string destination)
    {
        var src = Path.TrimEndingDirectorySeparator(Path.GetFullPath(source));
        var dst = Path.TrimEndingDirectorySeparator(Path.GetFullPath(destination));
        Check(src, dst);
        if (Directory.Exists(src)) Check(ResolveAncestors(src), ResolveAncestors(dst));

        static void Check(string from, string to)
        {
            var relative = Path.GetRelativePath(from, to);
            if (!Path.IsPathRooted(relative) && relative != ".." &&
                !relative.StartsWith(".." + Path.DirectorySeparatorChar, StringComparison.Ordinal))
                throw new IOException("Cannot transfer an item into itself.");
        }

        // 防止一个看似平行的路径通过目录联接或符号链接指回待复制目录。
        static string ResolveAncestors(string absolute)
        {
            var path = Path.GetPathRoot(absolute)!;
            foreach (var name in absolute[path.Length..].Split(Path.DirectorySeparatorChar, StringSplitOptions.RemoveEmptyEntries))
            {
                path = Path.Combine(path, name);
                var dir = new DirectoryInfo(path);
                if (dir.Exists && (dir.Attributes & FileAttributes.ReparsePoint) != 0)
                    path = dir.ResolveLinkTarget(returnFinalTarget: true)?.FullName ?? throw new IOException("Broken directory link.");
            }
            return path;
        }
    }

    public static async Task<(int Count, long Bytes)> MoveAsync(string source, string destination, bool overwrite,
        IProgress<OperationProgress>? progress, PauseSignal? pause, CancellationToken ct)
    {
        ct.ThrowIfCancellationRequested();
        if (pause is not null) await pause.WaitAsync(ct).ConfigureAwait(false);
        var src = Path.TrimEndingDirectorySeparator(Path.GetFullPath(source));
        var dst = Path.TrimEndingDirectorySeparator(Path.GetFullPath(destination));
        if (Path.GetDirectoryName(src) is null) throw new IOException("Cannot move a drive root.");
        GuardDestination(src, dst);
        if (!Path.Exists(src)) throw new FileNotFoundException("Source does not exist.", src);
        if (Directory.Exists(dst) || (!overwrite && Path.Exists(dst))) throw new IOException($"Destination exists: {dst}");
        var parent = Path.GetDirectoryName(dst) ?? throw new IOException("Invalid destination.");
        Directory.CreateDirectory(parent);
        ct.ThrowIfCancellationRequested();
        if (TryRename(src, dst, overwrite)) return (1, 0);
        return await CopyThenRemoveAsync(src, dst, overwrite, progress, pause, ct).ConfigureAwait(false);
    }

    private static bool TryRename(string src, string dst, bool overwrite)
    {
        if (OperatingSystem.IsWindows())
        {
            // 不启用 MOVEFILE_COPY_ALLOWED，确保跨挂载点也能进入受控复制流程。
            if (MoveFileExW(Extended(src), Extended(dst), overwrite ? 1u : 0u)) return true;
            int code = Marshal.GetLastPInvokeError();
            if (code == NotSameDevice) return false;
            throw new IOException(new Win32Exception(code).Message);
        }
        try
        {
            if (Directory.Exists(src)) Directory.Move(src, dst);
            else File.Move(src, dst, overwrite);
            return true;
        }
        catch (IOException ex) when ((ex.HResult & 0xffff) == UnixCrossDevice) { return false; }
    }

    private sealed record Stamp(string Name, bool Directory, long Length, DateTime Modified, FileAttributes Attributes);

    private static Stamp Inspect(string path, string name)
    {
        var flags = File.GetAttributes(path);
        if ((flags & FileAttributes.ReparsePoint) != 0) throw new IOException($"Cannot move a link across volumes: {path}");
        bool directory = (flags & FileAttributes.Directory) != 0;
        return new Stamp(name, directory, directory ? 0 : new FileInfo(path).Length, File.GetLastWriteTimeUtc(path), flags);
    }

    private static IEnumerable<Stamp> Snapshot(string source, CancellationToken ct)
    {
        var todo = new Stack<string>();
        todo.Push("");
        while (todo.TryPop(out var name))
        {
            ct.ThrowIfCancellationRequested();
            var path = Path.Combine(source, name);
            var stamp = Inspect(path, name);
            yield return stamp;
            if (!stamp.Directory) continue;
            foreach (var entry in Directory.EnumerateFileSystemEntries(path).Order(StringComparer.Ordinal))
            {
                ct.ThrowIfCancellationRequested();
                todo.Push(Path.Combine(name, Path.GetFileName(entry)));
            }
        }
    }

    internal static async Task<(int Count, long Bytes)> CopyThenRemoveAsync(string source, string destination, bool overwrite,
        IProgress<OperationProgress>? progress, PauseSignal? pause, CancellationToken ct)
    {
        // 不沿链接复制。枚举错误要抛出，不能把漏掉的文件当成已完成。
        var items = Snapshot(source, ct).ToArray();
        using var stage = new LocalStage(destination);
        long bytes = 0;
        foreach (var item in items)
        {
            ct.ThrowIfCancellationRequested();
            if (pause is not null) await pause.WaitAsync(ct).ConfigureAwait(false);
            var from = Path.Combine(source, item.Name);
            var into = Path.Combine(stage.Payload, item.Name);
            if (item.Directory)
            {
                Directory.CreateDirectory(into);
                continue;
            }
            if (Inspect(from, item.Name) != item) throw new IOException($"Source changed: {from}");
            await Task.Run(() => CopyFile(from, into, progress, pause, ct), ct).ConfigureAwait(false);
            if (new FileInfo(into).Length != item.Length) throw new IOException($"Incomplete copy: {from}");
            bytes += item.Length;
            progress?.Report(ReportFile(from, item.Length, item.Length));
        }
        foreach (var item in Enumerable.Reverse(items).Where(x => x.Directory))
            Directory.SetLastWriteTimeUtc(Path.Combine(stage.Payload, item.Name), item.Modified);
        if (!items.SequenceEqual(Snapshot(source, ct))) throw new IOException("Source changed during transfer.");
        ct.ThrowIfCancellationRequested();
        if (pause is not null) await pause.WaitAsync(ct).ConfigureAwait(false);
        stage.Publish(overwrite);
        // 已经发布的副本必须保留。只移除清单中未变化的文件以及空目录，绝不递归删除后来添加的内容。
        foreach (var item in Enumerable.Reverse(items))
        {
            var path = Path.Combine(source, item.Name);
            if (item.Directory) Directory.Delete(path, recursive: false);
            else
            {
                if (Inspect(path, item.Name) != item) throw new IOException($"Source changed after copy: {path}");
                File.Delete(path);
            }
        }
        return (items.Length, bytes);
    }

    private static OperationProgress ReportFile(string path, long completed, long total)
    {
        var name = Path.GetFileName(path);
        return new OperationProgress(completed, total, $"copying {name}") { ItemName = name };
    }

    private static void CopyFile(string from, string into, IProgress<OperationProgress>? progress,
        PauseSignal? pause, CancellationToken ct)
    {
        if (!OperatingSystem.IsWindows()) { File.Copy(from, into); return; }
        // 系统复制同时保留替代数据流和时间戳，并允许在大文件传输中响应取消。
        Exception? callbackError = null;
        var success = CopyFileExW(Extended(from), Extended(into), (size, completed, _, _, _, _, _, _, _) =>
        {
            // 原生回调在专用后台复制任务内同步等待，绝不跨 ABI 传播托管异常。
            try
            {
                if (ct.IsCancellationRequested) return 1u;
                if (completed > 0 && completed < size) progress?.Report(ReportFile(from, completed, size));
                if (pause?.IsPaused == true) pause.WaitAsync(ct).GetAwaiter().GetResult();
                return ct.IsCancellationRequested ? 1u : 0u;
            }
            catch (Exception ex)
            {
                callbackError = ex;
                return 1u;
            }
        }, IntPtr.Zero, IntPtr.Zero, 1);
        if (callbackError is not null) System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(callbackError);
        if (success) return;
        int code = Marshal.GetLastPInvokeError();
        ct.ThrowIfCancellationRequested();
        throw new IOException(new Win32Exception(code).Message);
    }

    private static string Extended(string path) => path.StartsWith(@"\\?\", StringComparison.Ordinal) ? path :
        path.StartsWith(@"\\", StringComparison.Ordinal) ? @"\\?\UNC\" + path[2..] : @"\\?\" + path;

    private delegate uint CopyCallback(long size, long completed, long streamSize, long streamCompleted, uint streamNumber,
        uint reason, IntPtr source, IntPtr destination, IntPtr data);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    private static extern bool MoveFileExW(string source, string destination, uint flags);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    private static extern bool CopyFileExW(string source, string destination, CopyCallback callback, IntPtr data, IntPtr cancel, uint flags);
}

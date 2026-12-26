using System.Text.Json;
using System.Text.Json.Serialization;

namespace OpenShell.Operations;

/// <summary>
/// 基于 JSON Lines 文件的 <see cref="IOperationJournal"/> 默认实现。Per ADR-0020 §5.
/// 持久化到 <c>~/.openshell/journal.jsonl</c> (JSON Lines, append-only)。
/// 容量上限 10000 条 FIFO; 启动时加载最近 1000 条到内存。
/// 写入采用 <see cref="FileStream"/> 独占写锁 (FileShare.None) 保证多窗口并发安全。
/// </summary>
public sealed class FileOperationJournal : IOperationJournal, IAsyncDisposable
{
    /// <summary>日志最大保留条数 (FIFO)。Per ADR-0020 §5.</summary>
    public const int MaxEntries = 10000;

    /// <summary>启动时加载到内存的最近条目数。Per ADR-0020 §5.</summary>
    public const int LoadOnStartupCount = 1000;

    private readonly string _path;
    private readonly object _lock = new();
    private readonly SemaphoreSlim _writeLock = new(1, 1);
    private List<OperationJournalEntry> _entries;
    private readonly JsonSerializerOptions _jsonOptions;

    /// <summary>新操作追加事件。订阅者 (如 IUndoService) 据此清空本地 Redo 栈。Per ADR-0020 §8.</summary>
    public event EventHandler<OperationJournalEntry>? Appended;

    /// <summary>构造 FileOperationJournal。</summary>
    /// <param name="path">journal.jsonl 文件路径, 默认 <see cref="OpenShell.OpenShellPaths.Journal"/>。</param>
    public FileOperationJournal(string? path = null)
    {
        _path = path ?? OpenShell.OpenShellPaths.Journal;
        _jsonOptions = new JsonSerializerOptions
        {
            DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
            PropertyNameCaseInsensitive = true,
        };
        _entries = LoadRecent(LoadOnStartupCount);
    }

    /// <inheritdoc />
    public async ValueTask AppendAsync(OperationJournalEntry entry, CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(entry);

        await _writeLock.WaitAsync(cancellationToken).ConfigureAwait(false);
        try
        {
            await using var lease = await AcquireFileAsync(cancellationToken).ConfigureAwait(false);
            // 追加到文件 (append-only, 独占写锁)。
            var dir = Path.GetDirectoryName(_path);
            if (!string.IsNullOrEmpty(dir))
            {
                Directory.CreateDirectory(dir);
            }

            // FileShare.None 保证多窗口并发安全 (ADR-0020 §10)。
            await using var fs = new FileStream(_path, FileMode.Append, FileAccess.Write, FileShare.None,
                bufferSize: 8192, useAsync: true);
            await using var writer = new StreamWriter(fs);
            var line = JsonSerializer.Serialize(entry, _jsonOptions);
            await writer.WriteLineAsync(line.AsMemory(), cancellationToken).ConfigureAwait(false);
            await writer.FlushAsync(cancellationToken).ConfigureAwait(false);
            lock (_lock)
            {
                _entries.Add(entry);
                if (_entries.Count > MaxEntries) _entries.RemoveAt(0);
            }
        }
        finally
        {
            _writeLock.Release();
        }

        // 触发事件 (在锁外, 避免订阅者回调死锁)。
        Appended?.Invoke(this, entry);
    }

    /// <inheritdoc />
    public ValueTask<IReadOnlyList<OperationJournalEntry>> ReadRecentAsync(int count = 100, CancellationToken cancellationToken = default)
    {
        if (count <= 0) count = 100;

        lock (_lock)
        {
            if (_entries.Count <= count)
            {
                return ValueTask.FromResult<IReadOnlyList<OperationJournalEntry>>(_entries.ToList());
            }
            var skip = _entries.Count - count;
            return ValueTask.FromResult<IReadOnlyList<OperationJournalEntry>>(_entries.Skip(skip).ToList());
        }
    }

    /// <inheritdoc />
    public ValueTask MarkUndoneAsync(Guid entryId, CancellationToken cancellationToken = default)
        => ChangeAsync(list => Mark(list, entryId, true), cancellationToken);

    // 在最新磁盘快照中匹配，包括其他窗口移入回收区的文件。
    public ValueTask MarkRestoredAsync(Guid trashId, CancellationToken ct = default)
        => ChangeAsync(list =>
        {
            for (var i = 0; i < list.Count; i++)
                if (list[i].Restores(trashId)) list[i] = list[i] with { IsUndone = true };
        }, ct);

    public ValueTask MarkRedoneAsync(Guid entryId, CancellationToken cancellationToken = default)
        => ChangeAsync(list => Mark(list, entryId, false), cancellationToken);

    public ValueTask MarkRedoneAsync(OperationJournalEntry entry, CancellationToken cancellationToken = default)
        => ChangeAsync(list => Mark(list, entry.EntryId, false, entry), cancellationToken);

    private static void Mark(List<OperationJournalEntry> list, Guid id, bool undone, OperationJournalEntry? value = null)
    {
        var index = list.FindIndex(entry => entry.EntryId == id);
        if (index >= 0) list[index] = (value ?? list[index]) with { IsUndone = undone };
    }

    public ValueTask PurgeAsync(TimeSpan olderThan, CancellationToken cancellationToken = default)
    {
        var cutoff = DateTimeOffset.UtcNow - olderThan;
        return ChangeAsync(list => list.RemoveAll(e => e.Timestamp < cutoff || e.IsUndone), cancellationToken);
    }

    // 追加和替换都持有同一把跨进程锁。锁文件与日志分离，重命名不会使锁失效。
    private async Task<FileStream> AcquireFileAsync(CancellationToken ct)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(_path))!);
        for (var i = 0; ; i++)
        {
            ct.ThrowIfCancellationRequested();
            try { return new FileStream(_path + ".lock", FileMode.OpenOrCreate, FileAccess.ReadWrite, FileShare.None); }
            catch (IOException) when (i < 200) { await Task.Delay(15, ct).ConfigureAwait(false); }
        }
    }

    private async ValueTask ChangeAsync(Action<List<OperationJournalEntry>> change, CancellationToken ct)
    {
        await _writeLock.WaitAsync(ct).ConfigureAwait(false);
        try
        {
            await using var lease = await AcquireFileAsync(ct).ConfigureAwait(false);
            // 重新读取，避免较早打开的窗口抹掉之后追加的其他进程记录。
            var snapshot = LoadRecent(MaxEntries, strict: true);
            change(snapshot);
            var temp = _path + $".{Guid.NewGuid():N}.tmp";
            try
            {
                await using (var writer = new StreamWriter(temp, append: false))
                {
                    foreach (var entry in snapshot)
                        await writer.WriteLineAsync(JsonSerializer.Serialize(entry, _jsonOptions).AsMemory(), ct).ConfigureAwait(false);
                }
                ct.ThrowIfCancellationRequested();
                File.Move(temp, _path, overwrite: true);
                lock (_lock) _entries = snapshot;
            }
            finally { File.Delete(temp); }
        }
        finally { _writeLock.Release(); }
    }

    /// <summary>从 <c>journal.jsonl</c> 加载最近 <paramref name="count"/> 条记录到内存。损坏的行跳过。</summary>
    private List<OperationJournalEntry> LoadRecent(int count, bool strict = false)
    {
        var entries = new List<OperationJournalEntry>();
        if (!File.Exists(_path))
        {
            return entries;
        }

        try
        {
            // 读取全部行后取最后 count 条 (容量上限保证内存可控)。
            var lines = File.ReadAllLines(_path);
            var start = Math.Max(0, lines.Length - count);
            for (int i = start; i < lines.Length; i++)
            {
                var line = lines[i];
                if (string.IsNullOrWhiteSpace(line)) continue;
                try
                {
                    var entry = JsonSerializer.Deserialize<OperationJournalEntry>(line, _jsonOptions);
                    if (entry is not null)
                    {
                        entries.Add(entry);
                    }
                }
                catch (JsonException)
                {
                    // 跳过损坏的行, 继续解析后续记录。
                }
            }
        }
        catch (IOException) when (!strict)
        {
            // 文件读取失败: 返回空列表, 不阻断启动。
        }
        catch (UnauthorizedAccessException) when (!strict)
        {
            // 权限不足: 返回空列表。
        }

        return entries;
    }

    public async ValueTask DisposeAsync()
    {
        // 变更已在各自操作中持久化。关闭时不能用旧窗口快照重写日志。
        await _writeLock.WaitAsync().ConfigureAwait(false);
        _writeLock.Dispose();
    }
}

namespace OpenShell.Operations;

/// <summary>
/// 异步暂停信号。Per ADR-0044 §8.
/// <para>
/// 基于 <see cref="TaskCompletionSource{TResult}"/> 实现: Pause 创建一个未完成的 TCS,
/// 操作循环通过 <see cref="WaitAsync"/> 阻塞等待; Resume 完成当前 TCS 释放阻塞。
/// 默认初始状态为 "非暂停" (已释放), 操作循环可直接通过。
/// </para>
/// <para>
/// 线程安全: 所有方法均通过锁保护内部 TCS 引用。Pause/Resume 可重入。
/// </para>
/// </summary>
public sealed class PauseSignal
{
    private readonly object _lock = new();
    private TaskCompletionSource<bool> _tcs = NewCompletedTcs();

    /// <summary>当前是否处于暂停状态 (操作循环应阻塞等待)。</summary>
    public bool IsPaused
    {
        get
        {
            lock (_lock) return !_tcs.Task.IsCompleted;
        }
    }

    /// <summary>设为暂停: 后续 WaitAsync 将阻塞直到 Resume。</summary>
    public void Pause()
    {
        lock (_lock)
        {
            if (!_tcs.Task.IsCompleted) return;   // 已暂停, 幂等
            _tcs = new TaskCompletionSource<bool>(
                TaskCreationOptions.RunContinuationsAsynchronously);
        }
    }

    /// <summary>恢复: 释放当前阻塞的 WaitAsync。</summary>
    public void Resume()
    {
        lock (_lock)
        {
            if (_tcs.Task.IsCompleted) return;     // 未暂停, 幂等
            _tcs.TrySetResult(true);
        }
    }

    /// <summary>
    /// 等待直到非暂停或取消。Per ADR-0044 §8: 操作循环在每个检查点调用此方法。
    /// 若未暂停 (TCS 已完成) 立即返回; 否则阻塞直到 Resume 或 ct 取消。
    /// </summary>
    public Task WaitAsync(CancellationToken ct)
    {
        ct.ThrowIfCancellationRequested();
        lock (_lock) return _tcs.Task.WaitAsync(ct);
    }

    private static TaskCompletionSource<bool> NewCompletedTcs()
    {
        var tcs = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously);
        tcs.TrySetResult(true);
        return tcs;
    }
}

using System.Text.Json;
using System.Threading.Channels;
using OpenShell.Operations;

namespace OpenShell.Cli.Host;

internal sealed partial class DesktopBridge
{
    private sealed class PendingRequest(Request request) : IDisposable
    {
        private readonly CancellationTokenSource _source = new();
        public CancellationToken Token => _source.Token;
        public TransferProgress? Transfer { get; } = request.Progress && request.Op is "copy" or "move" or "compress" or "extract"
            ? new TransferProgress(request.Paused) : null;

        public async Task CancelAsync()
        {
            try { await _source.CancelAsync(); }
            catch (ObjectDisposedException) { /* 完成与取消同时到达，保留已完成的结果。 */ }
        }

        public void Dispose() => _source.Dispose();
    }

    private sealed record Update(long Completed, long? Total, string Name, bool Paused);

    // 传输线程和控制线程都能报告进度。仅保留最新值，并由唯一的异步输出任务写入请求流。
    private sealed class TransferProgress : IProgress<OperationProgress>
    {
        private readonly object _gate = new();
        private readonly Channel<Update> _updates = Channel.CreateBounded<Update>(new BoundedChannelOptions(1)
        {
            SingleReader = true, FullMode = BoundedChannelFullMode.DropOldest
        });
        private Update _current = new(0, null, "", false);
        private long _lastTick;
        public PauseSignal Pause { get; } = new();

        public TransferProgress(bool paused)
        {
            if (paused) SetPaused(true);
        }

        public void SetPaused(bool paused)
        {
            lock (_gate)
            {
                if (paused) Pause.Pause();
                else Pause.Resume();
                _current = _current with { Paused = paused };
                _updates.Writer.TryWrite(_current);
            }
        }

        public void Report(OperationProgress progress)
        {
            // 结束帧另含整个请求的总字节数。此处只展示当前文件，避免混用文件与目录的进度。
            if (progress.IsCompleted || progress.ItemName is null) return;
            lock (_gate)
            {
                var now = Environment.TickCount64;
                if (_current.Name.Length != 0 && now - _lastTick < 80) return;
                _current = new Update(progress.Completed, progress.Total, progress.ItemName, Pause.IsPaused);
                _lastTick = now;
                _updates.Writer.TryWrite(_current);
            }
        }

        public void Complete() => _updates.Writer.TryComplete();

        public async Task WriteAsync(long id, StreamWriter output)
        {
            await foreach (var progress in _updates.Reader.ReadAllAsync())
                await output.WriteLineAsync(JsonSerializer.Serialize(new { id, ok = true, progress }, Json));
        }
    }

    private async Task<object> TransferAsync(Request request, TransferProgress transfer,
        StreamWriter output, CancellationToken ct)
    {
        var frames = transfer.WriteAsync(request.Id, output);
        try
        {
            return await MutateAsync(request, ct, transfer);
        }
        finally
        {
            transfer.Complete();
            // 最终结果一定排在该请求的所有进度帧之后。
            await frames;
        }
    }
}

using FluentAssertions;
using OpenShell;
using OpenShell.Commands;
using OpenShell.Commands.Builtins;
using OpenShell.Errors;
using OpenShell.Items;
using OpenShell.Operations;
using OpenShell.Paths;
using OpenShell.Providers;
using Xunit;

namespace OpenShell.Core.Tests.Commands;

/// <summary>
/// <c>Wait-Process</c> unit tests. Per ADR-0048 §7.4.
/// 验证等待进程退出、参数缺失写错误、超时机制、-Id / -Name 过滤。
/// </summary>
public class WaitProcessCommandTests
{
    [Fact]
    public async Task Execute_NoIdOrName_WritesInvalidArgument()
    {
        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args();
        var ctx = TestCtx();

        var results = new List<IItem>();
        await foreach (var item in cmd.ExecuteAsync(args, ctx, default))
            results.Add(item);

        results.Should().BeEmpty();
        ctx.Errors!.LastError.Should().NotBeNull();
        ctx.Errors!.LastError!.Category.Should().Be(ErrorCategory.InvalidArgument);
        ctx.Errors!.LastError!.Operation.Should().Be("wait-process");
    }

    [Fact]
    public async Task Execute_WaitsForExitedProcess()
    {
        // 启动一个短时进程，等它退出，再调用 Wait-Process（通过 PID）。
        using var child = await IsolatedCommandProcess.StartAsync(shortLived: true);
        var proc = child.Child;
        // 等进程退出。
        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));

        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args(Id: new[] { proc.Id });
        var ctx = TestCtx();

        // 已退出的进程，Wait-Process 应立即返回。
        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }
    }

    [Fact]
    public async Task Execute_Timeout_WritesOperationTimeout()
    {
        // 启动一个长期进程，设超时为 2 秒，应在超时后写错误。
        // Timeout=2（而非 1）给进程更多稳定时间，避免并行测试负载下的 flaky 失败。
        using var child = await IsolatedCommandProcess.StartAsync();
        var proc = child.Child;
        proc.HasExited.Should().BeFalse();

        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args(Id: new[] { proc.Id }, Timeout: 2);
        var ctx = TestCtx();

        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }

        // 应写 OperationTimeout 错误。
        ctx.Errors!.LastError.Should().NotBeNull();
        ctx.Errors!.LastError!.Category.Should().Be(ErrorCategory.OperationTimeout);
        ctx.Errors!.LastError!.Message.Should().Contain("did not exit");
    }

    [Fact]
    public async Task Execute_NonExistentId_SilentlyIgnored()
    {
        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args(Id: new[] { int.MaxValue });
        var ctx = TestCtx();

        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }

        // 不存在的 PID 跳过，无错误。
        ctx.Errors!.LastError.Should().BeNull();
    }

    [Fact]
    public async Task Execute_ByName_WaitsForExit()
    {
        using var child = await IsolatedCommandProcess.StartAsync(shortLived: true);
        var proc = child.Child;
        var name = child.OwnedName();

        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args(Name: new[] { name }, Timeout: 5);
        var ctx = TestCtx();

        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }

        proc.HasExited.Should().BeTrue();
        ctx.Errors!.LastError.Should().BeNull();
    }

    [Fact]
    public async Task Execute_AlreadyExited_DoesNotTimeout()
    {
        using var child = await IsolatedCommandProcess.StartAsync(shortLived: true);
        var proc = child.Child;
        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));

        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args(Id: new[] { proc.Id }, Timeout: 1);
        var ctx = TestCtx();

        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }

        // 已退出 → 不会超时。
        ctx.Errors!.LastError.Should().BeNull();
    }

    [Fact]
    public async Task Execute_MultipleIds_AllWaited()
    {
        using var first = await IsolatedCommandProcess.StartAsync(shortLived: true);
        using var second = await IsolatedCommandProcess.StartAsync(shortLived: true);
        var p1 = first.Child;
        var p2 = second.Child;
        await p1.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
        await p2.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));

        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args(Id: new[] { p1.Id, p2.Id });
        var ctx = TestCtx();

        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }

        ctx.Errors!.LastError.Should().BeNull();
    }

    [Fact]
    public async Task Execute_NoTimeout_WaitsIndefinitelyForExited()
    {
        using var child = await IsolatedCommandProcess.StartAsync(shortLived: true);
        var proc = child.Child;
        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));

        var cmd = new WaitProcessCommand();
        var args = new WaitProcessCommand.Args(Id: new[] { proc.Id });
        var ctx = TestCtx();

        // 无 -Timeout → 已退出立即返回。
        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }
    }

    private static CommandContext TestCtx()
    {
        return new CommandContext
        {
            Providers = new ProviderRegistry(),
            Commands = new CommandRegistry(),
            Host = new NopHost(),
            CurrentLocation = ItemPath.Parse("fs::/"),
            Errors = new InMemoryErrorStream(),
        };
    }

    private sealed class NopHost : OpenShell.IHost
    {
        public HostKind Kind => HostKind.Cli;
        public ItemPath CurrentLocation { get; set; } = ItemPath.Parse("fs::/");
        public IObservable<IReadOnlyList<IItem>> Selection => new EmptyObs<IReadOnlyList<IItem>>();
        public IProgress<OperationProgress> Progress => new Progress<OperationProgress>(_ => { });
        public IServiceProvider Services => new EmptyServiceProvider();
        public Task WriteOutputLineAsync(string line, CancellationToken cancellationToken = default) => Task.CompletedTask;
        public Task WriteItemsAsync(IAsyncEnumerable<IItem> items, CancellationToken cancellationToken = default) => Task.CompletedTask;
    }

    private sealed class EmptyObs<T> : IObservable<T>
    {
        public IDisposable Subscribe(IObserver<T> observer) { observer.OnCompleted(); return new Disp(); }
    }

    private sealed class Disp : IDisposable { public void Dispose() { } }

    private sealed class EmptyServiceProvider : IServiceProvider
    {
        public object? GetService(Type serviceType) => null;
    }
}

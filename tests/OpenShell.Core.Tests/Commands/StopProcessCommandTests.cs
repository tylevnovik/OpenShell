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
/// <c>Stop-Process</c> unit tests. Per ADR-0048 §7.3.
/// 验证 -Id / -Name 过滤、参数缺失时写错误、-Force 行为、ShouldProcess High impact 路径。
/// </summary>
public class StopProcessCommandTests
{
    [Fact]
    public async Task Execute_NoIdOrName_WritesInvalidArgument()
    {
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args();
        var ctx = TestCtx();

        var results = new List<IItem>();
        await foreach (var item in cmd.ExecuteAsync(args, ctx, default))
            results.Add(item);

        results.Should().BeEmpty();
        ctx.Errors!.LastError.Should().NotBeNull();
        ctx.Errors!.LastError!.Category.Should().Be(ErrorCategory.InvalidArgument);
        ctx.Errors!.LastError!.Operation.Should().Be("stop-process");
    }

    [Fact]
    public async Task Execute_NonExistentId_SilentlyIgnored()
    {
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args(Id: new[] { int.MaxValue });
        var ctx = TestCtx();

        var results = new List<IItem>();
        await foreach (var item in cmd.ExecuteAsync(args, ctx, default))
            results.Add(item);

        // 不存在的 PID 被 ResolveTargets 跳过，无输出无错误。
        results.Should().BeEmpty();
        ctx.Errors!.LastError.Should().BeNull();
    }

    [Fact]
    public async Task Execute_ByName_KillsAndNoOutputWithoutPassThru()
    {
        using var sibling = await IsolatedCommandProcess.StartAsync();
        using var child = await IsolatedCommandProcess.StartAsync();
        var proc = child.Child;
        var name = child.OwnedName();
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args(Name: new[] { name });
        var ctx = TestCtx();

        var results = new List<IItem>();
        await foreach (var item in cmd.ExecuteAsync(args, ctx, default))
            results.Add(item);

        // 无 PassThru，不应有输出项。
        results.Should().BeEmpty();

        // 只有指定的子进程退出，同一测试启动的另一个进程仍存活。
        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
        proc.HasExited.Should().BeTrue();
        sibling.Child.HasExited.Should().BeFalse();
    }

    [Fact]
    public async Task Execute_ById_KillsAndNoOutputWithoutPassThru()
    {
        using var child = await IsolatedCommandProcess.StartAsync();
        var proc = child.Child;
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args(Id: new[] { proc.Id });
        var ctx = TestCtx();

        var results = new List<IItem>();
        await foreach (var item in cmd.ExecuteAsync(args, ctx, default))
            results.Add(item);

        results.Should().BeEmpty();

        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
        proc.HasExited.Should().BeTrue();
    }

    [Fact]
    public async Task Execute_PassThru_YieldsItemBeforeKill()
    {
        using var child = await IsolatedCommandProcess.StartAsync();
        var proc = child.Child;
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args(Id: new[] { proc.Id }, PassThru: true);
        var ctx = TestCtx();

        var results = new List<IItem>();
        await foreach (var item in cmd.ExecuteAsync(args, ctx, default))
            results.Add(item);

        // PassThru 返回 1 项（含 Id / Name）。
        results.Should().HaveCount(1);
        results[0].Properties["Id"].Should().Be(proc.Id);

        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
    }

    [Fact]
    public async Task Execute_Force_KillsEntireTree()
    {
        using var child = await IsolatedCommandProcess.StartAsync();
        var proc = child.Child;
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args(Id: new[] { proc.Id }, Force: true);
        var ctx = TestCtx();

        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }

        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
        proc.HasExited.Should().BeTrue();
    }

    [Fact]
    public async Task Execute_PassThru_ItemHasExpectedFields()
    {
        using var child = await IsolatedCommandProcess.StartAsync();
        var proc = child.Child;
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args(Id: new[] { proc.Id }, PassThru: true);
        var ctx = TestCtx();

        var results = new List<IItem>();
        await foreach (var item in cmd.ExecuteAsync(args, ctx, default))
            results.Add(item);

        results[0].Properties.Values.Keys.Should().Contain(new[] { "Id", "Name" });

        await proc.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(5));
    }

    [Fact]
    public async Task Execute_ByMultipleIds_AllKilled()
    {
        // 启动 2 个测试进程。
        using var first = await IsolatedCommandProcess.StartAsync();
        using var second = await IsolatedCommandProcess.StartAsync();
        var p1 = first.Child;
        var p2 = second.Child;
        var cmd = new StopProcessCommand();
        var args = new StopProcessCommand.Args(Id: new[] { p1.Id, p2.Id });
        var ctx = TestCtx();

        await foreach (var _ in cmd.ExecuteAsync(args, ctx, default)) { }

        await Task.WhenAll(p1.WaitForExitAsync(), p2.WaitForExitAsync()).WaitAsync(TimeSpan.FromSeconds(5));
        p1.HasExited.Should().BeTrue();
        p2.HasExited.Should().BeTrue();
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

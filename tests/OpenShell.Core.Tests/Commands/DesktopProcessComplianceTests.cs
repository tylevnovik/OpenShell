using Xunit;

namespace OpenShell.Core.Tests.Commands;

public sealed class DesktopProcessComplianceTests
{
    [Fact]
    public async Task WorkerSignalsReadinessAndExitsSuccessfully()
    {
        using var worker = await IsolatedCommandProcess.StartAsync(shortLived: true);
        Assert.True(worker.Child.StartInfo.RedirectStandardOutput);
        Assert.False(worker.Child.HasExited);
        await worker.Child.WaitForExitAsync().WaitAsync(TimeSpan.FromSeconds(10));
        Assert.Equal(0, worker.Child.ExitCode);
    }

    [Fact]
    public async Task ProcessNamesAreUniqueAndOwned()
    {
        using var sibling = await IsolatedCommandProcess.StartAsync();
        string path;
        using (var target = await IsolatedCommandProcess.StartAsync())
        {
            path = target.Child.StartInfo.FileName;
            Assert.Matches("^osh[0-9a-f]{12}$", target.OwnedName());
            Assert.NotEqual(sibling.OwnedName(), target.OwnedName());
        }
        Assert.False(File.Exists(path));
        Assert.False(sibling.Child.HasExited);
        Assert.Equal(sibling.Name, sibling.OwnedName());
    }
}

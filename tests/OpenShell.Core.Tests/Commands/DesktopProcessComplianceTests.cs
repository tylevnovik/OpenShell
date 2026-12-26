using Xunit;

namespace OpenShell.Core.Tests.Commands;

public sealed class DesktopProcessComplianceTests
{
    [Fact]
    public void ProcessNamesAreUniqueAndOwned()
    {
        using var sibling = new IsolatedCommandProcess();
        string path;
        using (var target = new IsolatedCommandProcess())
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

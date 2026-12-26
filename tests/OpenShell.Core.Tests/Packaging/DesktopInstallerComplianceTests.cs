using FluentAssertions;
using NSubstitute;
using OpenShell.Packaging;
using OpenShell.Packaging.Installation;
using OpenShell.Packaging.Registry;
using OpenShell.Packaging.Signing;
using OpenShell.TestUtils;
using Xunit;

namespace OpenShell.Core.Tests.Packaging;

public sealed class DesktopInstallerComplianceTests
{
    [Fact]
    public async Task OverlappingDownloadsHaveIndependentLifetimes()
    {
        using var dir = new TempDir();
        var name = $"mock-{Guid.NewGuid():N}";
        var sources = new ProviderSourceRegistry(dir.GetFullPath("registries.toml"));
        sources.AddSource(new ProviderSource { Name = "test", Url = "https://example.invalid", Trusted = true });
        var client = Substitute.For<RegistryClient>();
        client.GetPackageAsync(Arg.Any<ProviderSource>(), name, Arg.Any<CancellationToken>())
            .Returns(new PackageInfo { Name = name, Latest = "1.0.0", Versions = [] });
        var destinations = new List<string>();
        var barrier = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);

        async Task<string> InterruptDownload(string path)
        {
            destinations.Add(path);
            if (destinations.Count == 2) barrier.SetResult();
            await barrier.Task.WaitAsync(TimeSpan.FromSeconds(5));
            if (destinations[0] != destinations[1]) File.WriteAllText(path, "incomplete");
            throw new IOException("interrupted");
        }

        client.DownloadPackageAsync(Arg.Any<ProviderSource>(), name, "1.0.0",
            Arg.Any<string>(), Arg.Any<CancellationToken>())
            .Returns(call => InterruptDownload(call.ArgAt<string>(3)));
        var installer = new ProviderInstaller(sources, client, new NullSignatureVerifier(),
            new PluginsConfig(dir.GetFullPath("config.toml")), providersDir: dir.CreateDirectory("providers"));

        async Task Attempt()
        {
            var error = await Assert.ThrowsAsync<IOException>(() => installer.InstallAsync(name));
            error.Message.Should().Be("interrupted");
        }
        await Task.WhenAll(Attempt(), Attempt());
        destinations.Should().HaveCount(2).And.OnlyHaveUniqueItems();
        destinations.Should().OnlyContain(path => !File.Exists(path));
    }
}

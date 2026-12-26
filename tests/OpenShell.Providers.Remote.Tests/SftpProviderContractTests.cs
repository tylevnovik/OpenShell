using FluentAssertions;
using OpenShell.Paths;
using OpenShell.Providers;
using OpenShell.Providers.Remote;
using OpenShell.TestUtils.Contract;
using Xunit;

namespace OpenShell.Providers.Remote.Tests;

/// <summary>
/// SftpProvider 契约测试。Per ADR-0019, ADR-0001, ADR-0033.
/// 继承 ProviderContractTests, 自动覆盖 Info / Capabilities / InitialiseAsync 契约。
/// 读取不存在路径的契约与 SftpIntegrationTests 共用环境变量及条件发现。
/// </summary>
public class SftpProviderContractTests : ProviderContractTests<SftpProvider>, IDisposable
{
    private readonly SftpProvider _provider = new(new ContractCredentials());

    protected override SftpProvider CreateProvider() => _provider;

    protected override ItemPath GetTestRoot()
    {
        // sftp::user@host:22/ — 路径合法, 但调用 GetItem/GetChildren 会因无凭据抛 SftpProviderException。
        return new ItemPath
        {
            Provider = "sftp",
            InternalPath = "alice@example.com:22/home/alice",
        };
    }

    // 仅两个只读契约接入真实服务器。取消契约仍使用没有匹配凭据的隔离地址。
    protected override ItemPath GetNonexistentPath()
    {
        var root = Environment.GetEnvironmentVariable("OPENSHELL_TEST_SFTP_ROOT")?.Trim('/') ?? "";
        return new ItemPath("sftp", $"{SftpTestEnv.User}@{SftpTestEnv.Host}:{SftpTestEnv.Port}/{root}")
            .Combine("__definitely_not_exists__" + Guid.NewGuid().ToString("N"));
    }

    [SftpIntegrationFact]
    public override Task GetItemAsync_Nonexistent_ReturnsNull() =>
        base.GetItemAsync_Nonexistent_ReturnsNull();

    [SftpIntegrationFact]
    public override Task GetChildrenAsync_Nonexistent_ReturnsEmpty() =>
        base.GetChildrenAsync_Nonexistent_ReturnsEmpty();

    [Fact]
    public void Info_Name_IsSftp()
    {
        _provider.Info.Name.Should().Be("sftp");
    }

    [Fact]
    public void Info_Version_IsSemVerCompatible()
    {
        _provider.Info.Version.Should().NotBeNull();
        _provider.Info.Version!.Major.Should().BeGreaterThanOrEqualTo(0);
    }

    [Fact]
    public void Capabilities_DoNotIncludeSecurityOrDrive()
    {
        // ADR-0019 §1: SFTP provider 不实现 ISecurityProvider / IDriveProvider。
        _provider.Capabilities.Should().NotContain(ProviderCapability.Security);
        _provider.Capabilities.Should().NotContain(ProviderCapability.Drive);
    }

    [Fact]
    public void Capabilities_IncludeItemContainerNavigationContentContentWriteProperty()
    {
        // ADR-0019 §1: 6 项能力, 与实现的接口一一对应。
        _provider.Capabilities.Should().Contain(ProviderCapability.Item);
        _provider.Capabilities.Should().Contain(ProviderCapability.Container);
        _provider.Capabilities.Should().Contain(ProviderCapability.Navigation);
        _provider.Capabilities.Should().Contain(ProviderCapability.Content);
        _provider.Capabilities.Should().Contain(ProviderCapability.ContentWrite);
        _provider.Capabilities.Should().Contain(ProviderCapability.Property);
    }

    public void Dispose()
    {
        _provider.Dispose();
    }

    private sealed class ContractCredentials : ICredentialProvider
    {
        public SftpCredentials? GetCredentials(string host, string user) =>
            SftpTestEnv.IsConfigured && host == SftpTestEnv.Host && user == SftpTestEnv.User
                ? new SftpCredentials { Host = host, User = user, Port = SftpTestEnv.Port, Password = SftpTestEnv.Password! }
                : null;
    }
}

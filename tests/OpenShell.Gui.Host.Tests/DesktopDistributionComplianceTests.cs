using System.Buffers.Binary;
using System.Reflection;
using System.Reflection.PortableExecutable;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Xml.Linq;
using Xunit;

namespace OpenShell.Gui.Host.Tests;

public sealed class DesktopDistributionComplianceTests
{
    private static DirectoryInfo RepositoryRoot()
    {
        var current = new DirectoryInfo(AppContext.BaseDirectory);
        while (current is not null && !File.Exists(Path.Combine(current.FullName, "OpenShell.slnx")))
            current = current.Parent;
        Assert.NotNull(current);
        return current;
    }

    [Fact]
    public void CargoDiagnosticsUseUtf8()
    {
        // Windows 默认 OEM 代码页可能截断或破坏 Cargo 日志里的本地路径。
        string path = Path.Combine(RepositoryRoot().FullName, "src", "OpenShell.Gui.Host", "OpenShell.Gui.Host.csproj");
        var command = Assert.Single(XDocument.Load(path).Descendants("Exec"),
            element => ((string?)element.Attribute("Command"))?.StartsWith("cargo build", StringComparison.Ordinal) == true);
        foreach (string stream in new[] { "StdOutEncoding", "StdErrEncoding" })
            Assert.Equal("utf-8", (string?)command.Attribute(stream), ignoreCase: true);
    }

    [Fact]
    public void NativeIconUsesPortableResourceAndSevenSizes()
    {
        var root = RepositoryRoot();
        // RC 按系统代码页解析资源脚本。脚本中只允许引用输出目录中的相对文件名。
        var script = Path.Combine(root.FullName, "src", "OpenShell.Desktop", "assets", "openshell.rc");
        string directive = Assert.Single(File.ReadLines(script), line => line.Contains(" ICON "));
        Assert.Matches(@"^\s*\d+\s+ICON\s+""openshell\.ico""\s*$", directive);
        if (!OperatingSystem.IsWindows() || RuntimeInformation.ProcessArchitecture != Architecture.X64) return;

        // 直接检查已链接到原生可执行文件资源节的 PNG，防止只生成 .ico 而遗漏链接。
        string configuration = Assembly.GetExecutingAssembly().GetCustomAttribute<AssemblyConfigurationAttribute>()!.Configuration;
        using var source = File.OpenRead(Path.Combine(root.FullName, "artifacts", "bin", "OpenShell", configuration, "openshell-gui.exe"));
        using var pe = new PEReader(source);
        var directory = pe.PEHeaders.PEHeader!.ResourceTableDirectory;
        Assert.True(directory.Size > 0);
        var resources = pe.GetSectionData(directory.RelativeVirtualAddress).GetContent(0, directory.Size).AsSpan();
        ReadOnlySpan<byte> png = [137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82];
        var sizes = new HashSet<int>();
        int offset;
        while ((offset = resources.IndexOf(png)) >= 0)
        {
            resources = resources[(offset + png.Length)..];
            int width = BinaryPrimitives.ReadInt32BigEndian(resources);
            int height = BinaryPrimitives.ReadInt32BigEndian(resources[4..]);
            if (width == height) sizes.Add(width);
        }
        Assert.Equal(new[] { 16, 24, 32, 48, 64, 128, 256 }, sizes.Order());
    }

    [Fact]
    public void DefaultDesktopHostAndCommandEngineAreSideBySide()
    {
        var current = RepositoryRoot();
        string configuration = Assembly.GetExecutingAssembly().GetCustomAttribute<AssemblyConfigurationAttribute>()!.Configuration;
        string output = Path.Combine(current.FullName, "artifacts", "bin", "OpenShell", configuration);
        string suffix = OperatingSystem.IsWindows() ? ".exe" : "";
        string gui = Path.Combine(output, "openshell-gui" + suffix);
        Assert.True(File.Exists(Path.Combine(output, "openshell-cli" + suffix)));
        Assert.True(File.Exists(gui), gui);
        if (!OperatingSystem.IsWindows() || RuntimeInformation.ProcessArchitecture != Architecture.X64) return;

        // 使用构建时 Cargo 可执行文件的收据。之后单独构建 capture 特性不会污染发布入口。
        var receipt = Path.Combine(output, "openshell-gui.native.sha256");
        Assert.True(File.Exists(receipt), "Windows x64 must install the Rust desktop.");
        using var source = File.OpenRead(gui);
        Assert.Equal(File.ReadAllText(receipt).Trim(), Convert.ToHexString(SHA256.HashData(source)), ignoreCase: true);
        source.Position = 0;
        using var pe = new PEReader(source);
        Assert.False(pe.HasMetadata);
        Assert.Equal(Subsystem.WindowsGui, pe.PEHeaders.PEHeader!.Subsystem);
    }
}

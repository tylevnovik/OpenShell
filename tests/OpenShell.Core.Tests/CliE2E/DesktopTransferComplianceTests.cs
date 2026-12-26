using System.Diagnostics;
using System.Text;
using System.Text.Json;
using FluentAssertions;
using OpenShell.TestUtils;
using Xunit;

namespace OpenShell.Core.Tests.CliE2E;

/// <summary>真实子进程，专用用户目录，所有操作均为合成文件和离线元数据。</summary>
public sealed class DesktopTransferComplianceTests
{
    private static void Configure(TempDir home) => home.CreateFile("sftp-credentials.json", """
        [{"host":"remote.invalid","user":"demo","port":2022,"privateKeyPath":"never-display-private-key"},
         {"host":"unsafe.invalid","user":"name:never-display-inline","port":22}]
        """);

    [Fact]
    public async Task SftpUsesIsolatedHome()
    {
        using var home = new TempDir();
        Configure(home);
        var result = await CliProcessRunner.RunCommandAsync("Get-SftpCredential", openShellHome: home.FullPath);
        result.ExitCode.Should().Be(0, result.Stderr);
        result.Stdout.Should().Contain("remote.invalid");
    }

    [Fact]
    public async Task BridgeListsSafeEndpoints()
    {
        using var home = new TempDir();
        Configure(home);
        var result = await CliProcessRunner.RunAsync(["--desktop-bridge"], openShellHome: home.FullPath,
            standardInput: "{\"id\":1,\"op\":\"endpoints\"}\n");
        result.ExitCode.Should().Be(0);
        result.Stdout.Should().NotContain("never-display").And.NotContain("privateKey").And.NotContain("password");
        using var reply = JsonDocument.Parse(result.Stdout);
        reply.RootElement.GetProperty("data").GetProperty("endpoints").EnumerateArray()
            .Select(x => x.GetString()).Should().Equal("sftp::demo@remote.invalid:2022/");
    }

    [Fact]
    public async Task BridgeTransferControls()
    {
        using var root = new TempDir();
        using var home = new TempDir();
        var source = root.CreateFile("传输.txt", new string('A', 256 * 1024));
        var destination = root.GetFullPath("result.txt");
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(20));
        var args = new ProcessStartInfo(CliProcessRunner.ResolveCliExePath(), "--desktop-bridge")
        {
            WorkingDirectory = root.FullPath, UseShellExecute = false, CreateNoWindow = true,
            StandardInputEncoding = new UTF8Encoding(false), StandardOutputEncoding = Encoding.UTF8,
            RedirectStandardInput = true, RedirectStandardOutput = true
        };
        args.Environment["OPENSHELL_HOME"] = home.FullPath;
        using var process = Process.Start(args)!;
        async Task Send(object message) => await process.StandardInput.WriteLineAsync(JsonSerializer.Serialize(message));
        async Task<JsonElement> Read(int id)
        {
            var line = await process.StandardOutput.ReadLineAsync(timeout.Token);
            var frame = JsonSerializer.Deserialize<JsonElement>(line!);
            frame.GetProperty("id").GetInt32().Should().Be(id, line);
            return frame;
        }
        async Task StartPaused(int id, string op)
        {
            await Send(new { id, op, path = source, destination, progress = true, paused = true });
            (await Read(id)).GetProperty("progress").GetProperty("paused").GetBoolean().Should().BeTrue();
            File.Exists(destination).Should().BeFalse();
        }
        try
        {
            await StartPaused(1, "copy");
            await Send(new { id = 1, op = "resume" });
            var sawBytes = false;
            JsonElement reply;
            while ((reply = await Read(1)).TryGetProperty("progress", out var progress))
            {
                if (progress.GetProperty("completed").GetInt64() <= 0) continue;
                progress.GetProperty("total").GetInt64().Should().Be(256 * 1024);
                progress.GetProperty("name").GetString().Should().Be("传输.txt");
                sawBytes = true;
            }
            sawBytes.Should().BeTrue();
            reply.GetProperty("ok").GetBoolean().Should().BeTrue();
            reply.GetProperty("canUndo").GetBoolean().Should().BeTrue();
            File.ReadAllText(destination).Should().Be(File.ReadAllText(source));
            await Send(new { id = 2, op = "undo" });
            (await Read(2)).GetProperty("ok").GetBoolean().Should().BeTrue();
            File.Exists(destination).Should().BeFalse();

            await StartPaused(3, "move");
            await Send(new { id = 3, op = "cancel" });
            (await Read(3)).GetProperty("cancelled").GetBoolean().Should().BeTrue();
            File.Exists(destination).Should().BeFalse();
            File.Exists(source).Should().BeTrue();

            await StartPaused(4, "copy");
            process.StandardInput.Close();
            (await Read(4)).GetProperty("cancelled").GetBoolean().Should().BeTrue();
            await process.WaitForExitAsync(timeout.Token);
            process.ExitCode.Should().Be(0);
            File.Exists(destination).Should().BeFalse();
        }
        finally
        {
            if (!process.HasExited)
            {
                process.Kill(entireProcessTree: true);
                await process.WaitForExitAsync();
            }
        }
    }
}

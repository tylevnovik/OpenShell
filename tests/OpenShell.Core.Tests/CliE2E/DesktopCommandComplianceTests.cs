using System.Text.Json;
using FluentAssertions;
using OpenShell.TestUtils;
using Xunit;

namespace OpenShell.Core.Tests.CliE2E;

public sealed class DesktopCommandComplianceTests
{
    [Fact]
    public async Task QuotedArchiveNamesAreOneArgument()
    {
        using var temp = new TempDir();
        const string input = "O'Brien,  试验 $PWD.txt";
        temp.CreateFile(input, "ok");
        var result = await CliProcessRunner.RunCommandAsync(
            "Compress-Archive -Path 'O''Brien,  试验 $PWD.txt' -DestinationPath '数据 归档.ZIP'", temp.FullPath);
        result.ExitCode.Should().Be(0, result.Stderr);
        using var zip = System.IO.Compression.ZipFile.OpenRead(temp.GetFullPath("数据 归档.ZIP"));
        zip.Entries.Should().ContainSingle().Which.Name.Should().Be(input);
    }

    [Theory]
    [InlineData("Write-Output 'one | two > three ; four'", "one | two > three ; four")]
    [InlineData("echo 'a  |  b' | Select-Object -First 1", "a  |  b")]
    [InlineData("Write-Output '-test'", "-test")]
    [InlineData("Write-Output 'A, B'", "A, B")]
    [InlineData("Write-Output \"O'Brien\"", "O'Brien")]
    [InlineData("Write-Output 'O''Brien'", "O'Brien")]
    public async Task QuotedTextDoesNotBecomeAnOperator(string command, string expected)
    {
        using var temp = new TempDir();
        var result = await CliProcessRunner.RunCommandAsync(command, temp.FullPath);
        Directory.EnumerateFileSystemEntries(temp.FullPath).Should().BeEmpty();
        result.ExitCode.Should().Be(0, result.Stderr);
        result.Stdout.Should().Contain(expected);
    }

    [Fact]
    public async Task RedirectionUsesOneQuotedTarget()
    {
        using var temp = new TempDir();
        var result = await CliProcessRunner.RunCommandAsync("Write-Output 'a > b' > '一 份.txt'", temp.FullPath);
        result.ExitCode.Should().Be(0,result.Stderr);
        File.ReadAllText(temp.GetFullPath("一 份.txt")).Should().Contain("a > b");
        Directory.GetFiles(temp.FullPath).Should().ContainSingle();
    }

    [Fact]
    public async Task InvalidQuotesDoNotTruncateFiles()
    {
        using var temp = new TempDir();
        var keep = temp.CreateFile("keep", "keep");
        var result = await CliProcessRunner.RunCommandAsync("Write-Output 'bad > keep", temp.FullPath);
        result.ExitCode.Should().NotBe(0);
        File.ReadAllText(keep).Should().Be("keep");
    }

    [Fact]
    public async Task BridgeShellKeepsLanguageAndValues()
    {
        using var temp = new TempDir();
        string[] lines =
        [
            "#lang ps1", "Set-Variable example '海岸  观察,乙'", "$example", "Write-Output \"$example\"",
            "Write-Output '$example'", "$PWD", "Unknown-Command", "$?", "#lang osh", "Write-Output ready"
        ];
        var input = string.Concat(lines.Select((text, index) =>
            JsonSerializer.Serialize(new { id = index + 1, op = "command", text, path = temp.FullPath }) + "\n"));
        var result = await CliProcessRunner.RunAsync(["--desktop-bridge"], temp.FullPath, standardInput: input);
        result.ExitCode.Should().Be(0, result.Stderr);
        var data = result.Stdout.Split('\n', StringSplitOptions.RemoveEmptyEntries)
            .Select(line => JsonSerializer.Deserialize<JsonElement>(line).GetProperty("data")).ToArray();
        data.Should().HaveCount(lines.Length);
        string Output(int i) => data[i].GetProperty("output").GetString()!.Trim();
        data[0].GetProperty("language").GetString().Should().Be("ps1");
        Output(2).Should().Be("海岸  观察,乙");
        Output(3).Should().Contain("海岸  观察,乙");
        Output(4).Should().Contain("$example");
        Output(5).Replace('\\','/').Should().Contain(temp.FullPath.Replace('\\','/'));
        data[6].GetProperty("exitCode").GetInt32().Should().NotBe(0);
        Output(7).Should().BeEquivalentTo("False");
        data[8].GetProperty("language").GetString().Should().Be("osh");
        Output(9).Should().Contain("ready");
    }
}

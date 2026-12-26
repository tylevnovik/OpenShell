using System.Diagnostics;

namespace OpenShell.Core.Tests.Commands;

/// <summary>测试子进程不使用通用程序名。释放时只处理自己创建的进程和临时文件。</summary>
internal sealed class IsolatedCommandProcess : IDisposable
{
    private readonly DirectoryInfo _directory;
    private readonly string _path;
    public Process Child { get; }
    public string Name { get; }

    public IsolatedCommandProcess(bool shortLived = false)
    {
        // Linux 的进程短名可能只保留前 15 字节，在这个范围内保留随机部分。
        Name = "osh" + Guid.NewGuid().ToString("N")[..12];
        _directory = Directory.CreateTempSubdirectory("openshell-child-");
        _path = Path.Combine(_directory.FullName, Name + (OperatingSystem.IsWindows() ? ".exe" : ""));
        try
        {
            var start = new ProcessStartInfo(_path)
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                WorkingDirectory = _directory.FullName
            };
            if (OperatingSystem.IsWindows())
            {
                File.Copy(Path.Combine(Environment.SystemDirectory, "ping.exe"), _path);
                start.ArgumentList.Add("-n");
                start.ArgumentList.Add(shortLived ? "2" : "60");
                start.ArgumentList.Add("127.0.0.1");
            }
            else
            {
                File.Copy(File.Exists("/bin/sleep") ? "/bin/sleep" : "/usr/bin/sleep", _path);
                File.SetUnixFileMode(_path, UnixFileMode.UserRead | UnixFileMode.UserExecute);
                start.ArgumentList.Add(shortLived ? "1" : "60");
            }
            Child = Process.Start(start) ?? throw new InvalidOperationException("Cannot start test child.");
        }
        catch
        {
            File.Delete(_path);
            _directory.Delete();
            throw;
        }
    }

    // 按名操作前同时核实随机名称和 PID。查询结果不唯一时直接失败，绝不扩大目标。
    public string OwnedName()
    {
        if (Child.HasExited || Child.ProcessName != Name)
            throw new InvalidOperationException("Unexpected test process name or state.");
        var matches = Process.GetProcessesByName(Name);
        try
        {
            if (matches.Length != 1 || matches[0].Id != Child.Id)
                throw new InvalidOperationException("Test child is not the sole matching process.");
            return Name;
        }
        finally
        {
            foreach (var match in matches) match.Dispose();
        }
    }

    public void Dispose()
    {
        using (Child)
        {
            if (!Child.HasExited) Child.Kill();
            if (!Child.WaitForExit(5000)) throw new TimeoutException("Test child did not exit.");
        }
        // Windows 进程已退出时系统仍可能短暂持有映像文件，超出等待时间后保留清理错误。
        for (int attempt = 0; ; attempt++)
        {
            try
            {
                File.Delete(_path);
                _directory.Delete();
                return;
            }
            catch (Exception e) when (OperatingSystem.IsWindows() && attempt < 20
                && e is IOException or UnauthorizedAccessException)
            {
                Thread.Sleep(50);
            }
        }
    }
}

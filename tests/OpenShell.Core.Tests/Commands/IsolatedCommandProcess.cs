using System.Diagnostics;

namespace OpenShell.Core.Tests.Commands;

/// <summary>测试子进程不使用通用程序名。释放时只处理自己创建的进程和临时文件。</summary>
internal sealed class IsolatedCommandProcess : IDisposable
{
    private const string Host = "OpenShell.ProcessFixture";
    private static readonly string[] Companions = [Host + ".dll", Host + ".deps.json", Host + ".runtimeconfig.json"];
    private readonly DirectoryInfo _directory;
    private readonly string _path;
    public Process Child { get; }
    public string Name { get; }

    public static async Task<IsolatedCommandProcess> StartAsync(bool shortLived = false)
    {
        var worker = new IsolatedCommandProcess(shortLived);
        try
        {
            using var deadline = new CancellationTokenSource(TimeSpan.FromSeconds(15));
            var ready = await worker.Child.StandardOutput.ReadLineAsync(deadline.Token);
            if (!int.TryParse(ready, out int pid) || pid != worker.Child.Id || worker.Child.HasExited)
                throw new InvalidOperationException("Test child failed to confirm its own PID.");
            return worker;
        }
        catch
        {
            worker.Dispose();
            throw;
        }
    }

    private IsolatedCommandProcess(bool shortLived)
    {
        // Linux 的进程短名可能只保留前 15 字节，在这个范围内保留随机部分。
        Name = "osh" + Guid.NewGuid().ToString("N")[..12];
        _directory = Directory.CreateTempSubdirectory("openshell-child-");
        var extension = OperatingSystem.IsWindows() ? ".exe" : "";
        _path = Path.Combine(_directory.FullName, Name + extension);
        try
        {
            // 只重命名 SDK 生成的独立入口，保留它绑定的托管文件名，避免依赖宿主系统工具的分发方式。
            File.Copy(Path.Combine(AppContext.BaseDirectory, Host + extension), _path);
            foreach (var file in Companions)
                File.Copy(Path.Combine(AppContext.BaseDirectory, file), Path.Combine(_directory.FullName, file));
            if (!OperatingSystem.IsWindows())
                File.SetUnixFileMode(_path, UnixFileMode.UserRead | UnixFileMode.UserExecute);
            var start = new ProcessStartInfo(_path)
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                WorkingDirectory = _directory.FullName
            };
            start.ArgumentList.Add(shortLived ? "short" : "long");
            Child = Process.Start(start) ?? throw new InvalidOperationException("Cannot start test child.");
        }
        catch
        {
            RemoveFixture();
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
        RemoveFixture();
    }

    private void RemoveFixture()
    {
        // Windows 进程已退出时系统仍可能短暂持有映像文件，超出等待时间后保留清理错误。
        for (int attempt = 0; ; attempt++)
        {
            try
            {
                File.Delete(_path);
                foreach (var file in Companions) File.Delete(Path.Combine(_directory.FullName, file));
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

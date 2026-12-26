# 在临时 Win32 桌面测试正式窗口，不切换用户桌面，不发送键鼠事件。
[CmdletBinding()]
param(
    [string]$Directory,
    [switch]$ViaProject,
    [switch]$OpenFile,
    [ValidateSet('Release', 'Debug')][string]$Configuration = 'Debug'
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Windows PowerShell 7+ required.' }
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (-not $Directory) { $Directory = Join-Path $repo "artifacts/bin/OpenShell/$Configuration" }
$gui = (Resolve-Path -LiteralPath (Join-Path $Directory 'openshell-gui.exe')).Path
$cli = (Resolve-Path -LiteralPath (Join-Path $Directory 'openshell-cli.exe')).Path
if (-not ('DesktopSmoke' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Text;
using System.Runtime.InteropServices;

public static class DesktopSmoke {
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct Startup {
        public int size;
        public string reserved, desktop, title;
        public int x, y, w, h, charsX, charsY, fill, flags;
        public short show, reservedSize;
        public IntPtr extra, stdin, stdout, stderr;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Proc { public IntPtr process, thread; public int pid, tid; }
    delegate bool Inspect(IntPtr window, IntPtr param);

    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr CreateDesktop(string name, string device, IntPtr mode, uint flags, uint access, IntPtr attributes);
    [DllImport("user32.dll")] public static extern bool CloseDesktop(IntPtr desk);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool CreateProcess(string exe, StringBuilder args, IntPtr p, IntPtr t, bool inherit, uint flags, IntPtr env, string cwd, ref Startup si, out Proc pi);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desk, Inspect visit, IntPtr param);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int pid);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int count);
    [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern bool PostMessage(IntPtr window,uint msg,IntPtr w,IntPtr l);
    public static IntPtr Create(string name) {
        var handle=CreateDesktop(name,null,IntPtr.Zero,0,0x000001FF,IntPtr.Zero);
        if(handle==IntPtr.Zero) throw new Win32Exception();
        return handle;
    }
    public static int Start(string desk,string exe,string args,string cwd) {
        var info=new Startup{size=Marshal.SizeOf<Startup>(),desktop=desk};
        Proc pi;
        if(!CreateProcess(exe,new StringBuilder("\""+exe+"\" "+args),IntPtr.Zero,IntPtr.Zero,false,
            0x08000000,IntPtr.Zero,cwd,ref info,out pi)) throw new Win32Exception();
        CloseHandle(pi.thread); CloseHandle(pi.process);
        return pi.pid;
    }
    public static IntPtr Find(IntPtr desk,int target) {
        IntPtr found=IntPtr.Zero;
        EnumDesktopWindows(desk,(hwnd,param)=>{
            GetWindowThreadProcessId(hwnd,out int pid);
            if(pid!=target || !IsWindowVisible(hwnd)) return true;
            var text=new StringBuilder(256);
            GetWindowText(hwnd,text,text.Capacity);
            if(text.ToString()=="OpenShell") found=hwnd;
            return true;
        },IntPtr.Zero);
        return found;
    }
    public static bool Close(IntPtr hwnd) => PostMessage(hwnd,0x10,IntPtr.Zero,IntPtr.Zero);
}
'@
}

function Find-DesktopChild([int]$Parent, [string]$Image) {
    Get-CimInstance -ClassName Win32_Process -Filter "ParentProcessId=$Parent" |
        Where-Object { $_.ExecutablePath -eq $Image } | Select-Object -First 1 -ExpandProperty ProcessId
}
$prior = $env:OPENSHELL_HOME
$desktopName = 'OpenShellSmoke-' + [Guid]::NewGuid().ToString('N')
$desktop = [DesktopSmoke]::Create($desktopName)
$temp = [IO.Directory]::CreateTempSubdirectory('openshell-window-').FullName
$started = $null
$window = [IntPtr]::Zero
try {
    $env:OPENSHELL_HOME = Join-Path $temp 'state'
    $folder = (New-Item -ItemType Directory -Path (Join-Path $temp '隔离目录')).FullName
    $sample = Join-Path $folder '样本.md'
    Set-Content -LiteralPath $sample -Value 'OpenShell smoke test'
    $target = $folder
    if ($OpenFile) {
        $target = $sample
        $state = New-Item -ItemType Directory -Path (Join-Path $env:OPENSHELL_HOME 'desktop')
        $original = 'fs::' + $temp.Replace('\', '/')
        @{ tabs = @(@{ left = @{ path = $original } }) } | ConvertTo-Json -Depth 6 |
            Set-Content -LiteralPath (Join-Path $state.FullName 'smoke.json') -Encoding utf8NoBOM
    }
    $arguments = '--session smoke --dark --english "' + $target + '"'
    $image = $gui
    if ($ViaProject) {
        $image = (Get-Command dotnet -CommandType Application | Select-Object -First 1).Source
        $arguments = 'run --no-build -c ' + $Configuration + ' --project "' + (Join-Path $repo 'src/OpenShell.Gui.Host') + '" -- ' + $arguments
    }
    $id = [DesktopSmoke]::Start($desktopName, $image, $arguments, $temp)
    $started = [Diagnostics.Process]::GetProcessById($id)
    [void]$started.Handle
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $owner = if ($ViaProject) { $null } else { $id }
    while ($timer.Elapsed.TotalSeconds -lt 45) {
        if ($started.HasExited) { throw "Launcher exited unexpectedly ($($started.ExitCode))." }
        if (-not $owner) { $owner = Find-DesktopChild $id $gui }
        if ($owner) {
            $window = [DesktopSmoke]::Find($desktop, $owner)
            if ($window -ne [IntPtr]::Zero) {
                $engine = Find-DesktopChild $owner $cli
                if ($engine) { break }
            }
        }
        Start-Sleep -Milliseconds 130
    }
    if ($window -eq [IntPtr]::Zero -or -not $engine) { throw 'The native window and backend did not start.' }
    $backend = [Diagnostics.Process]::GetProcessById($engine)
    [void]$backend.Handle
    $native = Get-Process -Id $owner
    Start-Sleep -Milliseconds 1400
    if ($native.HasExited -or $backend.HasExited) { throw 'Exited during initialization.' }
    if (-not [DesktopSmoke]::Close($window)) { throw 'Close message failed.' }
    if (-not $started.WaitForExit(15000)) { throw "Launcher did not exit." }
    Write-Output "Launcher exit code = $($started.ExitCode)"
    if ($started.ExitCode -ne 0) { throw "Launcher did not exit normally. Code $($started.ExitCode)" }
    if (-not $backend.WaitForExit(10000)) { throw 'The backend did not exit.' }
    $saved = Get-Content -LiteralPath (Join-Path $env:OPENSHELL_HOME 'desktop/smoke.json') -Raw | ConvertFrom-Json
    if ($OpenFile -and ($saved.tabs.Count -ne 2 -or $saved.tabs[0].left.path -ne $original -or $saved.active -ne 1)) {
        throw 'Opening a file did not preserve the previous tab.'
    }
    if ($saved.tabs[$saved.active].left.path -ne ('fs::' + $folder.Replace('\', '/')) -or
        -not $saved.preferences.english -or $saved.preferences.theme -ne 'dark') { throw 'Session verification failed.' }
    Write-Output "Verified $gui (dotnet run = $ViaProject, file = $OpenFile). Window, CLI, Unicode path, preferences and normal shutdown passed."
} finally {
    # 失败时也只停止本次启动的隔离测试树。
    if ($started -and -not $started.HasExited) {
        $started.Kill($true)
        [void]$started.WaitForExit(5000)
    }
    $env:OPENSHELL_HOME = $prior
    [void][DesktopSmoke]::CloseDesktop($desktop)
    $resolved = (Resolve-Path -LiteralPath $temp).Path
    $root = [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath([IO.Path]::GetTempPath()))
    if ((Split-Path -Parent $resolved) -ne $root -or (Split-Path -Leaf $resolved) -notlike 'openshell-window-*') {
        throw 'Unexpected temporary directory.'
    }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}

using Avalonia.Headless.XUnit;
using Xunit;

namespace OpenShell.Gui.ScreenshotTests;

public sealed class DesktopScreenshotComplianceTests
{
    [AvaloniaFact]
    public async Task FailedCaptureReachesTheTest()
    {
        // 唯一且不存在的目录确保保存失败。不允许任务在捕获完成之前返回成功。
        var missing = Path.Combine(Path.GetTempPath(), $"openshell-missing-{Guid.NewGuid():N}", "screen.png");
        await Assert.ThrowsAsync<DirectoryNotFoundException>(() =>
            MainWindowScreenshotTests.CaptureAsync(800, 500, missing));
    }
}

using OpenShell.Items;
using OpenShell.Paths;
using SkiaSharp;

namespace OpenShell.Preview;

/// <summary>
/// 图片预览器。Per ADR-0030 §2。
/// 支持格式: PNG / JPEG / GIF / BMP / WEBP (per ADR-0030 §2)。
/// IH-009: 使用 <c>SkiaSharp</c> 解码上述全部格式,
/// 统一转码为 PNG 字节交给 GUI; SVG 仍需矢量渲染引擎, 显式返回 NotSupported。
/// 实现要点:
/// <list type="bullet">
///   <item>输入字节超过 <see cref="MaxInputBytes"/> 时不解码, 直接 NotSupported (防内存放大)。</item>
///   <item>解码后最长边超过 <see cref="MaxEdgePixels"/> 时按比例缩放为缩略图 (安全缩略)。</item>
///   <item>无法识别 / 损坏的文件返回 <see cref="PreviewViewModel.NotSupported"/> 并附原因, 不抛异常。</item>
/// </list>
/// </summary>
public sealed class ImagePreviewer : IPreviewer
{
    /// <summary>输入文件字节上限 (默认 64MB); 超过则拒绝解码以避免内存放大。</summary>
    public const long MaxInputBytes = 64L * 1024 * 1024;

    /// <summary>解码后最长边像素上限; 超过则等比缩放到该值 (缩略图)。</summary>
    public const int MaxEdgePixels = 4096;

    private static readonly HashSet<string> RasterExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp",
    };

    private readonly Func<ItemPath, CancellationToken, Task<Stream>> _openRead;
    private readonly long _maxInputBytes;

    public ImagePreviewer(Func<ItemPath, CancellationToken, Task<Stream>> openRead)
        : this(openRead, MaxInputBytes)
    {
    }

    /// <summary>可注入输入上限的重载 (测试用于验证资源上限行为)。</summary>
    public ImagePreviewer(Func<ItemPath, CancellationToken, Task<Stream>> openRead, long maxInputBytes)
    {
        _openRead = openRead ?? throw new ArgumentNullException(nameof(openRead));
        _maxInputBytes = maxInputBytes > 0 ? maxInputBytes : MaxInputBytes;
    }

    /// <inheritdoc />
    public bool CanPreview(IItem item)
    {
        if (item.Kind != ItemKind.File) return false;
        if (item.ContentType?.StartsWith("image/", StringComparison.OrdinalIgnoreCase) == true)
            return true;
        var ext = GetExtension(item.Path);
        return RasterExtensions.Contains(ext)
            || ext.Equals(".svg", StringComparison.OrdinalIgnoreCase);
    }

    /// <inheritdoc />
    public async ValueTask<PreviewViewModel?> CreatePreviewAsync(IItem item, PreviewOptions options, CancellationToken ct)
    {
        if (!CanPreview(item)) return null;

        // SVG 需要矢量渲染引擎 , 明确降级而非静默失败。
        if (GetExtension(item.Path).Equals(".svg", StringComparison.OrdinalIgnoreCase))
        {
            return new PreviewViewModel.NotSupported("SVG preview is not supported (vector rendering not available).");
        }

        // 读入字节并做大小上限保护 (防恶意/超大文件内存放大)。
        byte[] bytes;
        await using (var stream = await _openRead(item.Path, ct).ConfigureAwait(false))
        {
            using var ms = new MemoryStream();
            var buffer = new byte[81920];
            long total = 0;
            int n;
            while ((n = await stream.ReadAsync(buffer, ct).ConfigureAwait(false)) > 0)
            {
                total += n;
                if (total > _maxInputBytes)
                {
                    return new PreviewViewModel.NotSupported(
                        $"Image exceeds preview size limit ({_maxInputBytes / (1024 * 1024)}MB).");
                }
                ms.Write(buffer, 0, n);
            }
            bytes = ms.ToArray();
        }

        if (bytes.Length == 0)
            return new PreviewViewModel.NotSupported("Image file is empty.");

        try
        {
            // 先读文件头。压缩字节上限无法防止超大尺寸带来的内存放大。
            using var encoded = SKData.CreateCopy(bytes);
            using var codec = SKCodec.Create(encoded);
            if (codec is null || !CanAllocate(codec.Info.Width, codec.Info.Height))
                return new PreviewViewModel.NotSupported("Invalid image or pixel count exceeds preview limit.");
            ct.ThrowIfCancellationRequested();
            var info = new SKImageInfo(codec.Info.Width, codec.Info.Height, SKColorType.Bgra8888, SKAlphaType.Premul);
            using var bitmap = new SKBitmap(info);
            if (codec.GetPixels(info, bitmap.GetPixels()) != SKCodecResult.Success)
                return new PreviewViewModel.NotSupported("Unable to decode the first image frame.");
            ct.ThrowIfCancellationRequested();
            var longest = Math.Max(info.Width, info.Height);
            var scale = Math.Min(1, MaxEdgePixels / (double)longest);
            var target = new SKImageInfo(Math.Max(1, (int)Math.Round(info.Width * scale)),
                Math.Max(1, (int)Math.Round(info.Height * scale)));
            using var scaled = scale < 1 ? bitmap.Resize(target, SKFilterQuality.High) : null;
            if (scale < 1 && scaled is null)
                return new PreviewViewModel.NotSupported("Unable to resize preview.");
            using var png = (scaled ?? bitmap).Encode(SKEncodedImageFormat.Png, 100);
            return png is null
                ? new PreviewViewModel.NotSupported("Unable to encode preview.")
                : new PreviewViewModel.Image(png.ToArray(), target.Width, target.Height);
        }
        catch (Exception ex) when (ex is ArgumentException or InvalidOperationException or NotSupportedException)
        {
            return new PreviewViewModel.NotSupported($"Unable to decode image: {ex.Message}");
        }
    }

    // 限制 BGRA 解码缓冲区为 128 MiB。乘法前扩宽，避免尺寸乘积溢出。
    internal static bool CanAllocate(int width, int height) =>
        width > 0 && height > 0 && (long)width * height <= 32L * 1024 * 1024;

    private static string GetExtension(ItemPath path)
    {
        var name = path.GetName();
        var idx = name.LastIndexOf('.');
        return idx >= 0 ? name[idx..] : "";
    }
}

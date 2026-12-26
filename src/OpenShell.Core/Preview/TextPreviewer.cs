using OpenShell.Items;
using OpenShell.Paths;

namespace OpenShell.Preview;

/// <summary>
/// 文本预览器。Per ADR-0030 §2.
/// 限制流读取量和预览行数。先识别 BOM，再检测二进制内容。
/// 按扩展名检测语言; 编码检测简化为 UTF-8 (BOM 由 StreamReader 自动识别)。
/// 构造函数接受内容流打开委托, 避免直接依赖 <see cref="OpenShell.Providers.IContentProvider"/>。
/// </summary>
public sealed class TextPreviewer : IPreviewer
{
    private const int MaxPreviewLines = 1000;

    // 支持的文本扩展名 (per ADR-0030 §2 + 常见代码扩展名)。
    private static readonly HashSet<string> SupportedExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".txt", ".json", ".xml", ".cs", ".py", ".js", ".ts", ".tsx", ".jsx",
        ".md", ".markdown", ".log", ".yaml", ".yml", ".toml", ".sql", ".sh",
        ".csv", ".ini", ".cfg", ".conf", ".properties", ".go", ".rs", ".java",
        ".c", ".cpp", ".cc", ".h", ".hpp", ".css", ".scss", ".less",
        ".html", ".htm", ".bat", ".ps1", ".dockerfile",
    };

    // 扩展名 → 语言标识 (用于语法高亮, TextMate 标识符风格)。
    private static readonly Dictionary<string, string> LanguageMap = new(StringComparer.OrdinalIgnoreCase)
    {
        [".cs"] = "csharp",
        [".py"] = "python",
        [".js"] = "javascript",
        [".ts"] = "typescript",
        [".tsx"] = "typescript",
        [".jsx"] = "javascript",
        [".json"] = "json",
        [".xml"] = "xml",
        [".md"] = "markdown",
        [".markdown"] = "markdown",
        [".yaml"] = "yaml",
        [".yml"] = "yaml",
        [".toml"] = "toml",
        [".sql"] = "sql",
        [".sh"] = "shell",
        [".csv"] = "csv",
        [".ini"] = "ini",
        [".cfg"] = "ini",
        [".conf"] = "ini",
        [".go"] = "go",
        [".rs"] = "rust",
        [".java"] = "java",
        [".c"] = "c",
        [".cpp"] = "cpp",
        [".cc"] = "cpp",
        [".h"] = "c",
        [".hpp"] = "cpp",
        [".css"] = "css",
        [".scss"] = "scss",
        [".less"] = "less",
        [".html"] = "html",
        [".htm"] = "html",
        [".bat"] = "bat",
        [".ps1"] = "powershell",
    };

    private readonly Func<ItemPath, CancellationToken, Task<Stream>> _openRead;

    public TextPreviewer(Func<ItemPath, CancellationToken, Task<Stream>> openRead)
    {
        _openRead = openRead;
    }

    /// <inheritdoc />
    public bool CanPreview(IItem item)
    {
        if (item.Kind != ItemKind.File) return false;
        var ext = GetExtension(item.Path);
        return SupportedExtensions.Contains(ext);
    }

    /// <inheritdoc />
    public async ValueTask<PreviewViewModel?> CreatePreviewAsync(IItem item, PreviewOptions options, CancellationToken ct)
    {
        if (!CanPreview(item)) return null;

        ct.ThrowIfCancellationRequested();
        await using var stream = await _openRead(item.Path, ct).ConfigureAwait(false);
        var result = await PreviewTextReader.ReadAsync(stream, options, item.Size, MaxPreviewLines,
            null, ct).ConfigureAwait(false);
        if (result is null) return new PreviewViewModel.NotSupported("Binary file");
        return new PreviewViewModel.Text(result.Content, GetLanguage(item.Path), result.Lines, result.Truncated);
    }

    private static string GetExtension(ItemPath path)
    {
        var name = path.GetName();
        var idx = name.LastIndexOf('.');
        return idx >= 0 ? name[idx..] : "";
    }

    private static string? GetLanguage(ItemPath path)
        => LanguageMap.TryGetValue(GetExtension(path), out var lang) ? lang : null;
}

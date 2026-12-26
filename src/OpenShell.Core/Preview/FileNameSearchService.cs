using System.Runtime.CompilerServices;
using OpenShell.Items;
using OpenShell.Paths;
using OpenShell.Providers;
using EnumerationOptions = OpenShell.Paths.EnumerationOptions;

namespace OpenShell.Preview;

/// <summary>
/// 文件名搜索服务。Per ADR-0030 §4.
/// 流式返回匹配项目。索引只作为候选来源，目录完整性与隐藏规则以提供程序为准。
/// 支持子串、子序列及 MaxResults 限制。
/// </summary>
public sealed class FileNameSearchService : IFileNameSearchService
{
    private readonly IProviderRegistry _providers;
    private readonly UsnJournalIndexer? _indexer;

    /// <summary>
    /// 构造搜索服务, 不使用磁盘索引 (M3 兼容)。
    /// </summary>
    public FileNameSearchService(IProviderRegistry providers)
    {
        _providers = providers ?? throw new ArgumentNullException(nameof(providers));
        _indexer = null;
    }

    /// <summary>
    /// 构造搜索服务, 注入 USN 磁盘索引器 (per ADR-0030 §4)。
    /// </summary>
    /// <param name="providers">Provider 注册表。</param>
    /// <param name="indexer">已加载的磁盘索引器 (可为 null, 退回到实时枚举)。</param>
    public FileNameSearchService(IProviderRegistry providers, UsnJournalIndexer? indexer)
        : this(providers)
    {
        _indexer = indexer;
    }

    /// <inheritdoc />
    public async IAsyncEnumerable<IItem> SearchAsync(
        ItemPath root,
        string query,
        SearchOptions options,
        [EnumeratorCancellation] CancellationToken ct = default)
    {
        if (string.IsNullOrEmpty(query))
            yield break;

        if (options.MaxResults <= 0) yield break;
        ct.ThrowIfCancellationRequested();
        // 索引不包含完整性水位和隐藏属性。仅当允许显示隐藏项目时以索引预热，
        // 并由真实 provider 核对项目仍存在和类型。实时枚举随后补全新增与未索引目录。
        var seen = new HashSet<string>(OperatingSystem.IsWindows()
            ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal);
        if (_indexer is not null && !_indexer.Files.IsEmpty && options.IncludeHidden &&
            root.Provider == "fs" && Path.IsPathFullyQualified(root.InternalPath) &&
            _providers.ResolveCapability<IItemProvider>(root) is { } reader)
        {
            foreach (var pair in _indexer.Files)
            {
                ct.ThrowIfCancellationRequested();
                var file = pair.Value;
                var score = 1.0;
                if (options.FuzzyMatch ? !FuzzyMatch(file.Name, query, out score)
                    : !file.Name.Contains(query, StringComparison.OrdinalIgnoreCase))
                    continue;
                if (!IsScoped(root, file.Path, options.Recurse)) continue;
                var item = await reader.GetItemAsync(new ItemPath("fs", file.Path), ct).ConfigureAwait(false);
                if (item is not { Kind: ItemKind.Directory or ItemKind.File } || !seen.Add(item.Path.Display))
                    continue;
                yield return new SearchResultItem(item, score);
                if (seen.Count >= options.MaxResults) yield break;
            }
        }

        // 回退路径: provider 实时枚举 + 子串 / 模糊匹配 (per ADR-0030 §4: 简单匹配)。
        var container = _providers.ResolveCapability<IContainerProvider>(root);
        if (container is null)
            yield break;

        var enumOpts = new EnumerationOptions
        {
            Recurse = options.Recurse,
            IncludeHidden = options.IncludeHidden,
            IncludeSystem = options.IncludeHidden,
        };

        var emittedFallback = seen.Count;
        await foreach (var item in container.GetChildrenAsync(root, enumOpts, ct).ConfigureAwait(false))
        {
            if (emittedFallback >= options.MaxResults)
                yield break;

            ct.ThrowIfCancellationRequested();

            // 只索引文件和目录, 跳过属性等非文件项。
            if (item.Kind != ItemKind.File && item.Kind != ItemKind.Directory)
                continue;

            if (seen.Count != 0 && seen.Contains(item.Path.Display)) continue;
            var name = item.Name;
            double score;
            bool matched;
            if (options.FuzzyMatch)
            {
                matched = FuzzyMatch(name, query, out score);
            }
            else
            {
                matched = name.IndexOf(query, StringComparison.OrdinalIgnoreCase) >= 0;
                score = matched ? 1.0 : 0.0;
            }

            if (!matched)
                continue;

            emittedFallback++;
            yield return new SearchResultItem(item, score: score);
        }
    }

    private static bool IsScoped(ItemPath root, string path, bool recurse)
    {
        if (!Path.IsPathFullyQualified(path)) return false;
        try
        {
            var relative = Path.GetRelativePath(root.InternalPath, path);
            if (Path.IsPathRooted(relative) || relative is "." or ".." ||
                relative.StartsWith(".." + Path.DirectorySeparatorChar, StringComparison.Ordinal))
                return false;
            if (Path.GetDirectoryName(relative) is not { Length: > 0 } parent) return true;
            if (!recurse) return false;
            // 与 FileSystemProvider 的遍历边界一致，不能经缓存越过目录链接。
            var current = root.InternalPath;
            foreach (var segment in parent.Split(Path.DirectorySeparatorChar))
            {
                current = Path.Join(current, segment);
                if ((File.GetAttributes(current) & FileAttributes.ReparsePoint) != 0) return false;
            }
            return true;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException)
        {
            return false;
        }
    }

    /// <summary>
    /// fzf 风格子序列模糊匹配: query 字符按顺序出现在 name 中即匹配。
    /// 评分 = 匹配字符数 / name 长度 (匹配越紧凑、占比越高分越高)。
    /// </summary>
    private static bool FuzzyMatch(string name, string query, out double score)
    {
        score = 0;
        if (query.Length == 0)
        {
            score = 1;
            return true;
        }
        if (query.Length > name.Length)
            return false;

        var nameLen = name.Length;
        var qi = 0;
        for (int ni = 0; ni < nameLen && qi < query.Length; ni++)
        {
            if (char.ToLowerInvariant(name[ni]) == char.ToLowerInvariant(query[qi]))
                qi++;
        }

        if (qi < query.Length)
            return false;

        // 匹配的字符数等于 query 长度, 评分按 query 占 name 的比例。
        score = (double)query.Length / nameLen;
        return true;
    }
}

using System.Collections.Concurrent;
using System.Text;
using System.Text.Json;
using System.Threading.Channels;
using Microsoft.Extensions.DependencyInjection;
using OpenShell.Commands;
using OpenShell.Completion;
using OpenShell.Configuration;
using OpenShell.Errors;
using OpenShell.Favorites;
using OpenShell.History;
using OpenShell.Items;
using OpenShell.Operations;
using OpenShell.Paths;
using OpenShell.Preview;
using OpenShell.Providers;
using OpenShell.Providers.Remote;

namespace OpenShell.Cli.Host;

/// <summary>
/// 私有子进程协议 v1。每个窗口一条连接，每行一个 UTF-8 JSON 请求或响应。
/// 命令和写操作串行运行，读取线程可随时接收同一请求号的 cancel / pause / resume 帧。
/// </summary>
internal sealed partial class DesktopBridge(CliHost host)
{
    private sealed record Request(
        long Id, string Op, string? Path = null, string? Destination = null, string? Name = null,
        string? Text = null, bool Hidden = true, bool Confirmed = false, bool Progress = false, bool Paused = false,
        string[]? Paths = null, string? TrashId = null, int Offset = 0);

    private readonly IProviderRegistry _providers = host.Services.GetRequiredService<IProviderRegistry>();
    private readonly IUndoService _undo = host.Services.GetRequiredService<IUndoService>();
    private readonly IFavoritesService _favorites = host.Services.GetRequiredService<IFavoritesService>();
    private readonly ConcurrentDictionary<long, PendingRequest> _pending = new();
    private readonly Channel<(Request Request, PendingRequest? Token, string? Error)> _queue =
        Channel.CreateBounded<(Request, PendingRequest?, string?)>(32);
    private static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web)
    {
        Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping
    };

    public async Task<int> RunAsync()
    {
        await host.Services.GetRequiredService<IConfigurationService>().LoadAsync();
        using var input = new StreamReader(Console.OpenStandardInput(), new UTF8Encoding(false));
        await using var output = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { AutoFlush = true };
        var incoming = Task.Run(() => ReadAsync(input));
        await foreach (var (request, token, error) in _queue.Reader.ReadAllAsync())
        {
            try
            {
                if (error is not null) throw new InvalidDataException(error);
                token!.Token.ThrowIfCancellationRequested();
                var data = token.Transfer is { } transfer
                    ? await TransferAsync(request, transfer, output, token.Token)
                    : await DispatchAsync(request, token.Token);
                await output.WriteLineAsync(JsonSerializer.Serialize(new
                {
                    request.Id, ok = true, data, _undo.CanUndo, _undo.CanRedo
                }, Json));
            }
            catch (Exception ex)
            {
                await output.WriteLineAsync(JsonSerializer.Serialize(new
                {
                    request.Id, ok = false, error = ex.Message, cancelled = ex is OperationCanceledException
                }, Json));
            }
            finally
            {
                if (token is not null)
                {
                    _pending.TryRemove(request.Id, out _);
                    token.Dispose();
                }
            }
        }
        await incoming;
        return ExitCodes.Success;
    }

    private async Task ReadAsync(StreamReader input)
    {
        try
        {
            while (await input.ReadLineAsync() is { } line)
            {
                Request? request = null;
                try
                {
                    if (line.Length > 256 * 1024) throw new InvalidDataException("Request exceeds 256 Ki characters.");
                    request = JsonSerializer.Deserialize<Request>(line, Json);
                    if (request is null || request.Id <= 0 || string.IsNullOrWhiteSpace(request.Op))
                        throw new InvalidDataException("Expected a positive id and an operation.");
                    if (request.Op is "cancel" or "pause" or "resume")
                    {
                        if (_pending.TryGetValue(request.Id, out var active))
                        {
                            if (request.Op == "cancel") await active.CancelAsync();
                            else active.Transfer?.SetPaused(request.Op == "pause");
                        }
                        continue;
                    }
                    var token = new PendingRequest(request);
                    if (!_pending.TryAdd(request.Id, token))
                    {
                        token.Dispose();
                        throw new InvalidDataException("Duplicate request id.");
                    }
                    await _queue.Writer.WriteAsync((request, token, null));
                }
                catch (Exception ex) when (ex is JsonException or InvalidDataException)
                {
                    await _queue.Writer.WriteAsync((request ?? new Request(0, ""), null, ex.Message));
                }
            }
        }
        finally
        {
            // 输入结束后暂停中的工作无法再被恢复，必须解除等待并清理暂存目录。
            foreach (var active in _pending.Values)
                if (active.Transfer?.Pause.IsPaused == true) await active.CancelAsync();
            _queue.Writer.TryComplete();
        }
    }

    private async Task<object> DispatchAsync(Request r, CancellationToken ct)
    {
        switch (r.Op)
        {
            case "hello":
                return new
                {
                    version = 1,
                    providers = _providers.Registered.Select(p => p.Name).Order(),
                    commands = host.Services.GetRequiredService<ICommandRegistry>().Registered.Select(c => c.FullName).Order(),
                    favorites = _favorites.Favorites
                };
            case "endpoints":
                // 不序列化凭据对象。只在打开位置面板时列举和提供程序格式兼容的连接地址。
                var endpoints = host.Services.GetRequiredService<InMemoryCredentialProvider>().ListCredentials()
                    .Where(c => c.Port is >= 1 and <= 65535 && IsEndpointPart(c.Host) && IsEndpointPart(c.User))
                    .Select(c => $"sftp::{c.User}@{c.Host}:{c.Port}/").Distinct();
                return new { endpoints };
            case "recovery":
                return await RecoveryAsync(r.Offset, ct);
            case "restore":
                if (!Guid.TryParse(r.TrashId, out var id) || id == Guid.Empty)
                    throw new ArgumentException("Invalid recovery id.");
                await _undo.RestoreTrashAsync(id, ct);
                return new { operation = "restore" };
            case "favorite":
                return Favorite(r);
            case "list":
            case "search":
                return await ListAsync(r, ct);
            case "preview":
                return await PreviewAsync(ReadPath(r.Path), ct);
            case "command":
                return await host.ExecuteDesktopAsync(Required(r.Text), r.Path is null ? host.CurrentLocation : ReadPath(r.Path), ct);
            case "complete":
                if (r.Path is not null) host.CurrentLocation = ReadPath(r.Path);
                var line = r.Text ?? "";
                return new
                {
                    suggestions = host.Services.GetRequiredService<ICompletionProvider>()
                        .GetCompletions(new CompletionContext(line, line.Length))
                        .Select(c => c.CompletionText).Distinct().Take(24)
                };
            default:
                return await MutateAsync(r, ct);
        }
    }

    private static bool IsEndpointPart(string part) =>
        !string.IsNullOrWhiteSpace(part) && !part.Any(c => char.IsControl(c) || c is '@' or ':' or '/' or '\\');

    private object Favorite(Request r)
    {
        var path = ReadPath(r.Path);
        _favorites.Reload();
        var current = _favorites.Favorites.FirstOrDefault(f => f.Path == path.Display);
        if (current is not null)
        {
            _favorites.Remove(current.Name);
        }
        else
        {
            var label = path.GetName();
            if (label.Length == 0) label = path.Display;
            var name = label;
            for (var n = 2; _favorites.Favorites.Any(f => f.Name.Equals(name, StringComparison.OrdinalIgnoreCase)); n++)
                name = $"{label} ({n})";
            _favorites.Add(new Favorite(name, path.Display));
        }
        return new { favorites = _favorites.Favorites };
    }

    private static string Required(string? value) =>
        !string.IsNullOrWhiteSpace(value) ? value : throw new ArgumentException("Missing argument.");

    private static ItemPath ReadPath(string? raw)
    {
        var path = ItemPath.Parse(Required(raw));
        if (path.Provider == "fs")
        {
            if (!Path.IsPathFullyQualified(path.InternalPath)) throw new ArgumentException("Expected an absolute file path.");
            path = new ItemPath("fs", Path.GetFullPath(path.InternalPath));
        }
        return path;
    }

    private async Task<object> ListAsync(Request r, CancellationToken ct)
    {
        var path = ReadPath(r.Path);
        var provider = _providers.ResolveProvider(path);
        if (provider is not IContainerProvider container)
            throw new NotSupportedException($"Cannot list {path.Provider}.");
        if (provider is IItemProvider reader && path.Provider is "fs" or "reg" or "sftp" or "zip" &&
            (await reader.GetItemAsync(path, ct))?.Kind is not (ItemKind.Directory or ItemKind.Container))
            throw new DirectoryNotFoundException(path.Display);
        var search = r.Op == "search";
        var limit = search ? 2000 : 100_000;
        var children = search
            ? host.Services.GetRequiredService<IFileNameSearchService>().SearchAsync(path, Required(r.Text),
                new SearchOptions(MaxResults: limit + 1, IncludeHidden: r.Hidden, FuzzyMatch: false), ct)
            : container.GetChildrenAsync(path, new Paths.EnumerationOptions { IncludeHidden = r.Hidden }, ct);
        var items = new List<object>();
        var truncated = false;
        await foreach (var item in children.WithCancellation(ct))
        {
            if (items.Count == limit) { truncated = true; break; }
            // 只发送展示元数据，虚拟盘值和文件内容必须单独请求。
            items.Add(new
            {
                item.Name,
                path = item.Path.Display,
                dir = item.Kind is ItemKind.Directory or ItemKind.Container,
                size = item.Size ?? 0,
                modified = item.Timestamps.Modified?.ToUnixTimeSeconds(),
                modifiedNanos = item.Timestamps.Modified is { } m ? m.UtcTicks % TimeSpan.TicksPerSecond * 100 : 0
            });
        }
        return new { items, truncated };
    }

    private async Task<object> PreviewAsync(ItemPath path, CancellationToken ct)
    {
        if (_providers.ResolveProvider(path) is not IItemProvider reader ||
            await reader.GetItemAsync(path, ct) is not { } item)
            throw new FileNotFoundException(path.Display);
        if (item.Kind == ItemKind.Property)
            return new { text = Clip(item.Properties["Value"]?.ToString() ?? item.Name) };
        var preview = await host.Services.GetRequiredService<IPreviewService>()
            .CreatePreviewAsync(item, new PreviewOptions(960, 720, WithMetadata: false), ct);
        return preview switch
        {
            PreviewViewModel.Text t => new { text = Clip(t.Content), t.Truncated },
            PreviewViewModel.Code c => new { text = Clip(PlainCode(c.HighlightedContent)), c.Truncated },
            PreviewViewModel.Image i => new { png = i.PngData, text = $"{i.Width} × {i.Height}" },
            PreviewViewModel.Video v => new { png = v.ThumbnailPng, text = v.Metadata ?? v.Duration?.ToString() ?? "" },
            PreviewViewModel.Pdf p => new { text = Clip(p.ExtractedText) },
            PreviewViewModel.Archive a => new { text = string.Join("\n", a.Entries.Select(e => e.Name).Take(100)) },
            PreviewViewModel.NotSupported n => new { text = n.Reason },
            _ => new { text = "" }
        };
    }

    // CodePreviewer 将这四种颜色编码写入 CLI 内容。原生文本层必须只收到源码。
    private static string PlainCode(string value) => value.Replace("\x1b[0m", "")
        .Replace("\x1b[31m", "").Replace("\x1b[32m", "").Replace("\x1b[33m", "");

    private static string Clip(string value) => value.Length > 65536 ? value[..65536] + "…" : value;
}

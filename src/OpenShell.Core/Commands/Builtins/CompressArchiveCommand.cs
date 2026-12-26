using System.IO.Compression;
using System.Runtime.CompilerServices;
using OpenShell.Errors;
using OpenShell.Items;
using OpenShell.Operations;

namespace OpenShell.Commands.Builtins;

/// <summary>
/// <c>Compress-Archive</c> 命令。创建压缩包 (zip)。Per ADR-0023 M4 + ADR-0017.
/// <para>
/// 把指定文件 / 目录打包到 zip。支持 <c>-Update</c> 追加到已有 zip。
/// 声明 <c>SupportsShouldProcess</c> (per ADR-0049)。
/// </para>
/// </summary>
[Verb("Compress", Noun = "Archive", Aliases = ["compress", "cz"])]
[SupportsShouldProcess(ConfirmImpact = ConfirmImpact.Medium)]
[Description("Creates a compressed archive from files or directories.")]
public sealed class CompressArchiveCommand : ICommand<CompressArchiveCommand.Args>
{
    /// <summary>Arguments for <c>Compress-Archive</c>.</summary>
    /// <param name="Path">要压缩的文件 / 目录路径 (支持多个)。</param>
    /// <param name="DestinationPath">输出 zip 路径。</param>
    /// <param name="CompressionLevel">压缩级别: Optimal / Fastest / NoCompression。</param>
    /// <param name="Update">追加到已有 zip (而非新建)。</param>
    public record Args(
        [property: Parameter(Position = 0, Mandatory = true)] string[] Path,
        [property: Parameter(Position = 1, Mandatory = true)] string DestinationPath,
        [property: Parameter] string CompressionLevel = "Optimal",
        [property: Parameter] bool Update = false);

    /// <inheritdoc />
    public async IAsyncEnumerable<IItem> ExecuteAsync(
        Args args, CommandContext ctx, [EnumeratorCancellation] CancellationToken ct = default)
    {
        if (args.Path is null || args.Path.Length == 0)
        {
            ctx.Errors?.Write(new ErrorRecord
            {
                Category = ErrorCategory.InvalidArgument,
                Message = "Compress-Archive requires at least one -Path.",
                Operation = "compress-archive",
                Phase = ErrorPhase.ArgumentBinding,
            });
            yield break;
        }

        var destPath = ResolveFsPath(args.DestinationPath, ctx);
        if (!destPath.EndsWith(".zip", StringComparison.OrdinalIgnoreCase))
            destPath += ".zip";

        if (!ctx.ShouldProcess(destPath, "Compress-Archive", ConfirmImpact.Medium))
            yield break;

        try
        {
            var sources = args.Path.Select(p => ResolveFsPath(p, ctx)).ToArray();
            await new LocalArchive().CompressAsync(sources, destPath, ParseCompressionLevel(args.CompressionLevel),
                update: args.Update, requireNew: false, ct: ct).ConfigureAwait(false);
        }
        catch (OperationCanceledException) { throw; }
        catch (Exception ex)
        {
            ctx.Errors?.Write(new ErrorRecord
            {
                Category = ex is FileNotFoundException ? ErrorCategory.ItemNotFound : ErrorCategory.OperationFailed,
                Message = $"Compress-Archive failed: {ex.Message}",
                Operation = "compress-archive",
                Phase = ErrorPhase.Operation,
                Exception = ex,
            });
            yield break;
        }

        await ctx.Host.WriteOutputLineAsync(
            $"Created archive: {destPath}", ct).ConfigureAwait(false);
    }

    private static CompressionLevel ParseCompressionLevel(string? level)
    {
        return (level?.Trim().ToLowerInvariant()) switch
        {
            "fastest" => CompressionLevel.Fastest,
            "nocompression" or "none" => CompressionLevel.NoCompression,
            "smallest" or "smallestsize" => CompressionLevel.SmallestSize,
            _ => CompressionLevel.Optimal,
        };
    }

    private static string ResolveFsPath(string path, CommandContext ctx)
    {
        if (System.IO.Path.IsPathRooted(path))
            return path;
        // 相对路径: 基于 fs CurrentLocation.
        if (ctx.CurrentLocation.Provider == "fs")
            return System.IO.Path.Combine(ctx.CurrentLocation.InternalPath.Replace('/', System.IO.Path.DirectorySeparatorChar), path);
        return System.IO.Path.GetFullPath(path);
    }
}

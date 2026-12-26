using System.Text;

namespace OpenShell.Preview;

/// <summary>限制输入字节、单行长度、输出长度和行数。对不可寻址的流同样生效。</summary>
internal static class PreviewTextReader
{
    private const int MetadataLimit = 2 * 1024 * 1024;
    private const int TextLimit = 128 * 1024;
    private const int LineLimit = 128 * 1024;
    private const int DisplayLimit = 1024 * 1024;

    internal sealed record Result(string Content, int Lines, bool Truncated);

    public static async Task<Result?> ReadAsync(Stream source, PreviewOptions options, long? size, int maxLines,
        Func<string, string>? format, CancellationToken ct)
    {
        int limit = options.WithMetadata ? MetadataLimit : TextLimit;
        // 仅越界探测一个字节。文件长度可能未知，流也可能永不返回换行或 EOF。
        using var prefix = new MemoryStream();
        var buffer = new byte[8192];
        bool truncated = size > DisplayLimit;
        while (true)
        {
            ct.ThrowIfCancellationRequested();
            int left = limit - (int)prefix.Length;
            int count = await source.ReadAsync(buffer.AsMemory(0, Math.Min(buffer.Length, left + 1)), ct).ConfigureAwait(false);
            if (count == 0) break;
            if (left == 0) { truncated = true; break; }
            prefix.Write(buffer, 0, Math.Min(count, left));
            if (count > left) { truncated = true; break; }
        }

        prefix.Position = 0;
        using var reader = new StreamReader(prefix, Encoding.UTF8, detectEncodingFromByteOrderMarks: true);
        var decoded = reader.ReadToEnd();
        if (decoded.AsSpan(0, Math.Min(decoded.Length, 8192)).Contains('\0')) return null;

        return Format(decoded, maxLines, truncated, format, ct);
    }

    private static Result Format(string input, int maxLines, bool truncated, Func<string, string>? format, CancellationToken ct)
    {
        var text = new StringBuilder();
        int total = 0;
        var remaining = input.AsSpan();
        // 只解析完整前缀，行数随读取预算设上限。保持 ReadLine 对尾随换行的语义。
        while (!remaining.IsEmpty)
        {
            if ((total & 255) == 0) ct.ThrowIfCancellationRequested();
            int end = remaining.IndexOfAny('\r', '\n');
            var line = end < 0 ? remaining : remaining[..end];
            if (end < 0) remaining = default;
            else
            {
                int skip = remaining[end] == '\r' && end + 1 < remaining.Length && remaining[end + 1] == '\n' ? 2 : 1;
                remaining = remaining[(end + skip)..];
            }
            total++;
            if (total > maxLines || text.Length >= DisplayLimit)
            {
                truncated = true;
                continue;
            }
            if (total > 1) text.Append('\n');
            if (line.Length > LineLimit)
            {
                line = line[..(char.IsHighSurrogate(line[LineLimit - 1]) ? LineLimit - 1 : LineLimit)];
                truncated = true;
            }
            var value = format is null ? line : format(line.ToString()).AsSpan();
            int available = DisplayLimit - text.Length;
            if (value.Length > available)
            {
                if (available > 0 && char.IsHighSurrogate(value[available - 1])) available--;
                value = value[..available];
                truncated = true;
            }
            text.Append(value);
        }
        return new Result(text.ToString(), total, truncated);
    }
}

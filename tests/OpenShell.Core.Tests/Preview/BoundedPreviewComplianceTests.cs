using System.Text;
using OpenShell.Items;
using OpenShell.Paths;
using OpenShell.Preview;
using Xunit;

namespace OpenShell.Core.Tests.Preview;

public sealed class BoundedPreviewComplianceTests
{
    private sealed class Source(byte[] data, int fragment = int.MaxValue) : MemoryStream(data)
    {
        public int ReadCount { get; private set; }
        public override bool CanSeek => false;

        public override async ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken ct = default)
        {
            int count = await base.ReadAsync(buffer[..Math.Min(fragment, buffer.Length)], ct);
            ReadCount += count;
            return count;
        }
    }

    private static async Task<PreviewViewModel?> Read(Source source, bool code, bool metadata = true, CancellationToken ct = default)
    {
        Task<Stream> Open(ItemPath _, CancellationToken __) => Task.FromResult<Stream>(source);
        IPreviewer previewer = code ? new CodePreviewer(Open) : new TextPreviewer(Open);
        var item = Item.File(new ItemPath { Provider = "fs", InternalPath = code ? "example.cs" : "example.txt" });
        return await previewer.CreatePreviewAsync(item, new PreviewOptions(WithMetadata: metadata), ct);
    }

    [Theory]
    [InlineData(false, true)]
    [InlineData(true, true)]
    [InlineData(false, false)]
    [InlineData(true, false)]
    public async Task EvenUnterminatedUnknownLengthLinesAreBounded(bool code, bool metadata)
    {
        using var stream = new Source(Encoding.UTF8.GetBytes(new string('x', 3 * 1024 * 1024)));
        var vm = await Read(stream, code, metadata);
        Assert.InRange(stream.ReadCount, 1, (metadata ? 2 * 1024 * 1024 : 128 * 1024) + 1);
        var (body, truncated) = vm switch
        {
            PreviewViewModel.Code result => (result.HighlightedContent, result.Truncated),
            PreviewViewModel.Text result => (result.Content, result.Truncated),
            _ => throw new InvalidOperationException()
        };
        Assert.True(truncated);
        Assert.InRange(body.Length, 1, 128 * 1024);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task FragmentedBomIsDecodedBeforeBinaryDetection(bool bigEndian)
    {
        Encoding encoding = bigEndian ? Encoding.BigEndianUnicode : Encoding.Unicode;
        using var stream = new Source([.. encoding.GetPreamble(), .. encoding.GetBytes("海岸\r\n日志")], 1);
        var vm = Assert.IsType<PreviewViewModel.Text>(await Read(stream, false));
        Assert.Equal("海岸\n日志", vm.Content);
        Assert.Equal(2, vm.TotalLines);
        Assert.False(vm.Truncated);
    }

    [Theory]
    [InlineData(false)]
    [InlineData(true)]
    public async Task BinaryContentAndCancellationAreExplicit(bool code)
    {
        using var binary = new Source([65, 0, 66, 67]);
        Assert.IsType<PreviewViewModel.NotSupported>(await Read(binary, code));
        using var source = new Source([65]);
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => Read(source, code, ct: new CancellationToken(true)));
        Assert.Equal(0, source.ReadCount);
    }

    [Theory]
    [InlineData(false, 1000)]
    [InlineData(true, 200)]
    public async Task LineCapAlsoSetsTruncatedForSmallFiles(bool code, int count)
    {
        using var stream = new Source(Encoding.UTF8.GetBytes(string.Concat(Enumerable.Repeat("line\r\n", count + 1))));
        var vm = await Read(stream, code);
        if (code) Assert.True(Assert.IsType<PreviewViewModel.Code>(vm).Truncated);
        else Assert.True(Assert.IsType<PreviewViewModel.Text>(vm).Truncated);
    }
}

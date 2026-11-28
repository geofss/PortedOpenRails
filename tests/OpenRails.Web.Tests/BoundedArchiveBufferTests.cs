using OpenRails.Web.Content;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class BoundedArchiveBufferTests
{
    [Fact]
    public async Task CopiesReadableSourceIntoSeekableStreamWithoutChangingContent()
    {
        var bytes = Enumerable.Range(0, 257).Select(value => (byte)value).ToArray();
        await using var source = new MemoryStream(bytes, writable: false);

        await using var copy = await BoundedArchiveBuffer.CopyAsync(source, bytes.Length, bytes.Length);

        Assert.Equal(0, copy.Position);
        Assert.Equal(bytes, await ReadAllAsync(copy));
    }

    [Fact]
    public async Task RejectsDeclaredSizeAboveLimitBeforeCopying()
    {
        await using var source = new MemoryStream(new byte[4], writable: false);

        await Assert.ThrowsAsync<InvalidDataException>(() =>
            BoundedArchiveBuffer.CopyAsync(source, declaredSize: 5, maximumBytes: 4));
    }

    [Fact]
    public async Task RejectsActualBytesAboveLimitEvenWhenDeclaredSizeIsSmaller()
    {
        await using var source = new MemoryStream(new byte[5], writable: false);

        await Assert.ThrowsAsync<InvalidDataException>(() =>
            BoundedArchiveBuffer.CopyAsync(source, declaredSize: 1, maximumBytes: 4));
    }

    [Fact]
    public async Task RejectsEmptySource()
    {
        await using var source = new MemoryStream();

        await Assert.ThrowsAsync<InvalidDataException>(() =>
            BoundedArchiveBuffer.CopyAsync(source, declaredSize: 1, maximumBytes: 4));
    }

    [Fact]
    public void InitialReservationIsCappedAtOneMiB()
    {
        Assert.Equal(1024 * 1024, BoundedArchiveBuffer.InitialCapacityBytes);
    }

    private static async Task<byte[]> ReadAllAsync(Stream stream)
    {
        using var result = new MemoryStream();
        await stream.CopyToAsync(result);
        return result.ToArray();
    }
}

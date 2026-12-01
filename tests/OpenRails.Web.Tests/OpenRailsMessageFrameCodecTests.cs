using OpenRails.Web.Multiplayer;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class OpenRailsMessageFrameCodecTests
{
    [Fact]
    public void EncodesUtf16LittleEndianLengthPrefixedMessage()
    {
        var frame = OpenRailsMessageFrameCodec.Encode("Hello");
        Assert.Equal("10: ", System.Text.Encoding.ASCII.GetString(frame, 0, 4));
        Assert.Equal(new byte[] { 0x48, 0x00, 0x65, 0x00, 0x6C, 0x00, 0x6C, 0x00, 0x6F, 0x00 }, frame[4..]);
    }

    [Fact]
    public void DecodesFragmentedAndCoalescedFrames()
    {
        var first = OpenRailsMessageFrameCodec.Encode("Train A");
        var second = OpenRailsMessageFrameCodec.Encode("Junction ✓");
        var codec = new OpenRailsMessageFrameCodec();
        Assert.Empty(codec.Append(first.AsSpan(0, 3)));
        var messages = codec.Append(first.AsSpan(3).ToArray().Concat(second).ToArray());
        Assert.Equal(new[] { "Train A", "Junction ✓" }, messages);
    }

    [Fact]
    public void RejectsOversizedAndMalformedLengths()
    {
        var codec = new OpenRailsMessageFrameCodec(16);
        Assert.Throws<InvalidDataException>(() => codec.Append(System.Text.Encoding.ASCII.GetBytes("999: ")));
        Assert.Throws<InvalidDataException>(() => codec.Append(System.Text.Encoding.ASCII.GetBytes("x: ")));
    }

    [Fact]
    public void RejectsOddUtf16PayloadLength()
    {
        var codec = new OpenRailsMessageFrameCodec();
        Assert.Throws<InvalidDataException>(() => codec.Append(System.Text.Encoding.ASCII.GetBytes("3: abc")));
    }
}

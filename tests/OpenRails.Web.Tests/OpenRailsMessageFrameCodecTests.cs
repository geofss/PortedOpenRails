using OpenRails.Web.Multiplayer;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class OpenRailsMessageFrameCodecTests
{
    [Fact]
    public void EncodesNativeUtf16CharacterCountPrefix()
    {
        var frame = OpenRailsMessageFrameCodec.Encode("Hello");
        Assert.Equal(" 5: ", System.Text.Encoding.ASCII.GetString(frame, 0, 4));
        Assert.Equal(new byte[] { 0x48, 0x00, 0x65, 0x00, 0x6C, 0x00, 0x6C, 0x00, 0x6F, 0x00 }, frame[4..]);
    }

    [Fact]
    public void EncodesSupplementaryUnicodeUsingUtf16CodeUnitCount()
    {
        var frame = OpenRailsMessageFrameCodec.Encode("MOVE 🚆");
        Assert.Equal(" 7: ", System.Text.Encoding.ASCII.GetString(frame, 0, 4));
        var codec = new OpenRailsMessageFrameCodec();
        Assert.Equal(new[] { "MOVE 🚆" }, codec.Append(frame));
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
    public void RejectsInvalidUtf16Payload()
    {
        var codec = new OpenRailsMessageFrameCodec();
        Assert.Throws<System.Text.DecoderFallbackException>(() => codec.Append(new byte[] { (byte)'1', (byte)':', (byte)' ', 0x00, 0xD8 }));
    }
}

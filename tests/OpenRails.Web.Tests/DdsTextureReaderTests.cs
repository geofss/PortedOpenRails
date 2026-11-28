using System.Text;
using OpenRails.Web.Parsing;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class DdsTextureReaderTests
{
    [Fact]
    public void ReadsDxt1AndNormalizesItsBaseMipForWebGl()
    {
        using var stream = CreateDds("DXT1", 4, 4,
            new byte[] { 0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0 });

        var texture = new DdsTextureReader().Read(stream);
        var rgba = AceTexturePngEncoder.ToWebGlRgba8(texture);

        Assert.Equal(AceTexturePixelFormat.Rgba8, rgba.PixelFormat);
        Assert.Equal(new byte[] { 255, 0, 0, 255 }, rgba.MipLevels[0][..4]);
    }

    [Theory]
    [InlineData("DXT2", 16)]
    [InlineData("DXT3", 16)]
    [InlineData("DXT4", 16)]
    [InlineData("DXT5", 16)]
    public void ReadsDxt3AndDxt5Blocks(string format, int payloadLength)
    {
        using var stream = CreateDds(format, 4, 4, new byte[payloadLength]);

        var texture = new DdsTextureReader().Read(stream);

        Assert.Equal(Enum.Parse<AceTexturePixelFormat>(format),
            texture.PixelFormat);
        Assert.Equal(payloadLength, texture.MipLevels[0].Length);
    }

    [Fact]
    public void RejectsUnsupportedFourCc()
    {
        using var stream = CreateDds("DXT2", 4, 4, new byte[16]);

        Assert.Throws<InvalidDataException>(() => new DdsTextureReader().Read(stream));
    }

    private static MemoryStream CreateDds(string fourCc, int width, int height, byte[] payload)
    {
        var stream = new MemoryStream();
        using (var writer = new BinaryWriter(stream, Encoding.ASCII, leaveOpen: true))
        {
            writer.Write(Encoding.ASCII.GetBytes("DDS "));
            writer.Write(124U);
            writer.Write(0x00081007U);
            writer.Write((uint)height);
            writer.Write((uint)width);
            writer.Write((uint)payload.Length);
            writer.Write(0U);
            writer.Write(1U);
            for (var i = 0; i < 11; i++) writer.Write(0U);
            writer.Write(32U);
            writer.Write(0x4U);
            writer.Write(Encoding.ASCII.GetBytes(fourCc));
            writer.Write(0U);
            for (var i = 0; i < 4; i++) writer.Write(0U);
            for (var i = 0; i < 5; i++) writer.Write(0U);
            writer.Write(payload);
        }
        stream.Position = 0;
        return stream;
    }
}

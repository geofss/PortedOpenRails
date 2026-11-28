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

        Assert.Equal(format switch { "DXT2" => AceTexturePixelFormat.Dxt2, "DXT3" => AceTexturePixelFormat.Dxt3, "DXT4" => AceTexturePixelFormat.Dxt4, _ => AceTexturePixelFormat.Dxt5 },
            texture.PixelFormat);
        Assert.Equal(payloadLength, texture.MipLevels[0].Length);
    }

    [Fact]
    public void ReadsLegacyRgbaAndBgraUncompressedTextures()
    {
        using var rgbaStream = CreateRgbDds(1, 1, 32,
            0x000000FF, 0x0000FF00, 0x00FF0000, 0xFF000000,
            new byte[] { 10, 20, 30, 40 });
        using var bgraStream = CreateRgbDds(1, 1, 32,
            0x00FF0000, 0x0000FF00, 0x000000FF, 0xFF000000,
            new byte[] { 30, 20, 10, 40 });

        var reader = new DdsTextureReader();
        var rgba = reader.Read(rgbaStream);
        var bgra = reader.Read(bgraStream);

        Assert.Equal(new byte[] { 10, 20, 30, 40 }, rgba.MipLevels[0]);
        Assert.Equal(new byte[] { 10, 20, 30, 40 }, bgra.MipLevels[0]);
    }

    [Fact]
    public void ReadsLegacyRgb565Texture()
    {
        using var stream = CreateRgbDds(1, 1, 16,
            0xF800, 0x07E0, 0x001F, 0,
            new byte[] { 0x00, 0xF8 });

        var texture = new DdsTextureReader().Read(stream);

        Assert.Equal(new byte[] { 255, 0, 0, 255 }, texture.MipLevels[0]);
    }

    [Fact]
    public void ReadsLegacyRgba4444ChannelMasks()
    {
        using var stream = CreateRgbDds(1, 1, 16,
            0x0F00, 0x00F0, 0x000F, 0xF000,
            new byte[] { 0x0F, 0xF0 });

        var texture = new DdsTextureReader().Read(stream);

        Assert.Equal(new byte[] { 255, 0, 255, 255 }, texture.MipLevels[0]);
    }

    [Fact]
    public void ReadsDx10Bc1AndRgba8Textures()
    {
        using var bc1 = CreateDx10Dds(4, 4, 71,
            new byte[] { 0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0 });
        using var rgba = CreateDx10Dds(1, 1, 28, new byte[] { 7, 8, 9, 10 });

        var reader = new DdsTextureReader();
        var compressed = reader.Read(bc1);
        var uncompressed = reader.Read(rgba);

        Assert.Equal(AceTexturePixelFormat.Dxt1, compressed.PixelFormat);
        Assert.Equal(new byte[] { 7, 8, 9, 10 }, uncompressed.MipLevels[0]);
    }

    [Fact]
    public void PreservesUncompressedMipChains()
    {
        using var stream = CreateDx10Dds(2, 2, 28,
            new byte[]
            {
                1, 2, 3, 4, 5, 6, 7, 8,
                9, 10, 11, 12, 13, 14, 15, 16,
                17, 18, 19, 20
            }, mipCount: 2);

        var texture = new DdsTextureReader().Read(stream);

        Assert.True(texture.HasMipMaps);
        Assert.Equal(2, texture.MipLevels.Count);
        Assert.Equal(16, texture.MipLevels[0].Length);
        Assert.Equal(new byte[] { 17, 18, 19, 20 }, texture.MipLevels[1]);
    }

    [Fact]
    public void RejectsUnsupportedFourCc()
    {
        using var stream = CreateDds("DXT6", 4, 4, new byte[16]);

        Assert.Throws<InvalidDataException>(() => new DdsTextureReader().Read(stream));
    }

    private static MemoryStream CreateDx10Dds(int width, int height, uint dxgiFormat,
        byte[] payload, int mipCount = 1)
    {
        var stream = new MemoryStream();
        using (var writer = new BinaryWriter(stream, Encoding.ASCII, leaveOpen: true))
        {
            writer.Write(Encoding.ASCII.GetBytes("DDS "));
            writer.Write(124U);
            writer.Write(mipCount > 1 ? 0x000A1007U : 0x00081007U);
            writer.Write((uint)height);
            writer.Write((uint)width);
            writer.Write((uint)payload.Length);
            writer.Write(0U);
            writer.Write((uint)mipCount);
            for (var i = 0; i < 11; i++) writer.Write(0U);
            writer.Write(32U);
            writer.Write(0x4U);
            writer.Write(Encoding.ASCII.GetBytes("DX10"));
            writer.Write(0U);
            for (var i = 0; i < 4; i++) writer.Write(0U);
            for (var i = 0; i < 5; i++) writer.Write(0U);
            writer.Write(dxgiFormat);
            writer.Write(3U); // TEXTURE2D
            writer.Write(0U);
            writer.Write(1U);
            writer.Write(0U);
            writer.Write(payload);
        }
        stream.Position = 0;
        return stream;
    }

    private static MemoryStream CreateRgbDds(int width, int height, int bits,
        uint redMask, uint greenMask, uint blueMask, uint alphaMask, byte[] payload)
    {
        var stream = new MemoryStream();
        using (var writer = new BinaryWriter(stream, Encoding.ASCII, leaveOpen: true))
        {
            writer.Write(Encoding.ASCII.GetBytes("DDS "));
            writer.Write(124U);
            writer.Write(0x0000100FU);
            writer.Write((uint)height);
            writer.Write((uint)width);
            writer.Write((uint)(width * bits / 8));
            writer.Write(0U);
            writer.Write(1U);
            for (var i = 0; i < 11; i++) writer.Write(0U);
            writer.Write(32U);
            writer.Write(0x40U | (alphaMask != 0 ? 0x1U : 0U));
            writer.Write(0U);
            writer.Write((uint)bits);
            writer.Write(redMask);
            writer.Write(greenMask);
            writer.Write(blueMask);
            writer.Write(alphaMask);
            for (var i = 0; i < 5; i++) writer.Write(0U);
            writer.Write(payload);
        }
        stream.Position = 0;
        return stream;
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

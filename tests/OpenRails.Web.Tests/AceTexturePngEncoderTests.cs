using OpenRails.Web.Parsing;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class AceTexturePngEncoderTests
{
    [Fact]
    public void EncodesStructuredRgbaTextureAsPng()
    {
        var texture = new AceTextureData(1, 1, AceTexturePixelFormat.Rgba8,
            false, false, 8, new[] { new byte[] { 255, 0, 0, 255 } },
            Array.Empty<AceTextureChannel>());

        var png = AceTexturePngEncoder.Encode(texture);

        Assert.Equal(new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 }, png[..8]);
        Assert.Equal("IHDR", System.Text.Encoding.ASCII.GetString(png, 12, 4));
        Assert.Equal("IDAT", System.Text.Encoding.ASCII.GetString(png, 37, 4));
        Assert.StartsWith("data:image/png;base64,", AceTexturePngEncoder.EncodeDataUri(
            new AceTextureData(1, 1, AceTexturePixelFormat.Rgba8, false, false, 8,
                new[] { new byte[] { 0, 0, 0, 255 } }, Array.Empty<AceTextureChannel>()))
            .Split("base64,")[0] + "base64,");
    }

    [Fact]
    public void DecodesPackedBgr565PixelsBeforePngEncoding()
    {
        var texture = new AceTextureData(1, 1, AceTexturePixelFormat.Bgr565,
            false, true, 0, new[] { new byte[] { 0x00, 0xF8 } },
            Array.Empty<AceTextureChannel>());

        var png = AceTexturePngEncoder.Encode(texture);

        Assert.Equal(new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 }, png[..8]);
    }

    [Fact]
    public void DecodesSolidRedDxt1BlockBeforePngEncoding()
    {
        var texture = new AceTextureData(4, 4, AceTexturePixelFormat.Dxt1,
            false, true, 0,
            new[] { new byte[] { 0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0 } },
            Array.Empty<AceTextureChannel>());

        var png = AceTexturePngEncoder.Encode(texture);

        Assert.Equal(new byte[] { 137, 80, 78, 71, 13, 10, 26, 10 }, png[..8]);
        Assert.True(png.Length > 60);
    }

    [Fact]
    public void RejectsPackedAceTextureWhoseExpandedRgbaExceedsBrowserLimit()
    {
        var oversized = new AceTextureData(8192, 8192, AceTexturePixelFormat.Dxt1,
            false, true, 0, new[] { Array.Empty<byte>() },
            Array.Empty<AceTextureChannel>());

        Assert.Throws<InvalidDataException>(() =>
            AceTexturePngEncoder.DecodeRgbaBaseLevel(oversized));
    }

    [Fact]
    public void NormalizesPackedAceTextureForWebGlUpload()
    {
        var packed = new AceTextureData(1, 1, AceTexturePixelFormat.Bgr565,
            false, true, 0, new[] { new byte[] { 0x00, 0xF8 } },
            Array.Empty<AceTextureChannel>());

        var normalized = AceTexturePngEncoder.ToWebGlRgba8(packed);

        Assert.Equal(AceTexturePixelFormat.Rgba8, normalized.PixelFormat);
        Assert.False(normalized.IsRawData);
        Assert.Equal(new byte[] { 255, 0, 0, 255 }, normalized.MipLevels[0]);
    }

    [Fact]
    public void PreservesAndDecodesEveryCompressedMipLevel()
    {
        var texture = new AceTextureData(4, 4, AceTexturePixelFormat.Dxt1,
            true, true, 0,
            new[]
            {
                new byte[] { 0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0 },
                new byte[] { 0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0 },
                new byte[] { 0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0 }
            }, Array.Empty<AceTextureChannel>());

        var normalized = AceTexturePngEncoder.ToWebGlRgba8(texture);

        Assert.True(normalized.HasMipMaps);
        Assert.Equal(3, normalized.MipLevels.Count);
        Assert.Equal(4 * 4 * 4, normalized.MipLevels[0].Length);
        Assert.Equal(2 * 2 * 4, normalized.MipLevels[1].Length);
        Assert.Equal(1 * 1 * 4, normalized.MipLevels[2].Length);
    }

    [Fact]
    public void ExposesRgbaPixelsForBrowserUploadFromPackedAceFormats()
    {
        var packed = new AceTextureData(1, 1, AceTexturePixelFormat.Bgr565,
            false, true, 0, new[] { new byte[] { 0x00, 0xF8 } },
            Array.Empty<AceTextureChannel>());

        Assert.Equal(new byte[] { 255, 0, 0, 255 },
            AceTexturePngEncoder.DecodeRgbaBaseLevel(packed));
    }

    [Fact]
    public void ExposesRgbaPixelsForBrowserUploadFromDxtAceFormats()
    {
        var dxt1 = new AceTextureData(4, 4, AceTexturePixelFormat.Dxt1,
            false, true, 0,
            new[] { new byte[] { 0x00, 0xF8, 0x00, 0xF8, 0, 0, 0, 0 } },
            Array.Empty<AceTextureChannel>());

        var rgba = AceTexturePngEncoder.DecodeRgbaBaseLevel(dxt1);

        Assert.Equal(4 * 4 * 4, rgba.Length);
        Assert.Equal(new byte[] { 255, 0, 0, 255 }, rgba[..4]);
    }

    [Fact]
    public void DecodesPremultipliedDxt2AndDxt4BlocksToStraightAlpha()
    {
        var dxt2 = new AceTextureData(4, 4, AceTexturePixelFormat.Dxt2,
            false, true, 8,
            new[] { new byte[] { 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88, 0x88,
                0x00, 0x40, 0x00, 0x00, 0, 0, 0, 0 } },
            Array.Empty<AceTextureChannel>());
        var dxt4 = new AceTextureData(4, 4, AceTexturePixelFormat.Dxt4,
            false, true, 8,
            new[] { new byte[] { 136, 0, 0, 0, 0, 0, 0, 0,
                0x00, 0x40, 0x00, 0x00, 0, 0, 0, 0 } },
            Array.Empty<AceTextureChannel>());

        var dxt2Pixel = AceTexturePngEncoder.DecodeRgbaBaseLevel(dxt2)[..4];
        var dxt4Pixel = AceTexturePngEncoder.DecodeRgbaBaseLevel(dxt4)[..4];

        Assert.Equal(new byte[] { 124, 0, 0, 136 }, dxt2Pixel);
        Assert.Equal(new byte[] { 124, 0, 0, 136 }, dxt4Pixel);
    }

    [Fact]
    public void DecodesDxt3AndDxt5AlphaBlocks()
    {
        var dxt3 = new AceTextureData(4, 4, AceTexturePixelFormat.Dxt3,
            false, true, 8,
            new[] { new byte[] { 255, 255, 255, 255, 255, 255, 255, 255, 0, 248, 0, 248, 0, 0, 0, 0 } },
            Array.Empty<AceTextureChannel>());
        var dxt5 = new AceTextureData(4, 4, AceTexturePixelFormat.Dxt5,
            false, true, 8,
            new[] { new byte[] { 255, 0, 0, 0, 0, 0, 0, 0, 0, 248, 0, 248, 0, 0, 0, 0 } },
            Array.Empty<AceTextureChannel>());

        Assert.True(AceTexturePngEncoder.Encode(dxt3).Length > 60);
        Assert.True(AceTexturePngEncoder.Encode(dxt5).Length > 60);
    }
}

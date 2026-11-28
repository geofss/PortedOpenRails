using System.Buffers.Binary;
using System.Text;
using OpenRails.Web.Content;

namespace OpenRails.Web.Parsing;

/// <summary>
/// Reads legacy and DX10 DDS 2D textures. BC1-BC3 payloads retain their block
/// representation until the shared WebGL RGBA8 conversion stage; supported
/// uncompressed layouts are normalized while reading.
/// </summary>
public sealed class DdsTextureReader
{
    private const int MaximumDimension = 16384;
    private const int MaximumTextureBytes = 128 * 1024 * 1024;
    private const uint FourCcFlag = 0x4;
    private const uint RgbFlag = 0x40;
    private const uint AlphaPixelsFlag = 0x1;
    private const uint DdpfLuminance = 0x20000;

    public AceTextureData Read(IVirtualContentStore store, string path)
    {
        ArgumentNullException.ThrowIfNull(store);
        using var stream = store.OpenRead(VirtualPath.Normalize(path));
        return Read(stream, path);
    }

    public AceTextureData Read(Stream input, string sourcePath = "DDS stream")
    {
        ArgumentNullException.ThrowIfNull(input);
        using var reader = new BinaryReader(input, Encoding.ASCII, leaveOpen: true);
        if (Encoding.ASCII.GetString(ReadExactly(reader, 4)) != "DDS ")
            throw Invalid(sourcePath, "invalid magic value");
        if (reader.ReadUInt32() != 124)
            throw Invalid(sourcePath, "invalid header size");

        var flags = reader.ReadUInt32();
        var height = reader.ReadUInt32();
        var width = reader.ReadUInt32();
        var pitchOrLinearSize = reader.ReadUInt32();
        _ = reader.ReadUInt32(); // depth
        var declaredMipCount = reader.ReadUInt32();
        for (var i = 0; i < 11; i++) _ = reader.ReadUInt32();

        if (width == 0 || height == 0 || width > MaximumDimension || height > MaximumDimension)
            throw Invalid(sourcePath, $"dimensions {width}x{height} are outside the supported range");

        if (reader.ReadUInt32() != 32)
            throw Invalid(sourcePath, "invalid pixel-format header");
        var pixelFlags = reader.ReadUInt32();
        var fourCc = Encoding.ASCII.GetString(ReadExactly(reader, 4));
        var rgbBitCount = reader.ReadUInt32();
        var redMask = reader.ReadUInt32();
        var greenMask = reader.ReadUInt32();
        var blueMask = reader.ReadUInt32();
        var alphaMask = reader.ReadUInt32();
        _ = reader.ReadUInt32(); // caps
        _ = reader.ReadUInt32(); // caps2
        _ = reader.ReadUInt32(); // caps3
        _ = reader.ReadUInt32(); // caps4
        _ = reader.ReadUInt32(); // reserved

        var mipCount = declaredMipCount == 0 ? 1U : declaredMipCount;
        var maximumMipCount = 1U + (uint)Math.Floor(Math.Log2(Math.Max(width, height)));
        if (mipCount > maximumMipCount)
            throw Invalid(sourcePath, "declares more mip levels than its dimensions allow");

        if ((pixelFlags & FourCcFlag) != 0)
        {
            var format = ParseFourCc(fourCc, sourcePath);
            if (fourCc == "DX10")
                return ReadDx10(reader, sourcePath, width, height, mipCount);

            return ReadBlockCompressed(reader, sourcePath, width, height, mipCount, format);
        }

        if ((pixelFlags & RgbFlag) == 0 && (pixelFlags & DdpfLuminance) == 0)
            throw Invalid(sourcePath, "uses an unsupported pixel layout");

        return ReadUncompressed(reader, sourcePath, width, height, mipCount,
            flags, pitchOrLinearSize, pixelFlags, rgbBitCount,
            redMask, greenMask, blueMask, alphaMask);
    }

    private static AceTextureData ReadDx10(BinaryReader reader, string sourcePath,
        uint width, uint height, uint mipCount)
    {
        var dxgiFormat = reader.ReadUInt32();
        var resourceDimension = reader.ReadUInt32();
        var miscFlag = reader.ReadUInt32();
        var arraySize = reader.ReadUInt32();
        _ = reader.ReadUInt32(); // miscFlags2
        if (resourceDimension != 3 || arraySize != 1 || (miscFlag & 0x4) != 0)
            throw Invalid(sourcePath, "DX10 DDS must be a single non-cubemap 2D texture");

        var blockFormat = dxgiFormat switch
        {
            71 or 72 => AceTexturePixelFormat.Dxt1,
            74 or 75 => AceTexturePixelFormat.Dxt3,
            77 or 78 => AceTexturePixelFormat.Dxt5,
            _ => (AceTexturePixelFormat?)null
        };
        if (blockFormat is { } compressed)
            return ReadBlockCompressed(reader, sourcePath, width, height, mipCount, compressed);

        var layout = dxgiFormat switch
        {
            28 or 29 => UncompressedLayout.Rgba,
            87 or 91 => UncompressedLayout.Bgra,
            88 or 93 => UncompressedLayout.Bgrx,
            _ => throw Invalid(sourcePath, $"uses unsupported DXGI format {dxgiFormat}")
        };
        return ReadUncompressedLevels(reader, sourcePath, width, height, mipCount, 32,
            layout, 0, 0, 0, 0, 0, layout == UncompressedLayout.Bgrx ? 0U : 1U);
    }

    private static AceTextureData ReadBlockCompressed(BinaryReader reader, string sourcePath,
        uint width, uint height, uint mipCount, AceTexturePixelFormat format)
    {
        var blockBytes = format == AceTexturePixelFormat.Dxt1 ? 8 : 16;
        long totalBytes = 0;
        var levels = new List<byte[]>(checked((int)mipCount));
        var mipWidth = (int)width;
        var mipHeight = (int)height;
        for (var mip = 0; mip < mipCount; mip++)
        {
            var blocksWide = Math.Max(1, (mipWidth + 3) / 4);
            var blocksHigh = Math.Max(1, (mipHeight + 3) / 4);
            var byteCount = checked(blocksWide * blocksHigh * blockBytes);
            totalBytes = checked(totalBytes + byteCount);
            if (totalBytes > MaximumTextureBytes)
                throw Invalid(sourcePath, "exceeds the supported compressed texture memory limit");
            levels.Add(ReadExactly(reader, byteCount));
            mipWidth = Math.Max(1, mipWidth >> 1);
            mipHeight = Math.Max(1, mipHeight >> 1);
        }

        return AceTextureData.CreateOwned((int)width, (int)height, format, mipCount > 1,
            true, format == AceTexturePixelFormat.Dxt1 ? (byte)0 : (byte)8,
            levels, Array.Empty<AceTextureChannel>());
    }

    private static AceTextureData ReadUncompressed(BinaryReader reader, string sourcePath,
        uint width, uint height, uint mipCount, uint headerFlags, uint pitchOrLinearSize,
        uint pixelFlags, uint bits, uint redMask, uint greenMask, uint blueMask, uint alphaMask)
    {
        if ((pixelFlags & DdpfLuminance) != 0)
        {
            if (bits != 8 || redMask is not (0 or 0xFF))
                throw Invalid(sourcePath, "uses unsupported luminance channel masks");
            return ReadUncompressedLevels(reader, sourcePath, width, height, mipCount,
                8, UncompressedLayout.Luminance, headerFlags, pitchOrLinearSize,
                redMask, greenMask, blueMask, alphaMask);
        }

        var layout = bits switch
        {
            32 when redMask == 0x000000FF && greenMask == 0x0000FF00 &&
                    blueMask == 0x00FF0000 && (alphaMask == 0xFF000000 || alphaMask == 0) => UncompressedLayout.Rgba,
            32 when redMask == 0x00FF0000 && greenMask == 0x0000FF00 &&
                    blueMask == 0x000000FF && (alphaMask == 0xFF000000 || alphaMask == 0) => UncompressedLayout.Bgra,
            24 when redMask == 0x000000FF && greenMask == 0x0000FF00 &&
                    blueMask == 0x00FF0000 => UncompressedLayout.Rgb24,
            24 when redMask == 0x00FF0000 && greenMask == 0x0000FF00 &&
                    blueMask == 0x000000FF => UncompressedLayout.Bgr24,
            16 when redMask == 0xF800 && greenMask == 0x07E0 && blueMask == 0x001F => UncompressedLayout.Rgb565,
            16 or 24 or 32 when HasValidChannelMasks(bits, redMask, greenMask, blueMask, alphaMask) => UncompressedLayout.Masked,
            _ => throw Invalid(sourcePath, $"uses unsupported {bits}-bit channel masks")
        };
        return ReadUncompressedLevels(reader, sourcePath, width, height, mipCount,
            bits, layout, headerFlags, pitchOrLinearSize,
            redMask, greenMask, blueMask, alphaMask);
    }

    private static AceTextureData ReadUncompressedLevels(BinaryReader reader, string sourcePath,
        uint width, uint height, uint mipCount, uint bits, UncompressedLayout layout,
        uint headerFlags, uint pitchOrLinearSize, uint redMask, uint greenMask,
        uint blueMask, uint alphaMask)
    {
        var levels = new List<byte[]>(checked((int)mipCount));
        long totalBytes = 0;
        var mipWidth = (int)width;
        var mipHeight = (int)height;
        for (var mip = 0; mip < mipCount; mip++)
        {
            var sourceRowBytes = checked((mipWidth * (int)bits + 7) / 8);
            var rowPitch = sourceRowBytes;
            if (mip == 0 && (headerFlags & 0x8) != 0 && pitchOrLinearSize >= sourceRowBytes &&
                pitchOrLinearSize <= sourceRowBytes + 4096)
                rowPitch = (int)pitchOrLinearSize;
            var sourceLength = checked(rowPitch * mipHeight);
            totalBytes = checked(totalBytes + (long)mipWidth * mipHeight * 4);
            if (totalBytes > MaximumTextureBytes)
                throw Invalid(sourcePath, "exceeds the supported decoded texture memory limit");

            var rgba = new byte[checked(mipWidth * mipHeight * 4)];
            var row = new byte[rowPitch];
            for (var y = 0; y < mipHeight; y++)
            {
                ReadExactly(reader, row, rowPitch);
                for (var x = 0; x < mipWidth; x++)
                {
                    var src = x * (int)bits / 8;
                    var dst = (y * mipWidth + x) * 4;
                    switch (layout)
                    {
                        case UncompressedLayout.Rgba:
                            rgba[dst] = row[src];
                            rgba[dst + 1] = row[src + 1];
                            rgba[dst + 2] = row[src + 2];
                            rgba[dst + 3] = bits == 32 && alphaMask != 0 ? row[src + 3] : (byte)255;
                            break;
                        case UncompressedLayout.Bgra:
                        case UncompressedLayout.Bgrx:
                            rgba[dst] = row[src + 2];
                            rgba[dst + 1] = row[src + 1];
                            rgba[dst + 2] = row[src];
                            rgba[dst + 3] = layout == UncompressedLayout.Bgra && alphaMask != 0 ? row[src + 3] : (byte)255;
                            break;
                        case UncompressedLayout.Rgb24:
                            rgba[dst] = row[src]; rgba[dst + 1] = row[src + 1]; rgba[dst + 2] = row[src + 2]; rgba[dst + 3] = 255;
                            break;
                        case UncompressedLayout.Bgr24:
                            rgba[dst] = row[src + 2]; rgba[dst + 1] = row[src + 1]; rgba[dst + 2] = row[src]; rgba[dst + 3] = 255;
                            break;
                        case UncompressedLayout.Rgb565:
                            var packed = BinaryPrimitives.ReadUInt16LittleEndian(row.AsSpan(src, 2));
                            rgba[dst] = (byte)((((packed >> 11) & 31) << 3) | (((packed >> 11) & 31) >> 2));
                            rgba[dst + 1] = (byte)((((packed >> 5) & 63) << 2) | (((packed >> 5) & 63) >> 4));
                            rgba[dst + 2] = (byte)(((packed & 31) << 3) | ((packed & 31) >> 2));
                            rgba[dst + 3] = 255;
                            break;
                        case UncompressedLayout.Luminance:
                            rgba[dst] = rgba[dst + 1] = rgba[dst + 2] = row[src];
                            rgba[dst + 3] = 255;
                            break;
                        case UncompressedLayout.Masked:
                            var packedValue = bits switch
                            {
                                16 => BinaryPrimitives.ReadUInt16LittleEndian(row.AsSpan(src, 2)),
                                24 => (uint)(row[src] | row[src + 1] << 8 | row[src + 2] << 16),
                                32 => BinaryPrimitives.ReadUInt32LittleEndian(row.AsSpan(src, 4)),
                                _ => 0U
                            };
                            rgba[dst] = ExtractChannel(packedValue, redMask);
                            rgba[dst + 1] = ExtractChannel(packedValue, greenMask);
                            rgba[dst + 2] = ExtractChannel(packedValue, blueMask);
                            rgba[dst + 3] = alphaMask == 0 ? (byte)255 : ExtractChannel(packedValue, alphaMask);
                            break;
                    }
                }
            }
            levels.Add(rgba);
            mipWidth = Math.Max(1, mipWidth >> 1);
            mipHeight = Math.Max(1, mipHeight >> 1);
        }

        return AceTextureData.CreateOwned((int)width, (int)height, AceTexturePixelFormat.Rgba8,
            mipCount > 1, false, (byte)(alphaMask != 0 ? 8 : 0), levels,
            Array.Empty<AceTextureChannel>());
    }

    private static bool HasValidChannelMasks(uint bits, uint red, uint green, uint blue, uint alpha)
    {
        var validBits = bits == 32 ? uint.MaxValue : (1U << (int)bits) - 1U;
        var masks = new[] { red, green, blue, alpha };
        if (red == 0 || green == 0 || blue == 0 || masks.Any(mask => (mask & ~validBits) != 0))
            return false;
        for (var i = 0; i < masks.Length; i++)
        {
            if (masks[i] == 0) continue;
            if (!IsContiguousMask(masks[i])) return false;
            for (var j = i + 1; j < masks.Length; j++)
                if ((masks[i] & masks[j]) != 0) return false;
        }
        return true;
    }

    private static bool IsContiguousMask(uint mask)
    {
        while ((mask & 1U) == 0) mask >>= 1;
        return (mask & (mask + 1U)) == 0;
    }

    private static byte ExtractChannel(uint packed, uint mask)
    {
        var shift = 0;
        while (((mask >> shift) & 1U) == 0) shift++;
        var maximum = mask >> shift;
        var value = (packed & mask) >> shift;
        return (byte)Math.Round(value * 255d / maximum);
    }

    private static AceTexturePixelFormat ParseFourCc(string fourCc, string sourcePath) => fourCc switch
    {
        "DXT1" => AceTexturePixelFormat.Dxt1,
        "DXT2" => AceTexturePixelFormat.Dxt2,
        "DXT3" => AceTexturePixelFormat.Dxt3,
        "DXT4" => AceTexturePixelFormat.Dxt4,
        "DXT5" => AceTexturePixelFormat.Dxt5,
        "DX10" => AceTexturePixelFormat.Rgba8, // sentinel; DX10 extension is parsed separately
        _ => throw Invalid(sourcePath, $"uses unsupported FourCC '{fourCc}'")
    };

    private static void ReadExactly(BinaryReader reader, byte[] destination, int count)
    {
        var offset = 0;
        while (offset < count)
        {
            var read = reader.Read(destination, offset, count - offset);
            if (read == 0) throw new EndOfStreamException("DDS texture ended before the declared mip data was complete.");
            offset += read;
        }
    }

    private static byte[] ReadExactly(BinaryReader reader, int count)
    {
        if (count < 0 || count > MaximumTextureBytes)
            throw new InvalidDataException($"DDS byte count {count} is outside the supported range.");
        var bytes = reader.ReadBytes(count);
        if (bytes.Length != count)
            throw new EndOfStreamException($"DDS texture ended after {bytes.Length} of {count} requested bytes.");
        return bytes;
    }

    private static InvalidDataException Invalid(string path, string reason) =>
        new($"DDS texture '{path}' {reason}.");

    private enum UncompressedLayout { Rgba, Bgra, Bgrx, Rgb24, Bgr24, Rgb565, Luminance, Masked }
}

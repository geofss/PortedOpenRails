using System.Text;
using OpenRails.Web.Content;

namespace OpenRails.Web.Parsing;

/// <summary>Reads common block-compressed DDS textures into the shared ACE texture representation.</summary>
public sealed class DdsTextureReader
{
    private const int MaximumDimension = 16384;
    private const int MaximumTextureBytes = 128 * 1024 * 1024;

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
            throw new InvalidDataException($"DDS texture '{sourcePath}' has an invalid magic value.");
        if (reader.ReadUInt32() != 124)
            throw new InvalidDataException($"DDS texture '{sourcePath}' has an invalid header size.");

        _ = reader.ReadUInt32(); // flags
        var height = reader.ReadUInt32();
        var width = reader.ReadUInt32();
        _ = reader.ReadUInt32(); // pitch or linear size
        _ = reader.ReadUInt32(); // depth
        var declaredMipCount = reader.ReadUInt32();
        for (var i = 0; i < 11; i++) _ = reader.ReadUInt32();

        if (width == 0 || height == 0 || width > MaximumDimension || height > MaximumDimension)
            throw new InvalidDataException($"DDS texture dimensions {width}x{height} are outside the supported range.");

        if (reader.ReadUInt32() != 32)
            throw new InvalidDataException($"DDS texture '{sourcePath}' has an invalid pixel-format header.");
        var pixelFlags = reader.ReadUInt32();
        var fourCc = Encoding.ASCII.GetString(ReadExactly(reader, 4));
        _ = reader.ReadUInt32(); // RGB bit count
        for (var i = 0; i < 4; i++) _ = reader.ReadUInt32(); // channel masks
        for (var i = 0; i < 5; i++) _ = reader.ReadUInt32(); // caps and reserved

        if ((pixelFlags & 0x4) == 0)
            throw new InvalidDataException($"DDS texture '{sourcePath}' is not FourCC block-compressed data.");
        var format = fourCc switch
        {
            "DXT1" => AceTexturePixelFormat.Dxt1,
            "DXT2" => AceTexturePixelFormat.Dxt2,
            "DXT3" => AceTexturePixelFormat.Dxt3,
            "DXT4" => AceTexturePixelFormat.Dxt4,
            "DXT5" => AceTexturePixelFormat.Dxt5,
            _ => throw new InvalidDataException($"DDS texture '{sourcePath}' uses unsupported FourCC '{fourCc}'.")
        };

        var mipCount = declaredMipCount == 0 ? 1U : declaredMipCount;
        var maximumMipCount = 1U + (uint)Math.Floor(Math.Log2(Math.Max(width, height)));
        if (mipCount > maximumMipCount)
            throw new InvalidDataException($"DDS texture '{sourcePath}' declares more mip levels than its dimensions allow.");

        var blockBytes = format == AceTexturePixelFormat.Dxt1 ? 8 : 16;
        long totalBytes = 0;
        var mipLevels = new List<byte[]>(checked((int)mipCount));
        var mipWidth = (int)width;
        var mipHeight = (int)height;
        for (var mip = 0; mip < mipCount; mip++)
        {
            var blocksWide = Math.Max(1, (mipWidth + 3) / 4);
            var blocksHigh = Math.Max(1, (mipHeight + 3) / 4);
            var byteCount = checked(blocksWide * blocksHigh * blockBytes);
            totalBytes = checked(totalBytes + byteCount);
            if (totalBytes > MaximumTextureBytes)
                throw new InvalidDataException($"DDS texture '{sourcePath}' exceeds the supported compressed texture memory limit.");
            mipLevels.Add(ReadExactly(reader, byteCount));
            mipWidth = Math.Max(1, mipWidth >> 1);
            mipHeight = Math.Max(1, mipHeight >> 1);
        }

        return AceTextureData.CreateOwned((int)width, (int)height, format, mipCount > 1,
            true, format == AceTexturePixelFormat.Dxt1 ? (byte)0 : (byte)8, mipLevels,
            Array.Empty<AceTextureChannel>());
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
}

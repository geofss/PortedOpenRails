using OpenRails.Web.Multiplayer;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class OpenRailsProtocolTests
{
    [Theory]
    [InlineData("MOVE", "user 0 0")]
    [InlineData("SWITCHSTATES", "0 1")]
    [InlineData("SIGNALSTATES", "0 2")]
    [InlineData("TEXT", "user hello")]
    [InlineData("LOCOINFO", "user loco")]
    [InlineData("ALIVE", "user")]
    [InlineData("TRAIN", "payload")]
    [InlineData("PLAYER", "payload")]
    [InlineData("PLAYERTRAINSW", "payload")]
    [InlineData("ORGSWITCH", "payload")]
    [InlineData("SWITCH", "payload")]
    [InlineData("RESETSIGNAL", "payload")]
    [InlineData("REMOVETRAIN", "payload")]
    [InlineData("SERVER", "payload")]
    [InlineData("MESSAGE", "user text")]
    [InlineData("EVENT", "payload")]
    [InlineData("UNCOUPLE", "payload")]
    [InlineData("COUPLE", "payload")]
    [InlineData("GETTRAIN", "payload")]
    [InlineData("UPDATETRAIN", "payload")]
    [InlineData("CONTROL", "payload")]
    [InlineData("LOCCHANGE", "payload")]
    [InlineData("QUIT", "payload")]
    [InlineData("LOST", "payload")]
    [InlineData("AVATAR", "payload")]
    [InlineData("WEATHER", "payload")]
    [InlineData("AIDER", "payload")]
    [InlineData("SIGNALCHANGE", "payload")]
    [InlineData("EXHAUST", "payload")]
    [InlineData("FLIP", "payload")]
    [InlineData("MOVINGTBL", "payload")]
    public void ParsesEveryNativeMessageDecodeCommand(string command, string payload)
    {
        var parsed = OpenRailsProtocol.Parse(command + " " + payload);
        Assert.Equal(command, parsed.Command);
        Assert.Equal(payload, parsed.Payload);
        Assert.Equal(command + " " + payload, OpenRailsProtocol.Compose(parsed.Command, parsed.Payload));
    }

    [Theory]
    [InlineData("")]
    [InlineData("MOVE")]
    [InlineData("NOT_A_NATIVE_COMMAND payload")]
    [InlineData(" MOVE payload")]
    public void RejectsMalformedOrUnknownCommands(string message)
        => Assert.Throws<InvalidDataException>(() => OpenRailsProtocol.Parse(message));
}

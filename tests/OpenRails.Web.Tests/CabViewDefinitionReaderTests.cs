using System.IO.Compression;
using System.Text;
using OpenRails.Web.Content;
using OpenRails.Web.Parsing;
using Xunit;

namespace OpenRails.Web.Tests;

public sealed class CabViewDefinitionReaderTests
{
    [Fact]
    public void ReadsCabPositionsDirectionsImagesAndFunctionalControlDefinitions()
    {
        using var store = CreateStore(
            ("TRAINS/TRAINSET/DEMO/CABVIEW.CVF", """
                SIMISA@@@@@@@@@@JINX0t1t______
                Tr_CabViewFile (
                    Position ( 0 2.4 0.5 )
                    Direction ( 0 0 0 )
                    CabViewFile ( cabview/Front.ace )
                    CabViewControls ( 1
                        Gauge (
                            Type ( SPEEDOMETER )
                            Position ( 10 20 100 100 )
                            ScaleRange ( 0 160 )
                            NumPositions ( 4 0 2 5 7 )
                            NumValues ( 4 0 50 100 160 )
                            Graphic ( cabview/Speed.ace )
                            OrTSLabel ( Speed )
                            MouseControl ( 1 )
                            ORTSScreenPage ( Main )
                            ORTSScreenPage ( Engine )
                            ORTSNewScreenPage ( Engine 1 )
                            ORTSDisplay ( 2 )
                            ORTSCabViewpoint ( 1 )
                            ORTSParameter1 ( 0.75 )
                            ORTSUnitsExponent ( 2 )
                            ORTSUnitsScaleFactor ( 0.5 )
                            ORTSUnitsOffset ( 1.25 )
                            ORTSCycleTime ( 0.2 )
                            DisabledIfCabPowerSupplyOff ( 1 )
                            HideIfDisabled ( 1 )
                            ValueIfDisabled ( -1 )
                        )
                    )
                    ORTSCabViewControls ( 1
                        Gauge (
                            Type ( BRAKEPIPE )
                            Position ( 0 0 10 10 )
                        )
                    )
                )
                """),
            ("TRAINS/TRAINSET/DEMO/cabview/Front1024.ace", "texture"));

        var cab = new CabViewDefinitionReader().Read(store, "TRAINS/TRAINSET/DEMO/CABVIEW.CVF");

        Assert.Single(cab.Locations);
        Assert.Equal(2.4f, cab.Locations[0].Y);
        Assert.Single(cab.Directions);
        Assert.Equal("TRAINS/TRAINSET/DEMO/cabview/Front1024.ace", cab.Views[0].DayImagePath);
        Assert.Equal("TRAINS/TRAINSET/DEMO/cabview/NIGHT/Front1024.ace", cab.Views[0].NightImagePath);
        Assert.Equal("TRAINS/TRAINSET/DEMO/cabview/CABLIGHT/Front1024.ace", cab.Views[0].CabLightImagePath);
        Assert.Equal(2, cab.ControlBlockCount);
        Assert.Equal(2, cab.Controls.Count);
        var speedometer = Assert.Single(cab.Controls, control => control.ControlType == "SPEEDOMETER");
        Assert.Contains(cab.Controls, control => control.ControlType == "BRAKEPIPE");
        Assert.Equal("gauge", speedometer.Kind);
        Assert.Equal("SPEEDOMETER", speedometer.ControlType);
        Assert.Equal("Speed", speedometer.Label);
        Assert.Equal(10, speedometer.X);
        Assert.Equal(20, speedometer.Y);
        Assert.Equal(160, speedometer.Maximum);
        Assert.Equal(new[] { 0, 2, 5, 7 }, speedometer.Positions);
        Assert.Equal(new[] { 0d, 50d, 100d, 160d }, speedometer.Values);
        Assert.Equal("TRAINS/TRAINSET/DEMO/cabview/Speed.ace", speedometer.GraphicPath);
        Assert.True(speedometer.MouseControl);
        Assert.Equal("Main", speedometer.ScreenPage);
        Assert.Equal(new[] { "Main", "Engine" }, speedometer.ScreenPages);
        Assert.Equal("Engine", speedometer.NewScreenPage);
        Assert.Equal(1, speedometer.NewScreenDisplay);
        Assert.Equal(2, speedometer.Display);
        Assert.Equal(1, speedometer.CabViewpoint);
        Assert.Equal(0.75, speedometer.Parameter1);
        Assert.Equal(2, speedometer.UnitsExponent);
        Assert.Equal(0.5, speedometer.UnitsScale);
        Assert.Equal(1.25, speedometer.UnitsOffset);
        Assert.Equal(0.2f, (float)speedometer.CycleTime);
        Assert.True(speedometer.DisabledIfCabPowerSupplyOff);
        Assert.True(speedometer.HideIfDisabled);
        Assert.Equal(-1d, speedometer.ValueIfDisabled!.Value);
    }

    [Fact]
    public void ExpandsNativeDialClockIntoTypedHourMinuteAndSecondDials()
    {
        using var store = CreateStore(("CLOCK.CVF", """
            SIMISA@@@@@@@@@@JINX0t1t______
            Tr_CabViewFile (
                CabViewControls ( 1
                    DialClock (
                        Hours ( Position ( 0 0 10 10 ) )
                        Minutes ( Position ( 10 0 10 10 ) )
                        Seconds ( Position ( 20 0 10 10 ) )
                    )
                )
            )
            """));

        var cab = new CabViewDefinitionReader().Read(store, "CLOCK.CVF");

        Assert.Equal(3, cab.Controls.Count);
        Assert.Equal("ORTS_HOURDIAL", cab.Controls[0].ControlType);
        Assert.Equal(12, cab.Controls[0].Maximum);
        Assert.Equal("ORTS_MINUTEDIAL", cab.Controls[1].ControlType);
        Assert.Equal(60, cab.Controls[1].Maximum);
        Assert.Equal("ORTS_SECONDDIAL", cab.Controls[2].ControlType);
        Assert.Equal(60, cab.Controls[2].Maximum);
    }

    [Fact]
    public void ParsesNativeAnimatedDisplayStatesAndCycleTiming()
    {
        using var store = CreateStore(("ANIMATED.CVF", """
            SIMISA@@@@@@@@@@JINX0t1t______
            Tr_CabViewFile (
                CabViewControls ( 1
                    ORTSAnimatedDisplay (
                        Type ( WHEELSLIP )
                        Position ( 0 0 20 20 )
                        Graphic ( wheel.ace )
                        ORTSCycleTime ( 0.25 )
                        States ( 4 2 2
                            State ( Style ( 0 ) SwitchVal ( 0 ) )
                            State ( Style ( 1 ) SwitchVal ( 1 ) )
                            State ( Style ( 2 ) SwitchVal ( 2 ) )
                            State ( Style ( 3 ) SwitchVal ( 3 ) )
                        )
                    )
                )
            )
            """));

        var animated = Assert.Single(new CabViewDefinitionReader().Read(store, "ANIMATED.CVF").Controls);
        Assert.Equal(4, animated.Frames);
        Assert.Equal(2, animated.FramesX);
        Assert.Equal(2, animated.FramesY);
        Assert.Equal(0.25, animated.CycleTime);
        Assert.Equal(new[] { 0d, 1d, 2d, 3d }, animated.Values);
        Assert.Equal(new[] { 0, 1, 2, 3 }, animated.StateStyles);
    }

    [Fact]
    public void ReadsNativeDialSweepAndPivot()
    {
        using var store = CreateStore(("DIAL.CVF", """
            SIMISA@@@@@@@@@@JINX0t1t______
            Tr_CabViewFile (
                CabViewControls ( 1
                    Dial (
                        Type ( SPEEDOMETER )
                        Position ( 0 0 20 40 )
                        ScaleRange ( 0 100 )
                        Pivot ( 18 )
                        ScalePos ( 35 325 )
                        DirIncrease ( 1 )
                        ORTSAngle ( 12.5 )
                    )
                )
            )
            """));

        var dial = Assert.Single(new CabViewDefinitionReader().Read(store, "DIAL.CVF").Controls);
        Assert.Equal(18, dial.Pivot);
        Assert.Equal(35, dial.ScaleFromDegrees);
        Assert.Equal(325, dial.ScaleToDegrees);
        Assert.Equal(1, dial.Direction);
        Assert.Equal(-12.5, dial.Rotation);
    }

    [Fact]
    public void RejectsCabDefinitionWithUnpairedHeadPositionsAndDirections()
    {
        using var store = CreateStore(("CAB.CVF", """
            SIMISA@@@@@@@@@@JINX0t1t______
            Tr_CabViewFile (
                Position ( 0 0 0 )
            )
            """));
        Assert.Throws<InvalidDataException>(() => new CabViewDefinitionReader().Read(store, "CAB.CVF"));
    }

    private static ZipContentStore CreateStore(params (string Path, string Content)[] files)
    {
        var memory = new MemoryStream();
        using (var archive = new ZipArchive(memory, ZipArchiveMode.Create, leaveOpen: true))
        {
            foreach (var file in files)
            {
                var entry = archive.CreateEntry(file.Path);
                using var stream = entry.Open();
                stream.Write(Encoding.UTF8.GetBytes(file.Content));
            }
        }
        memory.Position = 0;
        return new ZipContentStore(memory);
    }
}

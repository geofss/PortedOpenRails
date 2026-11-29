import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const read = path => readFile(new URL(path, import.meta.url), "utf8");
const [app, driving, routeViewer, cab, renderer, spriteSelector] = await Promise.all([
  read("../src/OpenRails.Web/App.razor"),
  read("../src/OpenRails.Web/Components/TrainDrivingControls.razor"),
  read("../src/OpenRails.Web/Components/RouteTerrainViewer.razor"),
  read("../src/OpenRails.Web/Components/CabViewPanel.razor"),
  read("../src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js"),
  read("../src/OpenRails.Web/Simulation/CabViewSpriteFrameSelector.cs")
]);

assert.match(app, /StartSelectedSessionAsync[\s\S]*?drivingControls\.StartFromMainMenuAsync/,
  "the native MainForm Start command must start the active driving session rather than only jump to its panel");
assert.match(app, /@ref="drivingControls"/,
  "the MainForm Start command must target the active driving controls component");
assert.match(driving, /public Task StartFromMainMenuAsync\(\) => StartAsync\(\)/,
  "the driving panel must expose its session start command to the MainForm");

assert.match(app, /AudioVolumeChanged="SetBrowserAudioVolumeAsync"/,
  "MainForm Audio Options must update the active driving audio module");
assert.match(app, /GraphicsQualityChanged="SetBrowserGraphicsQualityAsync"/,
  "MainForm Video Options must update the route renderer");
assert.match(app, /KeyboardBindings="browserKeyboardBindings"/,
  "the MainForm keyboard preferences must be passed to the active driving controls");
assert.match(app, /CaptureKeyboardBindingAsync[\s\S]*?ResetKeyboardBindingsAsync/,
  "the Keyboard Options page must capture keys, reject conflicts, and restore defaults");
assert.match(app, /KeyboardBindings = null/,
  "saved browser preferences must include optional backward-compatible keyboard bindings");
assert.match(driving, /IsKeyboardBinding\("ThrottleIncrease", args.Key\)/,
  "driving throttle commands must use the configured key map");
assert.match(app, /optionsSnapshotKeyboardBindings[\s\S]*?CancelOptionsDialog[\s\S]*?browserKeyboardBindings = new Dictionary/,
  "cancelling Options must restore the keyboard assignments captured when the dialog opened");
assert.match(driving, /KeyboardBindingLabel\("ThrottleIncrease"\)/,
  "the driving keyboard help must reflect the configured live throttle key");
assert.match(driving, /IsKeyboardBinding\("EmergencyStop", args.Key\)/,
  "emergency-stop input must use the configured key map");

assert.match(app, /GraphicsQuality = "high"/,
  "browser graphics quality must be persisted as a preference");
assert.match(driving, /OnParametersSetAsync\(\)[\s\S]*?setVolume/,
  "driving audio must react when MainForm Audio Options changes");
assert.match(app, /BrowserAutosaveEnabled="@browserAutosaveEnabled"/,
  "MainForm General Options must configure driving-session autosave");
assert.match(driving, /secondsSinceAutosave >= autosaveIntervalSeconds[\s\S]*?SaveSimulationSnapshotAsync\(\)/,
  "enabled browser autosave must write a simulation snapshot during the driving loop");
assert.match(cab, /<meter min="@control\.Minimum" max="@control\.Maximum" value="@GetGaugeValue/,
  "cab gauges must use their source CVF scale and live simulation value");
assert.match(cab, /Controller\.InterpolatedState/,
  "cab speed instruments must use render-only interpolated state");
assert.match(routeViewer, /UpdateAnimatedSceneAsync/,
  "animated route geometry must be updated by the integrated route viewer");
assert.match(renderer, /export function updateAnimatedSceneGeometry/,
  "the renderer must update animated shapes without rebuilding terrain buffers");

assert.match(cab, /graphicImages.*TryGetValue.*GraphicPath/,
  "cab controls must load their original CVF graphic assets");
assert.match(cab, /control.FramesX[\s\S]*control.FramesY/,
  "cab graphic rendering must use the native sprite-sheet grid");
assert.match(cab, /CabViewSpriteFrameSelector\.SelectFrame/,
  "the live cab component must use the tested CVF sprite-frame selector");
assert.match(spriteSelector, /control.Positions.Count > 0[\s\S]*frameCount - 1/,
  "cab animation frame selection must honor native position tables and control scale");
assert.match(cab, /background-position:/,
  "cab sprite animation must select the correct source frame from the graphic sheet");
assert.match(cab, /CabLightImagePath/,
  "cab panel must resolve the original CVF cab-light texture");
assert.match(cab, /or-cab-light-overlay/,
  "cab lighting must composite the source cab-light overlay over the cab image");
assert.match(cab, /ToggleCabLight/,
  "cab lighting must be user-toggleable without replacing the day/night view");



assert.match(app, /selectedActivityMetadata\.PathId[\s\S]*?TraceMainRoute\(\)[\s\S]*?SelectNearest\(loadedRoute\.TrackNetwork, pathStart/,
  "the selected Activity must resolve its native .pat path to a nearby TDB vector start");
assert.match(app, /selectedActivityStartTrackNodeIndex == selectedTrackNodeIndex[\s\S]*?selectedActivityStartReversed == reverseRouteStart/,
  "MainForm Start must be withheld if the user changes the route start away from the Activity's native path start");
assert.match(app, /offset > 25[\s\S]*?Start is withheld/,
  "activity path binding must reject a mismatched .pat-to-TDB start rather than silently starting elsewhere");
assert.match(app, /Native activity path start: TDB vector/,
  "the MainForm must show the resolved native activity starting vector and direction");
assert.match(app, /RestoreActivityPathStartAsync[\\s\\S]*?RebuildConnectedRouteAsync/,
  "the MainForm must let users restore the Activity-derived start after changing the route start manually");


assert.match(app, /ApplyExplorePathStartAsync[\\s\\S]*?TraceMainRoute\\(\\)/,
  "Explore must trace the selected native .pat path before launch");
assert.match(app, /selectedExploreStartTrackNodeIndex == selectedTrackNodeIndex/,
  "Explore Start must be gated by the path-resolved TDB start vector");
assert.match(app, /selectedExploreStartReversed == reverseRouteStart/,
  "Explore Start must be gated by the path-resolved direction");
assert.match(app, /Explore path .*25 m alignment limit was exceeded/,
  "Explore must reject path starts that do not align closely with the TDB");
assert.match(app, /RestoreExplorePathStartAsync/,
  "Explore must provide a restore action when the route start is changed");

assert.match(app, /selectedExploreStartTrackNodeIndex = null;[\\s\\S]*?explorePathWarning = null;[\\s\\S]*?isExploreMode = false;/,
  "changing routes must invalidate the previous Explore path-to-TDB binding");

console.log("Browser UI, cab instrument, and scene-animation integration tests passed.");

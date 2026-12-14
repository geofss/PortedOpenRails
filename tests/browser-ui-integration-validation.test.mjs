import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const read = path => readFile(new URL(path, import.meta.url), "utf8");
const [app, driving, routeViewer, cab, renderer, spriteSelector, dataLogger, routeLoaderSource, css] = await Promise.all([
  read("../src/OpenRails.Web/App.razor"),
  read("../src/OpenRails.Web/Components/TrainDrivingControls.razor"),
  read("../src/OpenRails.Web/Components/RouteTerrainViewer.razor"),
  read("../src/OpenRails.Web/Components/CabViewPanel.razor"),
  read("../src/OpenRails.Web/wwwroot/js/route-terrain-renderer.js"),
  read("../src/OpenRails.Web/Simulation/CabViewSpriteFrameSelector.cs"),
  read("../src/OpenRails.Web/wwwroot/js/train-data-logger.js"),
  read("../src/OpenRails.Web/Parsing/RouteLoader.cs"),
  read("../src/OpenRails.Web/wwwroot/css/app.css")
]);

assert.match(app, /class="or-menu-command primary" @onclick="StartSelectedSessionAsync" disabled="@\(isLoading \|\| !CanStartSelectedMode \|\| drivingControls is null\)"/,
  "the launcher Start button must use the same complete session-readiness predicate as the click handler");
assert.match(app, /private Task StartSelectedSessionAsync\(\)[\s\S]*?_ = StartSelectedSessionAfterPaintAsync\(controls\);[\s\S]*?private async Task StartSelectedSessionAfterPaintAsync[\s\S]*?await controls\.StartFromMainMenuAsync\(\)/,
  "the native MainForm Start command must start the active driving session rather than only jump to its panel");
assert.match(app, /@ref="drivingControls"/,
  "the MainForm Start command must target the active driving controls component");

assert.match(app, /@if \(!simulationStarted\)[\s\S]*?<main class="shell">[\s\S]*?<\/main>\s*}\s*@if \(loadedRoute is not null\)\s*{\s*<section class="simulation-screen[\s\S]*?hidden="@\(!simulationStarted && !simulationPreflight\)"/,
  "the launcher must remain visible during renderer preflight and switch to the dedicated simulation after the first frame");
assert.match(app, /private Task StartSelectedSessionAsync\(\)[\s\S]*?simulationPreflight = true[\s\S]*?_ = StartSelectedSessionAfterPaintAsync\(controls\);/,
  "Start must show the launcher preflight state before starting the driving session");
assert.match(app, /private Task OnSimulationFirstFrameReady\(\)[\s\S]*?simulationPreflight = false;[\s\S]*?simulationStarted = true;/,
  "the launcher must switch to full simulation only after the first 3D frame is ready");
assert.match(app, /automaticRendererRetries < 1[\s\S]*?simulationRendererAttempt\+\+[\s\S]*?simulationRendererMountRequested = true/,
  "a failed first renderer attempt must automatically remount a clean renderer once before showing a fatal error");
assert.match(app, /Retry 3D loading[\s\S]*?RetrySimulationRendererAsync/,
  "the fatal renderer error must expose a working manual retry action");
assert.match(app, /@key="simulationRendererAttempt"/,
  "each renderer retry must create a fresh component and WebGL lifecycle");
assert.match(routeViewer, /FirstFrameReady\.InvokeAsync\(\)/,
  "the renderer must signal the launcher only after its first successful draw");
assert.match(app, /SessionTerrainSeasonFolder="@ActivityTerrainSeasonFolder"/,
  "the selected activity/timetable terrain season must be passed as a bound value, not a literal parameter name");
assert.match(routeViewer, /ReadDiagnosticInt\(frameDiagnostics, "rollingStockBatches"\)/,
  "the first playable 3D frame must contain accepted rolling-stock geometry, not only terrain or a track overlay");
assert.match(routeViewer, /Route\.TerrainTiles\.Found\.FirstOrDefault\(\)[\s\S]*?setCameraFocus[\s\S]*?UpdateTerrainViewportAsync\(initialPosition\)/,
  "viewport-streamed routes must seed the initial camera from a discovered terrain tile and load its meshes before building the first frame");
assert.match(css, /\.simulation-screen\.simulation-preflight:not\(\[hidden\]\)\s*\{[^}]*position:\s*fixed;[^}]*inset:\s*0;[^}]*width:\s*100vw;[^}]*height:\s*100vh;[^}]*height:\s*100dvh;/,
  "preflight must anchor the renderer to the full browser viewport with dynamic viewport sizing");
assert.match(routeViewer, /var hasVisibleGeometry = rollingStockBatchCount > 0;[\s\S]*?if \(canvasWidth <= 0 \|\| canvasHeight <= 0\)[\s\S]*?if \(!hasVisibleGeometry \|\| readinessIssues\.Count > 0\)[\s\S]*?rollingStockPlacements\.Count[\s\S]*?rollingStockBatches\.Length/,
  "a track-line-only map must not count as playable; the first frame must wait for a visible canvas, complete terrain/track/scenery/train geometry, and accepted WebGL payloads");
assert.match(routeViewer, /trackGeometryTruncated[\s\S]*?terrainPatchCount[\s\S]*?trackBatchCount[\s\S]*?rollingStockBatchCount[\s\S]*?rejectedTextures/,
  "the first-frame readiness barrier must reject truncated or missing scene categories and WebGL-rejected assets");
assert.match(routeViewer, /hasVisibleGeometry[\s\S]*?canvasWidth <= 0 \|\| canvasHeight <= 0/,
  "the launcher must not enter a blank simulation when the canvas has no size or the route has no renderable geometry");
assert.match(renderer, /function redraw\(\)[\s\S]*?resizeCanvas\(\)[\s\S]*?if\(storedTerrainPatches\)/,
  "every redraw must refresh the canvas backing size after a hidden-to-visible layout transition");
assert.match(app, /<RouteTerrainViewer[\s\S]*?IsVisible="\@\(simulationStarted \|\| simulationPreflight\)"/,
  "the game viewport must receive explicit visibility state when the simulation screen opens");
assert.match(routeViewer, /IsVisible && !lastIsVisible[\s\S]*?refreshViewport/,
  "the renderer must resize and redraw after the hidden game viewport becomes visible");
assert.match(renderer, /export function refreshViewport[\s\S]*?resizeCanvas\(\)[\s\S]*?redraw\(\)/,
  "the WebGL renderer must expose an explicit viewport refresh for the dedicated game screen");
assert.doesNotMatch(app, /simulation-active/,
  "the simulation transition must not depend on the old CSS-driven active-shell selector");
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
assert.match(app, /private void OpenOptionsDialog\(\)[\s\S]*?selectedOptionsTab = "General"/,
  "opening Options must reset the active page to a valid default tab");
assert.ok(app.includes('or-options-backdrop" aria-hidden="true"></div>') && app.includes('<section class="or-options-dialog"'),
  "the decorative Options backdrop must not capture clicks meant for the modal");
assert.match(css, /\.or-options-backdrop\s*\{[^}]*pointer-events:\s*none\s*;/,
  "the Options backdrop must not intercept clicks");
assert.match(css, /\.or-options-dialog\s*\{[^}]*pointer-events:\s*auto\s*;/,
  "the Options dialog must accept pointer interaction");

assert.match(app, /or-options-backdrop[\s\S]*?or-options-dialog/,
  "Options must render an explicit interactive backdrop beneath the modal");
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
assert.match(routeViewer, /private async Task UpdateAnimatedSceneAsync\(\)[\s\S]*?await UpdateRollingStockAsync\(\);/,
  "simulation-time animation updates must refresh only the moving consist instead of rebuilding all route scenery");
const animatedUpdate = routeViewer.match(/private async Task UpdateAnimatedSceneAsync\(\)([\s\S]*?)private IReadOnlyDictionary<int, Matrix4x4>\?/);
assert.ok(animatedUpdate && !/WorldSceneryRenderGeometryBuilder|TrackShapeRenderGeometryBuilder|updateAnimatedSceneGeometry/.test(animatedUpdate[1]),
  "animated updates must not allocate duplicate track/world meshes or re-upload route textures");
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



assert.match(app, /private async Task SelectRoute\(RouteChoice route\)[\s\S]*?isExploreMode = true;[\s\S]*?await BuildRouteNetworkAsync\(route\);[\s\S]*?await ApplyExplorePathStartAsync\(\);/,
  "route selection must default to Explore and resolve the selected native Explore path after loading the route TDB");

assert.match(app, /selectedActivityMetadata\.PathId[\s\S]*?TraceMainRoute\(\)[\s\S]*?SelectNearest\([\s\S]*?loadedRoute\.TrackNetwork, pathStart/,
  "the selected Activity must resolve its native .pat path to nearby TDB vector starts");
assert.match(app, /maximumResults: 16[\s\S]*?foreach \(var candidate in candidates\)[\s\S]*?candidateRoute\.IsDriveReady/,
  "Activity resolution must try multiple nearby TDB vectors and select the first drive-ready route");
assert.match(app, /selectedActivityStartTrackNodeIndex == selectedTrackNodeIndex[\s\S]*?selectedActivityStartReversed == reverseRouteStart/,
  "MainForm Start must be withheld if the user changes the route start away from the Activity's native path start");
assert.match(app, /candidate\.Offset <= 25[\s\S]*?no candidate is within the 25 m alignment limit/,
  "activity path binding must reject a mismatched .pat-to-TDB start rather than silently starting elsewhere");
assert.match(app, /Native activity path start: TDB vector/,
  "the MainForm must show the resolved native activity starting vector and direction");
assert.match(app, /RestoreActivityPathStartAsync[\s\S]*?RebuildConnectedRouteAsync/,
  "the MainForm must let users restore the Activity-derived start after changing the route start manually");


assert.match(app, /ApplyExplorePathStartAsync[\s\S]*?TraceMainRoute\(\)/,
  "Explore must trace the selected native .pat path before launch");
assert.match(app, /if \(!hasNativeSessionStart && !\(isActivityMode && isExploreMode\) && RouteStartOptions\.Count > 0\)/,
  "Explore route loading must skip redundant generic auto-start route builds and wait for its exact native path start");
assert.match(app, /selectedExploreStartTrackNodeIndex == selectedTrackNodeIndex/,
  "Explore Start must be gated by the path-resolved TDB start vector");
assert.match(app, /selectedExploreStartReversed == reverseRouteStart/,
  "Explore Start must be gated by the path-resolved direction");
assert.match(app, /Explore path .*25 m alignment limit was exceeded/,
  "Explore must reject path starts that do not align closely with the TDB");
assert.match(app, /catch \(Exception exception\)[\s\S]*?Could not resolve Explore path/,
  "unexpected Explore path resolution errors must be shown in the launcher instead of disconnecting the Blazor circuit");
assert.match(app, /private async Task RebuildConnectedRouteAsync\(\)[\s\S]*?catch \(Exception exception\)[\s\S]*?Connected route rebuild failed/,
  "unexpected connected-route rebuild errors must be contained and reported without taking down the launcher");
assert.match(app, /RestoreExplorePathStartAsync/,
  "Explore must provide a restore action when the route start is changed");

assert.match(app, /selectedExploreStartTrackNodeIndex = null;[\s\S]*?explorePathWarning = null;[\s\S]*?isExploreMode = false;/,
  "changing routes must invalidate the previous Explore path-to-TDB binding");


assert.match(app, /selectedTimetableTrainDefinition is not null[\s\S]*?selectedTimetableRoutePath is not null[\s\S]*?CanDriveLoadedRoute/,
  "Timetable Start must require a resolved train, native path, matching start and runnable consist");
assert.match(app, /train\.Path[\s\S]*?path\.PathId[\s\S]*?train\.Consist/,
  "timetable train metadata must resolve both the native path and consist");
assert.match(app, /ServiceRoutePositionResolver\.Resolve\([\s\S]*?timetablePath\.TraceMainRoute\(\)/,
  "timetable path waypoints must be projected onto the connected route before session construction");
assert.match(app, /RestoreTimetablePathStartAsync/,
  "timetable launch must expose a restore action if the user changes its required path start");
assert.match(driving, /ResumeFromMainMenuAsync\(\)[\s\S]*?RestoreSimulationSnapshotAsync\(\)[\s\S]*?StartAsync\(\)/,
  "the driving session Resume command must restore the saved simulation before resuming the session");
assert.match(driving, /ReplayFromMainMenuAsync\(\)[\s\S]*?ResetAsync\(\)[\s\S]*?StartAsync\(\)/,
  "the driving session Replay command must reset the selected session before starting it again");
assert.match(driving, /SavedSnapshotAvailabilityChanged/,
  "driving controls must report saved-session availability to the MainForm");
assert.match(app, /BrowserInstallationProfile[\s\S]*?SwitchInstallationProfileAsync[\s\S]*?CreateInstallationProfileAsync/,
  "the browser must support multiple named preference profiles");
assert.match(app, /browserSpeedUnit[\s\S]*?browserViewDistanceKm[\s\S]*?browserAdhesionScalePercent/,
  "General, Video and Simulation options must persist functional browser settings");
assert.match(app, /ChangeActivitySeasonOverride[\s\S]*?ChangeActivityWeatherOverride[\s\S]*?ActivityTerrainSeasonFolder/,
  "Activity environment overrides must update the route's seasonal terrain selection");
assert.match(app, /adhesionCoefficientMultiplier:\s*Math\.Clamp\(ActivityWeatherAdhesionMultiplier/,
  "Activity weather must feed the consist's wheel-rail adhesion coefficient");
assert.match(routeViewer, /SessionTerrainSeasonFolder[\s\S]*?ViewDistanceKm[\s\S]*?radiusMeters: Math\.Clamp/,
  "Activity season and Video viewing radius must reach the terrain/scenery viewport");
assert.match(driving, /CaptureDataLogSample[\s\S]*?ExportDataLogAsync[\s\S]*?downloadCsv/,
  "the Data logger must capture live telemetry and export CSV");
assert.match(dataLogger, /URL\.createObjectURL[\s\S]*?link\.download/,
  "browser telemetry CSV export must use a downloadable Blob URL");
assert.match(app, /browserGamepadSensitivity[\s\S]*?GamepadSensitivityChanged/,
  "RailDriver Options must expose the working browser gamepad sensitivity control");
assert.match(app, /browserEvaluationDetailsEnabled/,
  "Evaluation Options must control the Activity evaluation detail panel");


assert.match(app, /TimetableConsistResolver\(\)\.Resolve[\s\S]*?selectedTimetableCarAssets/,
  "timetable #consist expressions must resolve combined and reverse sub-consists before launch");
assert.match(app, /timetableSeasonSelection[\s\S]*?timetableWeatherSelection[\s\S]*?ApplyTimetableEnvironmentAsync/,
  "Timetable mode must expose independent season and static weather selections");
assert.match(app, /TimeOnly\.TryParseExact[\s\S]*?timetableStartClockSeconds/,
  "Timetable player trains must validate and apply their native 24-hour #start clock");
assert.match(app, /timetablelist-or[\s\S]*?ReadLineAsync[\s\S]*?selectedTimetableGroupMembers/,
  "native timetable group files must resolve their listed timetable files");
assert.match(routeViewer, /SessionClockOffsetSeconds[\s\S]*?SceneAnimationTimeSeconds/,
  "the timetable departure clock must offset animated route and rolling-stock scene time");
assert.match(app, /SessionClockOffsetSeconds="[^"]*timetableStartClockSeconds/,
  "the timetable departure clock must be passed into the route viewer");

console.log("Browser UI, cab instrument, and scene-animation integration tests passed.");

assert.match(renderer, /export function getRendererDiagnostics[\s\S]*?terrainPatches[\s\S]*?lastGlError/,
  "the renderer must expose compact diagnostics to the in-page error panel when devtools are unavailable");
assert.match(routeViewer, /Renderer diagnostics unavailable[\s\S]*?uploaded textures[\s\S]*?GL error/,
  "terrain render failures must report context, canvas, patch and texture health in the UI");

assert.match(routeLoaderSource, /LoadTrackShapeMeshes:\s*false/,
  "route topology loading must defer route-wide track-shape mesh decoding");
assert.match(routeViewer, /private async Task UpdateTrackShapeViewportAsync[\s\S]*?Route\.TrackShapeAssets\.Found[\s\S]*?TrackShapePlacementBuilder/,
  "the viewer must decode original track shapes only for the camera viewport and build placements from those assets");
assert.match(routeViewer, /BuildTextured\(FilterTrackShapePlacements\(ActiveTrackShapePlacements|BuildTextured\(ActiveTrackShapePlacements/,
  "the route viewer must render camera-visible track shapes using the meshes loaded by the route");
assert.match(app, /selectedRoute is null[\s\S]*content-packages/, "package manager should be hidden after route selection");

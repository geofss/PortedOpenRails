# Original Open Rails MainForm UI parity audit

**Upstream baseline:** Open Rails commit `dfb5246ca9da46e352cfcd2a365d284ac55c1a1f`  
**Primary sources:** `Source/Menu/MainForm.Designer.cs`, `Source/Menu/MainForm.cs`, `Source/Menu/Options.Designer.cs`, and `Source/Menu/Options.cs`  
**Browser implementation:** `src/OpenRails.Web/App.razor`, component Razor files, and `wwwroot/css/app.css`

This is a source-based parity audit, not a redesign brief. The browser UI must preserve upstream labels, grouping, selection dependencies, and enable/disable behavior wherever browser APIs allow.

## Implemented in the browser UI

- Original Open Rails title and footer attribution, with separate `Ported by geofss` credit.
- Two-column MainForm-style layout with installation profile, route, mode, singleplayer, multiplayer, and details/commands groups.
- Activity / Timetable mode switch.
- Activity selection backed by route activity files and native activity metadata, plus the native Explore option and start-at / heading-to selectors populated from route path files. Explore path-to-TDB execution is still withheld until the binding is complete.
- Locomotive and consist selectors backed by parsed rolling-stock content; locomotive selection resolves its owning consist.
- Timetable set grouping by virtual directory, native delimiter-grid parsing, timetable train-column selection, description and per-train briefing display. Day, season, weather and weather-file controls are present but explicitly unavailable pending native metadata/runtime support.
- Start action gated by a usable route network, connected traversal, resolved consist and initialized simulation; Resume / Replay remains disabled until native save selection and restore are implemented.
- Multiplayer Client / Server controls are shown disabled; browser transport and session lifecycle are not falsely represented as available.
- Options dialog with all ten upstream page names: General, Audio, Video, Simulation, Keyboard, RailDriver, Data logger, Evaluation, System, Experimental.
- Browser preference persistence for Logging, browser autosave preference/interval, audio output preference, and selected mode. These are UI preferences; they are not yet equivalent to native simulator settings.
- Tools dropdown with content-package and route-diagnostics navigation; Documents dropdown with Open Rails documentation/source links.
- Notifications area with explicit unavailable state rather than a fabricated feed.
- Route ZIP import, large archive staging/indexing, route selection, route metadata, activity/service diagnostics, cab view, driving controls, signal diagnostics and content package priority/removal.
- Classic Windows Forms-style palette, compact controls and responsive two-column-to-single-column layout.

## Remaining behavioral parity work

| Upstream control / behavior | Current browser status | Remaining work |
|---|---|---|
| Installation profiles | One browser content profile | Multiple named browser profiles, independent package namespaces, import/export and profile persistence |
| Activity / Explore workflow | Activity selection, Explore option, native .pat start/destination selection, TDB vector/direction binding with 25 m guard, locomotive/consist selectors | Full native selection dependency rules and exact upstream behavior for every Activity mode |
| Activity environment | Native time/duration/difficulty metadata; season/weather overrides; seasonal terrain asset selection; rain/snow adhesion reduction in browser consist physics | Native time/duration/difficulty overrides, precipitation visuals, complete weather/lighting and native environment simulation |
| Timetable set and timetable | Sets grouped by directory; native timetable file and train columns parsed; train metadata exposes path, consist, direction, departure and stops | Native day/environment model is not present in the currently parsed header; timetable set persistence and full multi-service dispatcher/runtime parity remain open |
| Timetable train | Selected train resolves native .pat path and .con consist, maps first TrackPDP to TDB start/direction, projects waypoints onto connected route, builds consist setup and enables validated Start | Native timetable direction token interpretation, departure clock semantics, stop dwell/dispatch and full timetable AI traffic lifecycle |
| Singleplayer Start | MainForm command starts the active driving component for validated Activity, Explore or Timetable train sessions | Exact native lifecycle parity, intro/tutorial modes and activity event state migration |
| Resume / Replay | MainForm Resume restores the profile/session-scoped browser physics and driver snapshot before starting; Replay resets the selected controller and clears the previous save | Native save formats/enumeration, Activity event/evaluation state restoration, dispatcher/AI state migration and upstream save compatibility |
| Multiplayer | Client/server panel shown disabled | Browser-compatible transport, protocol/session lifecycle, username/host validation, resume and start actions |
| Options — General | Browser autosave interval, speed units and named preference profiles persist; content package storage is shared across profiles | Native language/update/telemetry and independent per-profile content roots |
| Options — Audio | Volume controls active browser sound engine | Native Open Rails WAV mixer, external/internal balance and sound detail parity |
| Options — Video | Low/Medium/High quality and configurable camera-centred terrain/WORLD streaming radius | FOV, LOD bias, object density, antialiasing, shadows, wire, signal glow and VSync parity |
| Options — Simulation | Adhesion coefficient scale changes browser traction limits | Native locomotive/activity/physics/braking/TCS/alerter options and complete model parity |
| Options — Keyboard | Browser command bindings can be captured, conflict-checked, reset and persisted; active driving controls consume the configured map | Full upstream command inventory, export/import and browser shortcut limitations remain |
| Options — RailDriver | Browser gamepad trigger sensitivity is adjustable and shared with live controls | Dedicated RailDriver USB device mapping, calibration and native lever modes |
| Options — Data logger / Evaluation | Live browser telemetry sampling with CSV export; Activity evaluation detail panel can be shown/hidden | Native logger schemas/event categories, evaluation file formats and upstream interval semantics |
| Options — System | Browser profile option reset and named preference profile management | Independent profile content roots, language/update and native system settings |
| Options — Experimental | Toggle for Activity rain/snow adhesion reductions in browser physics | Native activity/weather randomization and remaining experimental simulation flags |
| Tools | Content manager and route validation/testing navigation | Remaining upstream TestingForm tools and diagnostic pages |
| Documents | Documentation and source links | Match exact upstream menu inventory and localized destinations |
| Notifications | Explicit unavailable state | Port update/notification feed, unread count, page/detail navigation and dismissal |
| Details panel | Route/activity/consist diagnostics are present | Match upstream detail selection, ordering, description and briefing behavior |
| Localization | Not yet ported as a UI system | Port resource catalog/localization and culture selection |
| UI automation/accessibility | Basic semantic labels and keyboard focus | Full keyboard navigation, focus order, dialogs, screen-reader labels and parity tests |

## Browser adaptation rules

- Browser content profiles replace direct Windows installation-folder browsing; they must still preserve profile isolation and precedence semantics.
- Do not enable Multiplayer, Resume, Testing, or settings until the corresponding browser behavior exists.
- Keep route/activity/timetable/consist selection data-driven from imported content.
- A visible control is not considered ported merely because it has the same label. It must preserve source behavior and state transitions.
- Do not redesign the Open Rails UI. Preserve upstream terminology, grouping, order and defaults; adapt only filesystem, windowing, device and browser-runtime boundaries.

## Integrated Options and cab update — 2026-11-28

- Audio volume in MainForm Options is now connected to the active browser driving audio module and is shared with the driving panel; it still controls prototype synthesis, not native Open Rails sound-script/WAV playback.
- Video Options now exposes a persisted Low / Medium / High browser graphics-quality setting. It changes WebGL render scale and terrain/scenery streaming budgets. Native viewing distance, FOV, object density, LOD bias, anti-aliasing, shadows, signal glow, overhead wires, distant mountains and VSync are still not implemented.
- CVF gauge controls with supported browser bindings display animated meter values using their source minimum/maximum ranges. The original cab image remains the source artwork; complete native cab-control sprite/needle animation and multi-controller ControlID behavior remain open.
- The browser simulation uses a 1/60-second fixed-step scheduler, with a 16 ms host tick and display-only interpolation. This is not equivalent to the full native locomotive equipment/control simulation.

## Acceptance gates

1. Complete the remaining behavioral parity work above against the pinned upstream handlers.
2. Add automated tests for selection dependencies, enabled states, settings persistence, timetable selection and Start eligibility.
3. Compare screenshots at the same logical scale against the upstream MainForm and Options dialogs.
4. Test Activity and Timetable workflows against the authorized Demo Model 1 route.
5. Verify all menu, dialog, keyboard and accessibility workflows in supported desktop browsers.
6. Keep unsupported capabilities unavailable until their backend is implemented and tested.

**Status:** MainForm shell and a substantial set of selection/command surfaces have been ported. This is not yet full UI parity; the table above is the remaining completion list.


## Keyboard Options implementation — 2026-11-29

- The Keyboard tab now edits the live browser driving key map instead of showing an informational placeholder.
- Eleven driving actions can be rebound: throttle increase/decrease, train brake, reverser forward/neutral/reverse, reset, left/right doors, emergency stop and emergency release.
- Duplicate key assignments are rejected; defaults can be restored; mappings are persisted with backward-compatible browser preferences and passed into the active driving component.
- This is a functional browser adaptation, not yet the complete upstream Open Rails command inventory or its native export/import format.


## MainForm Start command integration — 2026-11-29

- The main-menu Start command now invokes the active driving session's start lifecycle instead of only navigating to the driving panel.
- The command remains disabled until a selected Activity and validated route/consist/simulation are ready, and until the driving component is mounted.
- Timetable and Explore launch remain unavailable until their native service/path bindings are implemented; the UI does not imply they are runnable.


## Activity path start binding — 2026-11-29

- Selecting a native Activity now follows its declared PathID through the .pat main-node links, takes the first valid TrackPDP, and resolves that point to the nearest connected TDB vector endpoint.
- The browser session starts at the matched vector and correct direction, rather than silently using the route metadata's generic RouteStart.
- A .pat trace error, invalid start point, missing path, missing track database, or start offset greater than 25 m blocks Start with a visible explanation.
- Changing the route start/direction after selecting an Activity also disables Start until the Activity's resolved path start is restored.
- Added selector tests for .pat point matching, tile-to-world conversion, direction, offset and non-finite coordinates.


## Explore path launch integration — 2026-11-29

- Selecting Explore now resolves the selected native .pat path's first valid TrackPDP to the nearest TDB vector endpoint.
- The route start and direction are set from that native path point, and the connected route/simulation setup is rebuilt before Start can become available.
- The same 25 m path-to-TDB alignment limit used for Activities is enforced; incomplete paths, missing TDB data and mismatched starts withhold Start with a visible explanation.
- Changing the Explore start or destination re-resolves the path; changing the route start manually exposes a restore action.
- MainForm Start is now eligible for a validated Explore session as well as a validated Activity. Timetable launch remains withheld until train-service path/consist/start resolution is complete.


## Integrated MainForm workflow update — 2026-11-29

- Timetable train launch now resolves the train column's native path reference to a route .pat definition and its consist reference to the imported rolling-stock catalog. It traces the path, validates its first TrackPDP against the TDB within 25 m, sets the connected route start/direction, maps the path waypoints to the connected route profile and builds the selected consist simulation setup. Start remains withheld if any required reference or setup is unavailable.
- The timetable train detail panel shows the resolved path reference, consist, direction token, departure string and stop count. The timetable direction token is displayed but not yet interpreted as an independent native direction command; the .pat node order defines the current browser traversal direction.
- Activity season/weather overrides now select the matching seasonal terrain asset folder. Clear/rain/snow selection also changes the browser prototype's wheel-rail adhesion coefficient. Precipitation visuals and full native environment/weather parity remain incomplete.
- MainForm Resume and Replay commands are active. Resume restores the saved physics/driver snapshot for the current browser profile, route, consist and session identity before starting. Replay resets the controller and Activity event/station-stop evaluator and clears the previous saved snapshot.
- General Options now includes speed units; Video Options controls terrain/WORLD viewing radius; Simulation Options controls the browser adhesion scale; RailDriver Options controls browser gamepad sensitivity; Data Logger captures live telemetry and exports CSV; Evaluation toggles the Activity event/station-stop detail panel; Experimental controls weather adhesion reduction.
- Named browser profiles have independent preferences and save-state namespaces. Imported content packages remain shared across profiles; fully independent per-profile installation roots are not implemented.
- MainForm Logging now enables the browser telemetry logger. The Tools menu exposes route validation instead of a disabled Testing command.
- These are functional browser adaptations. Native Open Rails UI fidelity and unsupported native behaviors still require desktop comparison and route acceptance tests.


## Timetable native-format coverage addendum — 2026-11-29

- Timetable discovery includes `.timetable-or` and legacy timetable extensions. `.timetablelist-or` group files are read as virtual content, resolved relative to the group file with virtual-root traversal protection, and missing members are reported.
- Native `#consist` expressions now resolve multiple imported .con components. A `+` outside angle brackets joins components; angle-bracketed names can contain literal plus signs; `$reverse` reverses only the marked component. Component car UIDs are remapped to a unique consist-wide sequence, flipped state is preserved/toggled for reversed components, and matching rolling-stock asset references are remapped to the combined consist identity.
- Native player `#start` times are validated as 24-hour HH:mm; `$next` maps to the after-midnight scene clock. Static, activated and pool-start trains are withheld with explicit messages because their dispatch/placement lifecycles are not yet implemented.
- Timetable season and static weather are independently selectable and profile-persisted. Seasonal terrain assets and the browser's approximate weather adhesion coefficient are applied to the selected train session. The departure clock offsets animated track/world/rolling-stock scene time; full day/night lighting is not yet ported.

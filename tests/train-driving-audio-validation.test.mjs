import assert from "node:assert/strict";
import {
    calculateSoundParameters,
    normalizeSamplePlaybackOptions,
    playSample,
    loadSoundScript,
    unloadSoundScript,
    triggerSoundScript,
    start,
    dispose,
    resolveSoundAssetCandidates
} from "../src/OpenRails.Web/wwwroot/js/train-driving-audio.js";

const idle = calculateSoundParameters(0, 0, 0);
assert.equal(idle.engineFrequencyHz, 38);
assert.equal(idle.brakeGain, 0);
assert.equal(Number.isFinite(idle.engineGain), true);

const driving = calculateSoundParameters(50, 100, 25);
assert.equal(driving.engineFrequencyHz, 120.5);
assert.ok(driving.engineGain > idle.engineGain);
assert.equal(driving.brakeGain, 0.00225);

const clamped = calculateSoundParameters(500, 500, 500);
assert.equal(clamped.engineFrequencyHz, 196);
assert.equal(clamped.engineGain, 0.036);
assert.equal(clamped.brakeGain, 0.009);

const invalid = calculateSoundParameters(Number.NaN, Number.NaN, Number.NaN);
assert.equal(invalid.engineFrequencyHz, 38);
assert.equal(invalid.brakeGain, 0);

assert.deepEqual(normalizeSamplePlaybackOptions({ loop: true, playbackRate: 2.5, gain: 0.4 }),
    { loop: true, playbackRate: 2.5, gain: 0.4 });
assert.deepEqual(normalizeSamplePlaybackOptions({ loop: "yes", playbackRate: 99, gain: -3 }),
    { loop: true, playbackRate: 4, gain: 0 });
assert.deepEqual(normalizeSamplePlaybackOptions({ playbackRate: Number.NaN, gain: Number.NaN }),
    { loop: false, playbackRate: 1, gain: 1 });
assert.equal(playSample("not-loaded"), null, "sample playback is a no-op before audio is enabled");

console.log("Browser driving audio parameter and sample API validation tests passed.");


import { parseSoundScript, tokenizeSoundScript } from "../src/OpenRails.Web/wwwroot/js/train-driving-audio.js";

const nativeScript = `
Tr_SMS (
    ScalabiltyGroup (
        Activation ( 1 )
        Streams (
            Stream (
                Priority ( 5 )
                Triggers (
                    Discrete_Trigger (
                        Initial_Trigger ( )
                        FileName ( "Sounds\\\\engine-idle.wav" )
                    )
                    Discrete_Trigger (
                        Brake_Trigger ( )
                        FileName ( "Sounds\\\\brake-hiss.wav" )
                    )
                )
            )
        )
    )
)
// comments and quoted parentheses must not alter the tree
Unknown_Node ( "value with (parentheses)" )
`;
const parsedScript = parseSoundScript(nativeScript);
assert.equal(parsedScript.roots[0].name, "Tr_SMS");
assert.equal(parsedScript.samples.length, 2);
assert.deepEqual(parsedScript.samples.map(sample => sample.path), [
    "Sounds/engine-idle.wav",
    "Sounds/brake-hiss.wav"
]);
assert.deepEqual(parsedScript.samples.map(sample => sample.trigger), [
    "Initial_Trigger",
    "Brake_Trigger"
]);
assert.ok(parsedScript.samples.every(sample => sample.stream === "Streams/Stream"));
assert.deepEqual(tokenizeSoundScript('"quoted ( token)" // ignored comment\nNode ( value )'),
    ["quoted ( token)", "Node", "(", "value", ")"]);
assert.throws(() => parseSoundScript("Tr_SMS ( Stream ( FileName ( \"unterminated ) )"),
    /Unterminated quoted string/);
assert.throws(() => parseSoundScript("Tr_SMS ( Stream ( FileName ( \"a.wav\" )"),
    /Unclosed group/);
const unsafeAssets = parseSoundScript(`
Tr_SMS (
    Stream (
        Discrete_Trigger (
            Initial_Trigger ( )
            FileName ( "../outside.wav" )
            FileName ( "/root.wav" )
            FileName ( "C:\\\\outside.wav" )
            FileName ( "safe.wav" )
        )
    )
)`);
assert.deepEqual(unsafeAssets.samples.map(sample => sample.path), ["safe.wav"]);

const localSoundPaths = resolveSoundAssetCandidates(
    "TRAINS/TRAINSET/GP38/SOUND/GP38.sms",
    "Sounds/engine-idle.wav");
assert.deepEqual(localSoundPaths, [
    "TRAINS/TRAINSET/GP38/SOUND/Sounds/engine-idle.wav",
    "SOUND/Sounds/engine-idle.wav"
]);
assert.deepEqual(resolveSoundAssetCandidates(
    "TRAINS/TRAINSET/GP38/SOUND/GP38.sms", "../outside.wav"), []);
assert.deepEqual(resolveSoundAssetCandidates(
    "TRAINS/TRAINSET/GP38/SOUND/GP38.sms", "/root.wav"), []);
assert.deepEqual(resolveSoundAssetCandidates(
    "TRAINS/TRAINSET/GP38/SOUND/GP38.sms", "C:\\\\outside.wav"), []);

class TestAudioContext {
    constructor() {
        this.sampleRate = 44100;
        this.currentTime = 0;
        this.sources = [];
        TestAudioContext.last = this;
    }
    createOscillator() {
        return { frequency: { setTargetAtTime() {} }, connect() {}, start() {}, stop() {}, disconnect() {} };
    }
    createGain() {
        return { gain: { value: 0, setTargetAtTime() {} }, connect() {}, disconnect() {} };
    }
    createBuffer(_channels, length) {
        return { getChannelData: () => new Float32Array(length) };
    }
    createBufferSource() {
        const source = {
            loop: false, playbackRate: { value: 1 },
            connect() {}, addEventListener() {}, start() {},
            stop() { this.stopped = true; }, disconnect() {}
        };
        this.sources.push(source);
        return source;
    }
    createBiquadFilter() {
        return { type: "", frequency: { value: 0 }, Q: { value: 0 }, connect() {}, disconnect() {} };
    }
    async decodeAudioData(bytes) {
        assert.ok(bytes instanceof ArrayBuffer);
        return { duration: 1, sampleRate: 44100, numberOfChannels: 1 };
    }
    async resume() {}
    async close() {}
}
globalThis.window = { AudioContext: TestAudioContext };
const loadedPaths = [];
const scriptPath = "TRAINS/TRAINSET/GP38/SOUND/GP38.sms";
const loadResult = await loadSoundScript(
    scriptPath,
    `Tr_SMS ( Stream (
        Discrete_Trigger ( 16 StartLoopRelease ( 1 File ( "Sounds/idle.wav" 1 ) ) )
        Discrete_Trigger ( 17 ReleaseLoopRelease ( ) )
    ) )`,
    async path => {
        loadedPaths.push(path);
        return path === "TRAINS/TRAINSET/GP38/SOUND/Sounds/idle.wav"
            ? new Uint8Array([1, 2, 3, 4]).buffer
            : null;
    });
assert.equal(loadResult.sampleCount, 1);
assert.deepEqual(loadResult.triggers, ["ThrottleChange"]);
assert.deepEqual(loadedPaths, ["TRAINS/TRAINSET/GP38/SOUND/Sounds/idle.wav"]);
await start();
assert.deepEqual(triggerSoundScript(scriptPath, "ThrottleChange"), [`${scriptPath}:Sounds/idle.wav`]);
const loopVoice = TestAudioContext.last.sources.at(-1);
assert.equal(loopVoice.loop, true);
triggerSoundScript(scriptPath, "TrainBrakeChange");
assert.equal(loopVoice.stopped, true, "ReleaseLoopRelease stops the matching stream loop");
unloadSoundScript(scriptPath);
await assert.rejects(
    loadSoundScript(
        "TRAINS/TRAINSET/GP38/SOUND/GP38.sms",
        `Tr_SMS ( Stream ( Discrete_Trigger ( Idle_Trigger ( ) FileName ( "missing.wav" ) ) ) )`,
        async () => null),
    /not found or did not return binary data/);
dispose();
delete globalThis.window;

const nativeDiscreteEvents = parseSoundScript(`
Tr_SMS (
    Streams (
        Stream (
            Triggers (
                Discrete_Trigger ( 16 FileName ( "throttle.wav" ) )
                Discrete_Trigger ( 17 FileName ( "brake.wav" ) )
                Discrete_Trigger ( 105 FileName ( "door-open.wav" ) )
                Discrete_Trigger ( 106 FileName ( "door-close.wav" ) )
                Discrete_Trigger ( 999 FileName ( "unknown.wav" ) )
            )
        )
    )
)`);
assert.deepEqual(nativeDiscreteEvents.samples.map(sample => sample.trigger), [
    "ThrottleChange", "TrainBrakeChange", "DoorOpen", "DoorClose", "MSTS_Event_999"
]);
const nativePlaybackModes = parseSoundScript(`
Tr_SMS (
    Stream (
        Discrete_Trigger ( 16 PlayOneShot ( 1 File ( "single.wav" 1 ) ) )
        Discrete_Trigger ( 17 StartLoop ( 1 File ( "loop.wav" 1 ) ) )
        Initial_Trigger ( PlayOneShot ( 1 File ( "startup.wav" 1 ) ) )
    )
)`);
assert.deepEqual(nativePlaybackModes.samples.map(sample => sample.path), [
    "single.wav", "loop.wav", "startup.wav"
]);
assert.deepEqual(nativePlaybackModes.samples.map(sample => sample.loop), [false, true, false]);
assert.deepEqual(nativePlaybackModes.samples.map(sample => sample.trigger), [
    "ThrottleChange", "TrainBrakeChange", "Initial_Trigger"
]);
const nativeLoopRelease = parseSoundScript(`
Tr_SMS (
    Stream (
        Discrete_Trigger ( 16 StartLoopRelease ( 1 File ( "motor-loop.wav" 1 ) ) )
        Discrete_Trigger ( 17 ReleaseLoopRelease ( ) )
    )
)`);
assert.deepEqual(nativeLoopRelease.releaseCommands, [
    { trigger: "TrainBrakeChange", stream: "Stream" }
]);
assert.equal(nativeLoopRelease.samples[0].loop, true);

console.log("Native sound-script loading, WAV decoding, fallback lookup and cleanup tests passed.");

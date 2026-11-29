import assert from "node:assert/strict";
import {
    calculateSoundParameters,
    normalizeSamplePlaybackOptions,
    playSample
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

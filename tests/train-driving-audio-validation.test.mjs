import assert from "node:assert/strict";
import { calculateSoundParameters } from "../src/OpenRails.Web/wwwroot/js/train-driving-audio.js";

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

console.log("Browser driving audio parameter validation tests passed.");

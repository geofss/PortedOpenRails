let context, engineOscillator, engineGain, brakeNoiseSource, brakeFilter, brakeGain;
let enabled = false;
let volume = 0.35;
const decodedSamples = new Map();
const activeSampleVoices = new Set();

const clamp = (value, min, max) => Math.max(min, Math.min(max, Number(value) || 0));
export function calculateSoundParameters(throttlePercent, speedKmh, brakePercent) {
    const throttle = clamp(throttlePercent, 0, 100) / 100;
    const speed = clamp(speedKmh, 0, 180);
    const brake = clamp(brakePercent, 0, 100) / 100;
    return {
        engineFrequencyHz: 38 + throttle * 95 + speed * 0.35,
        engineGain: 0.006 + throttle * 0.022 + (speed / 180) * 0.008,
        brakeGain: brake * 0.009
    };
}

export function normalizeSamplePlaybackOptions(options = {}) {
    const rate = Number(options.playbackRate);
    const gain = Number(options.gain);
    return {
        loop: Boolean(options.loop),
        playbackRate: Number.isFinite(rate) ? clamp(rate, 0.25, 4) : 1,
        gain: Number.isFinite(gain) ? clamp(gain, 0, 1) : 1
    };
}

function requireAudioContext() {
    const AudioContextType = window.AudioContext || window.webkitAudioContext;
    if (!AudioContextType) throw new Error("Web Audio is unavailable in this browser.");
    if (!context) context = new AudioContextType();
    return context;
}

export async function start() {
    const audio = requireAudioContext();
    if (engineOscillator) {
        await audio.resume();
        setEnabled(true);
        return;
    }
    engineOscillator = audio.createOscillator();
    engineOscillator.type = "sawtooth";
    engineGain = audio.createGain();
    engineGain.gain.value = 0;
    engineOscillator.connect(engineGain);
    engineGain.connect(audio.destination);
    engineOscillator.start();

    const noiseBuffer = audio.createBuffer(1, audio.sampleRate, audio.sampleRate);
    const samples = noiseBuffer.getChannelData(0);
    for (let i = 0; i < samples.length; i++) samples[i] = (Math.random() * 2 - 1) * 0.15;
    brakeNoiseSource = audio.createBufferSource();
    brakeNoiseSource.buffer = noiseBuffer;
    brakeNoiseSource.loop = true;
    brakeFilter = audio.createBiquadFilter();
    brakeFilter.type = "bandpass";
    brakeFilter.frequency.value = 750;
    brakeFilter.Q.value = 0.7;
    brakeGain = audio.createGain();
    brakeGain.gain.value = 0;
    brakeNoiseSource.connect(brakeFilter);
    brakeFilter.connect(brakeGain);
    brakeGain.connect(audio.destination);
    brakeNoiseSource.start();
    await audio.resume();
    setEnabled(true);
}

/** Decode a WAV or other browser-supported audio asset into a named sample. */
export async function loadSample(name, bytes) {
    if (typeof name !== "string" || !name.trim()) throw new TypeError("Sample name must be non-empty.");
    const audio = requireAudioContext();
    const sourceBytes = bytes instanceof ArrayBuffer ? bytes : bytes?.buffer;
    if (!(sourceBytes instanceof ArrayBuffer)) throw new TypeError("Sample data must be an ArrayBuffer or typed-array.");
    const offset = bytes instanceof ArrayBuffer ? 0 : bytes.byteOffset || 0;
    const length = bytes instanceof ArrayBuffer ? bytes.byteLength : bytes.byteLength;
    const decoded = await audio.decodeAudioData(sourceBytes.slice(offset, offset + length));
    decodedSamples.set(name, decoded);
    return { name, durationSeconds: decoded.duration, sampleRate: decoded.sampleRate, channels: decoded.numberOfChannels };
}

/** Play a loaded sample with bounded gain and pitch; returns the sample name or null when audio is disabled. */
export function playSample(name, options = {}) {
    if (!enabled || !context) return null;
    const buffer = decodedSamples.get(name);
    if (!buffer) throw new Error(`Sample '${name}' has not been loaded.`);
    const normalized = normalizeSamplePlaybackOptions(options);
    const voice = context.createBufferSource();
    const gainNode = context.createGain();
    voice.buffer = buffer;
    voice.loop = normalized.loop;
    voice.playbackRate.value = normalized.playbackRate;
    gainNode.gain.value = normalized.gain * volume;
    voice.connect(gainNode);
    gainNode.connect(context.destination);
    const record = { voice, gainNode, name };
    activeSampleVoices.add(record);
    voice.addEventListener("ended", () => {
        activeSampleVoices.delete(record);
        voice.disconnect();
        gainNode.disconnect();
    }, { once: true });
    voice.start();
    return name;
}

/** Stop all voices of a named sample, or all voices when name is omitted. */
export function stopSamples(name = null) {
    for (const record of [...activeSampleVoices]) {
        if (name !== null && record.name !== name) continue;
        try { record.voice.stop(); } catch { }
        activeSampleVoices.delete(record);
        record.voice.disconnect();
        record.gainNode.disconnect();
    }
}

export function setEnabled(value) {
    enabled = Boolean(value) && Boolean(context);
    if (engineGain) engineGain.gain.setTargetAtTime(enabled ? 0.006 * volume : 0, context.currentTime, 0.05);
    if (brakeGain) brakeGain.gain.setTargetAtTime(0, context.currentTime, 0.05);
    if (!enabled) stopSamples();
}

export function setVolume(value) {
    const numeric = Number(value);
    volume = Number.isFinite(numeric) ? Math.max(0, Math.min(1, numeric)) : 0.35;
    if (enabled && engineGain) engineGain.gain.setTargetAtTime(0.006 * volume, context.currentTime, 0.05);
}

export function update(throttlePercent, speedKmh, brakePercent) {
    if (!enabled || !context) return;
    const targets = calculateSoundParameters(throttlePercent, speedKmh, brakePercent);
    engineOscillator.frequency.setTargetAtTime(targets.engineFrequencyHz, context.currentTime, 0.08);
    engineGain.gain.setTargetAtTime(targets.engineGain * volume, context.currentTime, 0.08);
    brakeGain.gain.setTargetAtTime(targets.brakeGain * volume, context.currentTime, 0.08);
}

export function dispose() {
    enabled = false;
    stopSamples();
    if (engineOscillator) { try { engineOscillator.stop(); } catch { } }
    if (brakeNoiseSource) { try { brakeNoiseSource.stop(); } catch { } }
    engineOscillator?.disconnect(); engineGain?.disconnect(); brakeNoiseSource?.disconnect();
    brakeFilter?.disconnect(); brakeGain?.disconnect();
    if (context) { try { context.close(); } catch { } }
    decodedSamples.clear();
    context = engineOscillator = engineGain = brakeNoiseSource = brakeFilter = brakeGain = null;
}

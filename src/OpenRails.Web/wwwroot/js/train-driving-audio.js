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


const soundScripts = new Map();

// MSTS car sound trigger IDs mapped from the upstream Events.From(Source.MSTSCar) table.
const discreteTriggerEvents = new Map([
    [2, "DynamicBrakeIncrease"], [3, "DynamicBrakeOff"], [4, "SandingOn"], [5, "SandingOff"],
    [6, "WiperOn"], [7, "WiperOff"], [8, "HornOn"], [9, "HornOff"], [10, "BellOn"],
    [11, "BellOff"], [12, "CompressorOn"], [13, "CompressorOff"], [14, "TrainBrakePressureIncrease"],
    [15, "ReverserChange"], [16, "ThrottleChange"], [17, "TrainBrakeChange"], [18, "EngineBrakeChange"],
    [20, "DynamicBrakeChange"], [21, "EngineBrakePressureIncrease"], [22, "EngineBrakePressureDecrease"],
    [23, "EnginePowerOn"], [24, "EnginePowerOff"], [27, "WaterInjector2On"], [28, "WaterInjector2Off"],
    [30, "WaterInjector1On"], [31, "WaterInjector1Off"], [32, "DamperChange"], [33, "BlowerChange"],
    [34, "CylinderCocksToggle"], [36, "FireboxDoorChange"], [37, "LightSwitchToggle"],
    [38, "WaterScoopDown"], [39, "WaterScoopUp"], [40, "FireboxDoorOpen"], [41, "FireboxDoorClose"],
    [42, "SteamSafetyValveOn"], [43, "SteamSafetyValveOff"], [44, "SteamHeatChange"],
    [45, "Pantograph1Up"], [46, "Pantograph1Down"], [47, "PantographToggle"],
    [48, "VigilanceAlarmReset"], [54, "TrainBrakePressureDecrease"], [56, "VigilanceAlarmOn"],
    [57, "VigilanceAlarmOff"], [58, "Couple"], [59, "CoupleB"], [60, "CoupleC"],
    [61, "Uncouple"], [62, "UncoupleB"], [63, "UncoupleC"], [66, "Pantograph2Up"],
    [67, "Pantograph2Down"], [90, "WaterMotionPump1On"], [91, "WaterMotionPump1Off"],
    [92, "WaterMotionPump2On"], [93, "WaterMotionPump2Off"], [101, "GearUp"], [102, "GearDown"],
    [103, "ReverserToForwardBackward"], [104, "ReverserToNeutral"], [105, "DoorOpen"],
    [106, "DoorClose"], [107, "MirrorOpen"], [108, "MirrorClose"], [109, "TrainControlSystemInfo1"],
    [110, "TrainControlSystemInfo2"], [111, "TrainControlSystemActivate"], [112, "TrainControlSystemDeactivate"],
    [113, "TrainControlSystemPenalty1"], [114, "TrainControlSystemPenalty2"],
    [115, "TrainControlSystemWarning1"], [116, "TrainControlSystemWarning2"],
    [117, "TrainControlSystemAlert1"], [118, "TrainControlSystemAlert2"],
    [119, "CylinderCompoundToggle"], [120, "BlowdownValveToggle"],
    ...Array.from({ length: 16 }, (_, index) => [121 + index, `SteamPulse${index + 1}`]),
    [137, "CylinderCocksOpen"], [138, "CylinderCocksClose"], [139, "TrainBrakePressureStoppedChanging"],
    [140, "EngineBrakePressureStoppedChanging"], [141, "BrakePipePressureIncrease"],
    [142, "BrakePipePressureDecrease"], [143, "BrakePipePressureStoppedChanging"],
    [145, "WaterScoopRaiseLower"], [146, "WaterScoopBroken"], [147, "SteamGearLeverToggle"],
    [148, "AIFiremanSoundOn"], [149, "AIFiremanSoundOff"], [150, "CircuitBreakerOpen"],
    [151, "CircuitBreakerClosing"], [152, "CircuitBreakerClosed"], [153, "CircuitBreakerClosingOrderOn"],
    [154, "CircuitBreakerClosingOrderOff"], [155, "CircuitBreakerOpeningOrderOn"],
    [156, "CircuitBreakerOpeningOrderOff"], [157, "CircuitBreakerClosingAuthorizationOn"],
    [158, "CircuitBreakerClosingAuthorizationOff"], [159, "LargeEjectorChange"], [160, "SmallEjectorChange"],
    [161, "CabLightSwitchToggle"], [162, "CabRadioOn"], [163, "CabRadioOff"], [164, "BrakesStuck"],
    [165, "VacuumExhausterOn"], [166, "VacuumExhausterOff"], [167, "SecondEnginePowerOn"],
    [168, "SecondEnginePowerOff"], [169, "Pantograph3Up"], [170, "Pantograph3Down"],
    [171, "Pantograph4Up"], [172, "Pantograph4Down"], [173, "HotBoxBearingOn"],
    [174, "HotBoxBearingOff"], [175, "BoilerBlowdownOn"], [176, "BoilerBlowdownOff"],
    ...Array.from({ length: 8 }, (_, index) => [181 + index, `GenericEvent${index + 1}`]),
    [189, "BatterySwitchOn"], [190, "BatterySwitchOff"], [191, "BatterySwitchCommandOn"],
    [192, "BatterySwitchCommandOff"], [193, "MasterKeyOn"], [194, "MasterKeyOff"],
    [195, "ServiceRetentionButtonOn"], [196, "ServiceRetentionButtonOff"],
    [197, "ServiceRetentionCancellationButtonOn"], [198, "ServiceRetentionCancellationButtonOff"],
    ...Array.from({ length: 9 }, (_, index) => [200 + index, `GearPosition${index}`]),
    [210, "LargeEjectorOn"], [211, "LargeEjectorOff"], [212, "SmallEjectorOn"], [213, "SmallEjectorOff"],
    [214, "TractionCutOffRelayOpen"], [215, "TractionCutOffRelayClosing"], [216, "TractionCutOffRelayClosed"],
    [217, "TractionCutOffRelayClosingOrderOn"], [218, "TractionCutOffRelayClosingOrderOff"],
    [219, "TractionCutOffRelayOpeningOrderOn"], [220, "TractionCutOffRelayOpeningOrderOff"],
    [221, "TractionCutOffRelayClosingAuthorizationOn"], [222, "TractionCutOffRelayClosingAuthorizationOff"],
    [223, "ElectricTrainSupplyOn"], [224, "ElectricTrainSupplyOff"],
    [225, "ElectricTrainSupplyCommandOn"], [226, "ElectricTrainSupplyCommandOff"],
    [227, "PowerConverterOn"], [228, "PowerConverterOff"], [229, "VentilationHigh"],
    [230, "VentilationLow"], [231, "VentilationOff"], [232, "HeatingOn"], [233, "HeatingOff"],
    [234, "AirConditioningOn"], [235, "AirConditioningOff"], [240, "GenericItem1On"],
    [241, "GenericItem1Off"], [242, "GenericItem2On"], [243, "GenericItem2Off"],
    [250, "OverchargeBrakingOn"], [251, "OverchargeBrakingOff"]
]);

/** Tokenize the nested STF syntax used by MSTS/Open Rails sound scripts. */
export function tokenizeSoundScript(source) {
    if (typeof source !== "string") throw new TypeError("Sound script source must be text.");
    const tokens = [];
    for (let i = 0; i < source.length;) {
        const ch = source[i];
        if (/\s/.test(ch)) { i++; continue; }
        if (ch === "/" && source[i + 1] === "/") {
            i += 2;
            while (i < source.length && source[i] !== "\n") i++;
            continue;
        }
        if (ch === "/" && source[i + 1] === "*") {
            const end = source.indexOf("*/", i + 2);
            if (end < 0) throw new SyntaxError("Unterminated sound-script comment.");
            i = end + 2;
            continue;
        }
        if (ch === "(" || ch === ")") { tokens.push(ch); i++; continue; }
        if (ch === '"') {
            i++;
            let value = "";
            let closed = false;
            while (i < source.length) {
                const current = source[i++];
                if (current === '"') { closed = true; break; }
                if (current === "\\") {
                    if (i >= source.length) break;
                    const escaped = source[i++];
                    value += escaped === "n" ? "\n" : escaped === "t" ? "\t" : escaped;
                } else value += current;
            }
            if (!closed) throw new SyntaxError("Unterminated quoted string in sound script.");
            tokens.push(value);
            continue;
        }
        const start = i;
        while (i < source.length && !/[\s()]/.test(source[i])) {
            if (source[i] === "/" && (source[i + 1] === "/" || source[i + 1] === "*")) break;
            i++;
        }
        if (i === start) throw new SyntaxError("Invalid sound-script token.");
        tokens.push(source.slice(start, i));
    }
    return tokens;
}

/** Parse sound-script STF groups without discarding unknown native nodes. */
export function parseSoundScript(source) {
    const tokens = tokenizeSoundScript(source);
    let cursor = 0;
    const parseGroup = () => {
        const node = { values: [], children: [] };
        while (cursor < tokens.length && tokens[cursor] !== ")") {
            const name = tokens[cursor++];
            if (name === "(") throw new SyntaxError("Unexpected opening group in sound script.");
            if (cursor < tokens.length && tokens[cursor] === "(") {
                cursor++;
                node.children.push({ name, ...parseGroup() });
            } else {
                node.values.push(name);
            }
        }
        if (tokens[cursor] !== ")") throw new SyntaxError("Unclosed group in sound script.");
        cursor++;
        return node;
    };
    const roots = [];
    while (cursor < tokens.length) {
        const name = tokens[cursor++];
        if (name === ")") throw new SyntaxError("Unexpected closing group in sound script.");
        if (tokens[cursor] !== "(") continue;
        cursor++;
        roots.push({ name, ...parseGroup() });
    }

    const samples = [];
    const releaseCommands = [];
    const appendSample = (value, trigger, streamPath, loopMode) => {
        const path = String(value ?? "").replaceAll("\\", "/").replace(/^\.\//, "");
        const segments = path.split("/");
        if (!/\.wav$/i.test(path) || path.startsWith("/") || /^[a-z]:/i.test(path) ||
            segments.some(segment => segment === ".." || segment === "")) return;
        samples.push({
            path,
            trigger: trigger || "unassigned",
            stream: streamPath.join("/"),
            loop: Boolean(loopMode)
        });
    };
    const visit = (node, trigger, streamPath, loopMode = false, playCommand = null) => {
        const nodeName = node.name || "";
        const nestedEvent = node.children.find(child =>
            /(?:^|_)trigger$/i.test(child.name || "") &&
            !/^(?:discrete|variable|random|sequential|streaming)_trigger$/i.test(child.name || ""));
        const isTriggerContainer = /^(?:discrete|variable|random|sequential|streaming)_trigger$/i.test(nodeName);
        const discreteId = isTriggerContainer ? Number(node.values[0]) : Number.NaN;
        const nativeDiscreteEvent = Number.isInteger(discreteId)
            ? discreteTriggerEvents.get(discreteId) || ("MSTS_Event_" + discreteId)
            : null;
        const nextTrigger = nestedEvent?.name ||
            (isTriggerContainer ? nativeDiscreteEvent || trigger : /(?:^|_)trigger$/i.test(nodeName) ? nodeName : trigger);
        const nextStreamPath = /stream/i.test(nodeName) ? [...streamPath, nodeName] : streamPath;
        const nextLoopMode = /^(?:startloop|startlooprelease)$/i.test(nodeName)
            ? true
            : /^playoneshot$/i.test(nodeName) ? false : loopMode;
        if (/^releaselooprelease(?:withjump)?$/i.test(nodeName))
            releaseCommands.push({ trigger: nextTrigger || "unassigned", stream: nextStreamPath.join("/") });
        const nextPlayCommand = /^(?:playoneshot|startloop|startlooprelease)$/i.test(nodeName)
            ? nodeName.toLowerCase() : playCommand;
        if (/^filename$/i.test(nodeName)) {
            for (const value of node.values)
                appendSample(value, nextTrigger, nextStreamPath, nextLoopMode);
        } else if (/^file$/i.test(nodeName) && nextPlayCommand) {
            // Native SoundManagementFile syntax: File ( "sample.wav" weight ).
            appendSample(node.values[0], nextTrigger, nextStreamPath, nextLoopMode);
        }
        for (const child of node.children)
            visit(child, nextTrigger, nextStreamPath, nextLoopMode, nextPlayCommand);
    };
    for (const root of roots) visit(root, null, []);
    const unique = new Map();
    for (const sample of samples) {
        const key = sample.path.toLowerCase() + "|" + sample.trigger.toLowerCase() + "|" +
            sample.stream.toLowerCase() + "|" + (sample.loop ? "loop" : "oneshot");
        if (!unique.has(key)) unique.set(key, sample);
    }
    return { roots, samples: [...unique.values()], releaseCommands };
}

/** Build safe virtual-content lookup candidates for a WAV referenced by an .sms file. */
export function resolveSoundAssetCandidates(scriptPath, samplePath) {
    if (typeof scriptPath !== "string" || !scriptPath.trim() ||
        typeof samplePath !== "string" || !samplePath.trim()) return [];
    const script = scriptPath.replaceAll("\\\\", "/");
    const sample = samplePath.replaceAll("\\\\", "/").replace(/^\.\//, "");
    const safe = value => !value.startsWith("/") && !/^[a-z]:/i.test(value) &&
        value.split("/").every(part => part && part !== "." && part !== "..");
    if (!safe(script) || !safe(sample) || !/\.wav$/i.test(sample)) return [];
    const directory = script.includes("/") ? script.slice(0, script.lastIndexOf("/") + 1) : "";
    const candidates = [
        directory + sample,
        "SOUND/" + sample
    ];
    return [...new Set(candidates)];
}

/** Resolve and decode every WAV referenced by a parsed .sms file. */
export async function loadSoundScript(name, source, readAsset) {
    if (typeof name !== "string" || !name.trim()) throw new TypeError("Sound-script name must be non-empty.");
    const read = typeof readAsset === "function"
        ? readAsset
        : typeof readAsset?.invokeMethodAsync === "function"
            ? path => readAsset.invokeMethodAsync("ReadAssetAsync", path)
            : null;
    if (!read) throw new TypeError("A sound asset reader is required.");
    const parsed = parseSoundScript(source);
    const loaded = [];
    if (soundScripts.has(name)) unloadSoundScript(name);
    try {
        for (const sample of parsed.samples) {
            const candidates = resolveSoundAssetCandidates(name, sample.path);
            if (!candidates.length) throw new Error(`Unsafe sound asset path '${sample.path}'.`);
            let bytes = null;
            let resolvedPath = null;
            for (const candidate of candidates) {
                bytes = await read(candidate);
                if (bytes !== null && bytes !== undefined) {
                    resolvedPath = candidate;
                    break;
                }
            }
            if (!(bytes instanceof ArrayBuffer) && !ArrayBuffer.isView(bytes))
                throw new TypeError(`Sound asset '${sample.path}' was not found or did not return binary data.`);
            const sampleName = `${name}:${sample.path}`;
            await loadSample(sampleName, bytes);
            loaded.push({ ...sample, assetPath: resolvedPath, sampleName });
        }
    } catch (error) {
        for (const sample of loaded) {
            stopSamples(sample.sampleName);
            decodedSamples.delete(sample.sampleName);
        }
        throw error;
    }
    const record = { ...parsed, samples: loaded };
    soundScripts.set(name, record);
    return { name, sampleCount: loaded.length, triggers: [...new Set(loaded.map(sample => sample.trigger))] };
}

/** Fire all WAV samples associated with a native trigger name. */
export function triggerSoundScript(name, trigger, options = {}) {
    const script = soundScripts.get(name);
    if (!script) throw new Error(`Sound script '${name}' has not been loaded.`);
    const triggerName = String(trigger).toLowerCase();
    for (const command of script.releaseCommands) {
        if (command.trigger.toLowerCase() !== triggerName) continue;
        for (const sample of script.samples) {
            if (sample.loop && sample.stream === command.stream)
                stopSamples(sample.sampleName);
        }
    }
    const matches = script.samples.filter(sample => sample.trigger.toLowerCase() === triggerName);
    return matches.map(sample => playSample(sample.sampleName, {
        ...options,
        loop: options.loop ?? sample.loop
    })).filter(Boolean);
}

export function stopSoundScript(name) {
    const script = soundScripts.get(name);
    if (!script) return;
    for (const sample of script.samples) stopSamples(sample.sampleName);
}

export function unloadSoundScript(name) {
    const script = soundScripts.get(name);
    if (!script) return;
    for (const sample of script.samples) {
        stopSamples(sample.sampleName);
        decodedSamples.delete(sample.sampleName);
    }
    soundScripts.delete(name);
}

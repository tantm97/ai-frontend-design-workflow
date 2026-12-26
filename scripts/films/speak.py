"""Speaks the lines of one film in one language, one recording a line. make.mjs runs it with a Python that has the engine.

<python> speak.py <en|vi> <out folder> [<folder of the Kokoro model>] < [["<name>", "<text>"], ...]
"""

import json
import sys
from pathlib import Path

import numpy as np
import soundfile

SILENT = 0.012  # below this it is no voice
BEFORE, AFTER = 0.02, 0.06  # seconds that stay around the voice


def vietnamese(texts):
    from vieneu import Vieneu

    return Vieneu(backend="onnx").infer_batch(texts, voice="Thục Đoan"), 48000


def english(texts, model):
    from kokoro_onnx import Kokoro

    engine = Kokoro(f"{model}/kokoro.onnx", f"{model}/voices.bin")
    return [engine.create(t, voice="af_heart", speed=0.97, lang="en-us")[0] for t in texts], 24000


language, out = sys.argv[1], Path(sys.argv[2])
lines = json.load(sys.stdin)
texts = [text for _, text in lines]
spoken, rate = vietnamese(texts) if language == "vi" else english(texts, sys.argv[3])
out.mkdir(parents=True, exist_ok=True)
for (name, _), sound in zip(lines, spoken):
    sound = np.asarray(sound, dtype=np.float32).squeeze()
    loud = np.where(np.abs(sound) > SILENT)[0]
    first, last = max(0, loud[0] - int(BEFORE * rate)), loud[-1] + int(AFTER * rate)
    soundfile.write(out / f"{name}.wav", sound[first:last], rate)

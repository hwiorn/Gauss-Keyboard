"""External oracle: run with a public 16 kHz mono speech WAV, not a user's microphone."""

import hashlib
import json
import subprocess
import sys
import wave


# Reference: snakers4/silero-vad v6.2 ONNX, 64 samples of left
# context, 512 samples/frame, zero initial state. The English and Korean
# FLEURS clips are identified by SHA-256 of their raw PCM data.
REFERENCE = {
    "629b1b154c34b49673ad44904fdcc633c6f235b97aabbbb755d699ea8a992ab5": [
        (20992, 149504), (152576, 224256), (227840, 315904),
        (333312, 353280), (359936, 386048),
    ],
    "1cb161da5a54b90aae5745633d0eef0c9c7d9c9cca13cad4e5d7f21007d53cc7": [
        (41472, 112640),
    ],
}


def infer(executable, audio):
    result = subprocess.run(
        [executable, "--model", "builtin"],
        input=audio,
        capture_output=True,
        check=True,
        timeout=10,
    )
    previous = 0
    segments = []
    for line in result.stdout.splitlines():
        interval = json.loads(line)
        start, end = interval["start"], interval["end"]
        assert previous <= start < end <= len(audio) // 2, interval
        assert end - start <= 320_000
        segments.append((start, end))
        previous = end
    return segments


def verify(executable, path):
    with wave.open(path, "rb") as wav:
        assert (wav.getframerate(), wav.getnchannels(), wav.getsampwidth()) == (16000, 1, 2)
        speech = wav.readframes(wav.getnframes())
    assert len(speech) >= 32000
    assert infer(executable, bytes(len(speech))) == []
    checksum = hashlib.sha256(speech).hexdigest()
    assert checksum in REFERENCE, "unrecognized reference clip"
    intervals = infer(executable, speech)
    assert intervals == REFERENCE[checksum], intervals
    print(f"sha256={checksum} segments={intervals}")


if __name__ == "__main__":
    if len(sys.argv) < 3 or not __debug__:
        raise SystemExit("usage: python3 verify_fixture.py EXECUTABLE SPEECH.wav ...")
    for file in sys.argv[2:]:
        verify(sys.argv[1], file)

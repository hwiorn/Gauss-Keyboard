"""Offline acceptance: only the pinned public fixture. Never invoke a capture device."""
import hashlib
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time
import unittest


def verify_pcm(data):
    if hashlib.sha256(data).hexdigest() != "1cb161da5a54b90aae5745633d0eef0c9c7d9c9cca13cad4e5d7f21007d53cc7":
        raise ValueError("expected published ko_kr-1679__row_000071 PCM")


def verify_output(data):
    if hashlib.sha256(data.rstrip(b"\r\n")).hexdigest() != "04c7920c341b6d6109dd1339aa34fa662327ac6043e1f29201ac2539bbe8afc2":
        raise ValueError("published verbatim transcript mismatch")


def response_size(header):
    size = int.from_bytes(header, "little")
    if len(header) != 4 or not 1 <= size <= 16384:
        raise ValueError("invalid frame")
    return size


def feedback(data):
    if data.splitlines() != [b"recognizing: local runner, microphone off"]:
        raise ValueError("expected a single recognition stage, no capture")


def receive(stream, count):
    data = bytearray()
    deadline = time.monotonic() + 120
    while len(data) < count:
        if not select.select([stream], [], [], max(0, deadline - time.monotonic()))[0]:
            raise TimeoutError("server stalled")
        chunk = os.read(stream.fileno(), count - len(data))
        if not chunk:
            raise EOFError("short response")
        data.extend(chunk)
    return bytes(data)


def server(asr, model, pcm, env):
    start = time.monotonic()
    with subprocess.Popen([asr, "--serve", "--model", model], env=env,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
        try:
            if receive(process.stdout, 4) != b"GAS1":
                raise ValueError("missing ready signal")
            print(f"ready={time.monotonic()-start:.3f}s pid={process.pid}", flush=True)
            for phase in ["cold", "resident"]:
                process.stdin.write(len(pcm).to_bytes(4, "little") + b"ko" + pcm)
                process.stdin.flush()
                size = response_size(receive(process.stdout, 4))
                verify_output(receive(process.stdout, size))
                end = time.monotonic()
                print(f"{phase}={end-start:.3f}s", flush=True)
                start = time.monotonic()
            # Keep stdin open: EOF must not be mistaken for idle expiry.
            process.wait(timeout=66)
            idle = time.monotonic() - start
            if process.returncode or not 59 <= idle <= 66:
                raise RuntimeError(f"unexpected idle exit after {idle:.3f}s")
            print(f"idle={idle:.3f}s")
        finally:
            if process.poll() is None:
                process.kill()


def smoke(keyboard, asr, vad, model, source):
    pcm = source.read_bytes()
    verify_pcm(pcm)
    with tempfile.TemporaryDirectory() as home:
        env = {"HOME": home, "PATH": "/usr/bin:/bin"}
        fixture = Path(home) / "fixture.pcm"
        fixture.write_bytes(pcm)

        def cli(*args):
            return subprocess.run([keyboard, "--voice", *args], env=env,
                                  capture_output=True, check=True, timeout=150)

        if not cli("status").stdout.startswith(b"needs-model"):
            raise ValueError("HOME was not empty")
        cli("install", "fixture", "ko", model)
        if cli("status").stdout.strip() != b"ready: fixture ko":
            raise ValueError("model not ready")
        for options in [[], ["--vad", vad, "builtin"]]:
            result = cli("pcm", "ko", fixture, asr, *options)
            verify_output(result.stdout)
            feedback(result.stderr)
            print(f"pcm vad={bool(options)}: transcript and feedback OK", flush=True)
        server(asr, model, pcm, env)


class Boundaries(unittest.TestCase):
    def test_reject_nonfixture_audio(self):
        with self.assertRaises(ValueError):
            verify_pcm(b"not official audio")

    def test_reject_unexpected_response_length(self):
        for n in [0, 16385, 2**32 - 1]:
            with self.assertRaises(ValueError):
                response_size(n.to_bytes(4, "little"))
        self.assertEqual(response_size(b"\x20\0\0\0"), 32)

    def test_missing_feedback(self):
        with self.assertRaises(ValueError):
            feedback(b"")
        with self.assertRaises(ValueError):
            feedback(b"recording: microphone active")


if __name__ == "__main__":
    if len(sys.argv) == 1:
        unittest.main()
    elif len(sys.argv) == 6:
        smoke(*(Path(p).resolve(strict=True) for p in sys.argv[1:]))
    else:
        raise SystemExit("expected KEYBOARD ASR VAD MODEL PCM or no arguments")

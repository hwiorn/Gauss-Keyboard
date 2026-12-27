import io
import unittest

from measure_display import evaluate


def capture(device, delta=(5, 12), count=100):
    rows = ["device,fps,contact,app,candidates"]
    for i in range(count):
        start = i * 100
        rows.append(f"{device},240,{start},{start + delta[0]},{start + delta[1]}")
    return io.StringIO("\n".join(rows))


class DisplayGate(unittest.TestCase):
    def test_each_device_needs_its_own_evidence(self):
        with self.assertRaises(ValueError):
            evaluate(capture("surface"), capture("surface"))
        with self.assertRaises(ValueError):
            evaluate(capture("bazzite"), capture("surface", count=99))

    def test_rejects_invalid_observations(self):
        for bad in ["0,5,12", "100,99,112", "100,105,", "100,500,112"]:
            csv = capture("bazzite").getvalue().replace("100,105,112", bad)
            with self.assertRaises(ValueError):
                evaluate(io.StringIO(csv), capture("surface"))

    def test_gate_includes_frame_uncertainty_and_never_pools_devices(self):
        self.assertTrue(evaluate(capture("bazzite"), capture("surface"))["pass"])
        for delta in [(7, 12), (5, 14)]:
            self.assertFalse(evaluate(capture("bazzite"), capture("surface", delta))["pass"])

    def test_nearest_rank(self):
        data = capture("bazzite").getvalue().splitlines()
        data[-5:] = [f"bazzite,240,{s},{s+20},{s+30}" for s in range(9500, 10000, 100)]
        self.assertTrue(evaluate(io.StringIO("\n".join(data)), capture("surface"))["pass"])
        data[-6] = "bazzite,240,9400,9420,9430"
        self.assertFalse(evaluate(io.StringIO("\n".join(data)), capture("surface"))["pass"])


if __name__ == "__main__":
    unittest.main()

"""Fixture and negative checks for the external scorer."""

import unittest
import numpy as np

from quality import area, cells, metrics


class DecoderTests(unittest.TestCase):
    def test_block_geometry_and_inverse(self):
        wire = "\x1b[?25l\x1b[0;38;5;196;48;5;21m▘\x1b[7m▘\x1b[0m\r\n\x1b[?25h"
        sample = cells(wire.encode(), 2, 1, "256")
        np.testing.assert_array_equal(sample[..., 0], [[255, 0, 0, 255], [0, 0, 255, 255]])
        np.testing.assert_array_equal(sample[..., 2], 255 - sample[..., 0])

    def test_reject_incomplete_or_mismatched_streams(self):
        for raw in ["", "\x1b[0m▄", "\x1b[38;2;1;1;1m▀", "  ", "\x1b[2J "]:
            with self.assertRaises(ValueError):
                cells(raw.encode(), 1, 1, "256")

    def test_area_handles_non_integral_scale(self):
        line = np.array([0., 6., 9.]).reshape(3, 1, 1)
        np.testing.assert_allclose(area(line, 2).flatten(), [2., 8.])

    def test_identity_vs_wrong_grid(self):
        image = np.zeros((8, 8, 3))
        image[:4, :, 1] = 255
        same = "\x1b[38;2;0;255;0m▀▀\x1b[0m\n".encode()
        psnr, similarity = metrics(image, same, 2, 1, "rgb")
        self.assertEqual(similarity, 1)
        self.assertGreater(psnr, 100)
        self.assertLess(metrics(image, b"  \n", 2, 1, "rgb")[1], 0.1)


if __name__ == "__main__":
    unittest.main()

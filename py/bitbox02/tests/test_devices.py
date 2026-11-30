# SPDX-License-Identifier: Apache-2.0

import unittest
from unittest import mock

from bitbox02.communication import devices


class TestDevices(unittest.TestCase):
    def test_get_any_bitbox02(self) -> None:
        for product in (
            devices.BITBOX02MULTI,
            devices.BITBOX02BTC,
            devices.BITBOX02PLUS_MULTI,
            devices.BITBOX02PLUS_BTC,
            devices.BITBOX03,
        ):
            with self.subTest(product=product):
                device = {
                    "vendor_id": 0x03EB,
                    "product_id": 0x2403,
                    "usage_page": 0xFFFF,
                    "interface_number": 0,
                    "product_string": product,
                    "serial_number": "",
                    "path": b"device",
                }
                with mock.patch.object(devices.hid, "enumerate", return_value=[device]):
                    self.assertEqual(devices.get_any_bitbox02(), device)

    def test_get_any_bitbox02_rejects_unrelated_devices(self) -> None:
        device = {
            "vendor_id": 0x03EB,
            "product_id": 0x2403,
            "usage_page": 0xFFFF,
            "interface_number": 0,
            "product_string": devices.BITBOX03,
        }
        for changes in (
            {"vendor_id": 0x0483},
            {"product_id": 0x5710},
            {"usage_page": 0xF1D0, "interface_number": 1},
            {"product_string": devices.BB02MULTI_BOOTLOADER},
            {"product_string": "Unknown"},
        ):
            with self.subTest(changes=changes):
                with mock.patch.object(
                    devices.hid, "enumerate", return_value=[{**device, **changes}]
                ):
                    with self.assertRaises(devices.NoneFoundException):
                        devices.get_any_bitbox02()

    def test_get_any_bitbox02_rejects_multiple_devices(self) -> None:
        detected = [
            {
                "vendor_id": 0x03EB,
                "product_id": 0x2403,
                "usage_page": 0xFFFF,
                "interface_number": 0,
                "product_string": product,
            }
            for product in (devices.BITBOX02MULTI, devices.BITBOX03)
        ]
        with mock.patch.object(devices.hid, "enumerate", return_value=detected):
            with self.assertRaises(devices.TooManyFoundException):
                devices.get_any_bitbox02()

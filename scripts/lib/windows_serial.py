"""Read selected ST-Link COM metadata without the slow PnP PowerShell provider."""
import argparse
import ctypes
import json
import re
import winreg

from timing_calibration import require

PORTS_CLASS = "{4d36e978-e325-11ce-bfc1-08002be10318}"


class DeviceTree:
    def __init__(self):
        self.api = ctypes.WinDLL("cfgmgr32.dll")
        word, ptr = ctypes.c_uint32, ctypes.POINTER(ctypes.c_uint32)
        signatures = {
            "CM_Locate_DevNodeW": [ptr, ctypes.c_wchar_p, word],
            "CM_Get_DevNode_Status": [ptr, ptr, word, word],
            "CM_Get_Parent": [ptr, word, word],
            "CM_Get_Device_ID_Size": [ptr, word, word],
            "CM_Get_Device_IDW": [word, ctypes.c_wchar_p, word, word],
        }
        for name, arguments in signatures.items():
            fn = getattr(self.api, name)
            fn.argtypes, fn.restype = arguments, word

    def describe(self, instance):
        dev = ctypes.c_uint32()
        result = self.api.CM_Locate_DevNodeW(ctypes.byref(dev), instance, 0)
        if result == 0x0D:  # CR_NO_SUCH_DEVNODE; NORMAL never admits phantom nodes.
            return None
        require(result == 0, "CM_Locate_DevNodeW failed: " + str(result))
        status, problem, parent, length = (ctypes.c_uint32() for _ in range(4))
        require(self.api.CM_Get_DevNode_Status(ctypes.byref(status), ctypes.byref(problem), dev, 0) == 0,
                "CM_Get_DevNode_Status failed")
        require(self.api.CM_Get_Parent(ctypes.byref(parent), dev, 0) == 0, "CM_Get_Parent failed")
        require(self.api.CM_Get_Device_ID_Size(ctypes.byref(length), parent, 0) == 0
                and 0 < length.value < 512, "invalid parent identifier size")
        text = ctypes.create_unicode_buffer(length.value + 1)
        require(self.api.CM_Get_Device_IDW(parent, text, length.value + 1, 0) == 0,
                "CM_Get_Device_IDW failed")
        return {"status": "OK" if status.value & 8 and not status.value & 0x400 else "NOT_STARTED_OR_PROBLEM",
                "parent": text.value, "devnode_status": status.value, "problem_code": problem.value}


def candidates(probe, port):
    require(re.fullmatch(r"0483:374[bB]:[0-9a-fA-F]{24}", probe)
            and re.fullmatch(r"COM[1-9][0-9]*", port), "invalid endpoint selector")
    root_path = r"SYSTEM\CurrentControlSet\Enum\USB"
    result = []
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, root_path) as usb:
        count = winreg.QueryInfoKey(usb)[0]
        require(count <= 1024, "USB registry branch limit")
        for index in range(count):
            group = winreg.EnumKey(usb, index)
            if not group.upper().startswith("VID_0483&PID_374B&MI_"):
                continue
            with winreg.OpenKey(usb, group) as branch:
                entries = winreg.QueryInfoKey(branch)[0]
                require(entries <= 512, "USB registry instance limit")
                for item in range(entries):
                    name = winreg.EnumKey(branch, item)
                    with winreg.OpenKey(branch, name) as device:
                        try:
                            with winreg.OpenKey(device, "Device Parameters") as parameters:
                                actual = winreg.QueryValueEx(parameters, "PortName")[0]
                            if actual != port:
                                continue
                            friendly = winreg.QueryValueEx(device, "FriendlyName")[0]
                            device_class = winreg.QueryValueEx(device, "ClassGUID")[0]
                        except FileNotFoundError:
                            continue
                    require(device_class.lower() == PORTS_CLASS, "selected node is not a serial port")
                    result.append({"instance": "USB\\" + group + "\\" + name,
                                   "friendly_name": friendly, "port": actual})
    return result


def inventory(probe, port, rows=None, tree=None):
    require(re.fullmatch(r"0483:374[bB]:[0-9a-fA-F]{24}", probe)
            and re.fullmatch(r"COM[1-9][0-9]*", port), "invalid endpoint selector")
    rows = candidates(probe, port) if rows is None else rows
    require(len(rows) <= 512, "serial candidate limit")
    tree = DeviceTree() if tree is None else tree
    result = []
    for row in rows:
        require(row["port"] == port, "registry candidate port mismatch")
        node = tree.describe(row["instance"])
        if node is not None:
            result.append({**row, **node, "provider": "registry-plus-cfgmgr32-normal"})
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--port", required=True)
    args = parser.parse_args()
    print(json.dumps(inventory(args.probe, args.port)))

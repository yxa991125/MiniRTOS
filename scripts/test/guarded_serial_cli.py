"""Offline PowerShell harness with guarded serial and upload commands."""
import base64
import json
import subprocess


class Tests:
    def cli(self, name, code, script_path=None):
        path = self.artifacts / ("load-cli-" + self.plan["profile"] + "-" + name)
        path.mkdir()
        script = script_path or self.root / "scripts/test/soak_default_app.ps1"
        prefix = "$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); "
        prefix += "$tokens=$null;$errors=$null;$a=[Management.Automation.Language.Parser]::ParseFile('" + str(script) + "',[ref]$tokens,[ref]$errors); "
        prefix += "if($errors.Count -or $a.Extent.Text -match '(?i)SerialPort.*::new'){throw 'unguarded syntax/serial constructor'}; "
        prefix += "function global:probe-rs {throw 'UNEXPECTED_PROBE'}; function global:powershell {throw 'UNEXPECTED_FLASH'}; function global:Start-Process {throw 'UNEXPECTED_PROCESS'}; "
        prefix += "function global:New-Object {if($args -contains 'System.IO.Ports.SerialPort'){throw 'OFFLINE_SERIAL_BOUNDARY'}; Microsoft.PowerShell.Utility\\New-Object @args}; "
        encoded = base64.b64encode((prefix + code).encode("utf-16le")).decode()
        args = [str(self.tools.powershell), "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-EncodedCommand", encoded]
        process = subprocess.run(args, capture_output=True, timeout=30, creationflags=subprocess.CREATE_NO_WINDOW)
        (path / "command.json").write_text(json.dumps(args), encoding="utf-8")
        (path / "stdout.log").write_bytes(process.stdout)
        (path / "stderr.log").write_bytes(process.stderr)
        return process, path

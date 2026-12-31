"""Exercise the Unix terminal prompt with an isolated, synthetic vault."""
import errno
import os
from pathlib import Path
import pty
import secrets
import select
import shutil
import tempfile


def check(exe, command, inputs, expected):
    pid, fd = pty.fork()
    if not pid:
        os.execv(exe, [str(exe), "auth", command, "--unlock"])
    output = bytearray()
    sent = 0
    try:
        while True:
            if not select.select([fd], [], [], 15)[0]:
                raise TimeoutError("Timed out waiting for CLI")
            try:
                block = os.read(fd, 4096)
            except OSError as e:
                if e.errno == errno.EIO:
                    break
                raise
            if not block:
                break
            output.extend(block)
            if sent < len(inputs) and output.count(b": ") > sent:
                os.write(fd, inputs[sent] + b"\n")
                sent += 1
    finally:
        os.close(fd)
        _, status = os.waitpid(pid, 0)
    assert sent == len(inputs) and all(value not in output for value in inputs)
    assert os.waitstatus_to_exitcode(status) == expected
    assert (b'unlock_failed_or_corrupt' if expected else b'"status":"ok"') in output


with tempfile.TemporaryDirectory() as temp:
    root = Path(temp)
    exe = root / "omnishop"
    shutil.copy("omnishop", exe)
    shutil.copytree("native", root / "native")
    password = secrets.token_hex(32).encode()
    check(exe, "init", [password, password], 0)
    check(exe, "list", [password], 0)
    check(exe, "list", [secrets.token_hex(32).encode()], 1)
    print("PASS private terminal, encrypted vault restart, wrong password")

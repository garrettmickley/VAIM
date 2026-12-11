#!/usr/bin/env python3
"""Sign release metadata for VAIM. Upload the packages before replacing the feed."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
from urllib.parse import urlsplit

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--key", required=True, type=Path, help="Private Ed25519 PEM (OpenSSL 3)")
parser.add_argument("--public-key", action="store_true", help="Print the public build setting and exit")
parser.add_argument("--version")
parser.add_argument("--output", type=Path)
parser.add_argument("--package", nargs=3, action="append", metavar=("TARGET", "FILE", "HTTPS_URL"))
args = parser.parse_args()
if args.public_key:
    der = subprocess.check_output(["openssl", "pkey", "-in", args.key, "-pubout", "-outform", "DER"])
    prefix = bytes.fromhex("302a300506032b6570032100")
    if len(der) != len(prefix) + 32 or not der.startswith(prefix):
        parser.error("Expected an Ed25519 key")
    print(base64.b64encode(der[len(prefix):]).decode())
    raise SystemExit
if not (args.version and args.output and args.package):
    parser.error("Supply --version, --output, and at least one --package")
packages = {}
suffixes = {"macos-aarch64": ".zip", "macos-x86_64": ".zip", "windows-x86_64": ".exe",
            "fedora-44-x86_64": ".rpm", "ubuntu-24.04-x86_64": ".deb", "ubuntu-24.04-aarch64": ".deb"}
for target, file, url in args.package:
    address = urlsplit(url)
    path = Path(file)
    if target not in suffixes or target in packages or path.suffix != suffixes[target]:
        parser.error(f"Invalid target, file type or duplicate: {target} {file}")
    if address.scheme != "https" or not address.hostname or address.username or address.password:
        parser.error("Expected a direct HTTPS package address")
    size = path.stat().st_size
    if not 0 < size <= 256 * 1024 * 1024:
        parser.error(f"Unexpected package size: {file}")
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    packages[target] = dict(url=url, size=size, sha256=digest.hexdigest())
payload = json.dumps(dict(version=args.version, packages=packages), separators=(",", ":")).encode()
with tempfile.TemporaryDirectory() as work:
    message = Path(work, "payload")
    message.write_bytes(payload)
    signature = subprocess.check_output(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", args.key, "-in", message])
envelope = dict(payload=base64.b64encode(payload).decode(), signature=base64.b64encode(signature).decode())
with tempfile.NamedTemporaryFile("w", dir=args.output.parent, delete=False) as out:
    if hasattr(os, "fchmod"):
        os.fchmod(out.fileno(), 0o644)
    json.dump(envelope, out)
    out.write("\n")
os.replace(out.name, args.output)

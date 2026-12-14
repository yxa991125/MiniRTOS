"""SHA-256 representation used in firmware receipts."""
import hashlib


def sha(data):
    return hashlib.sha256(data).hexdigest().upper()

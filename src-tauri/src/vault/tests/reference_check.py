import hashlib, struct, sys, json
from argon2.low_level import hash_secret_raw, Type
from cryptography.hazmat.primitives.kdf.hkdf import HKDF
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

v = dict(line.strip().split("=", 1) for line in open(sys.argv[1]) if "=" in line)
def hkdf(ikm, info, salt=None, algo=hashes.SHA256()):
    return HKDF(algorithm=algo, length=32, salt=salt, info=info).derive(ikm)

desc = bytes.fromhex(v["DESCRIPTOR_HEX"])
assert len(desc) == 131 and desc[:4] == b"NKZD" and desc[4] == 1 and desc[5] == 1
space_id = desc[6:22]; epoch = struct.unpack(">I", desc[22:26])[0]; assert desc[26] == 1
mem, ops, par = struct.unpack(">III", desc[27:39]); salt = desc[39:71]; nonce = desc[71:83]; wrapped = desc[83:131]
assert len(wrapped) == 48
pk = hash_secret_raw(b"vector password (synthetic)", salt, time_cost=ops, memory_cost=mem, parallelism=par, hash_len=32, type=Type.ID, version=19)
wk = hkdf(pk, b"nostuva/vault/v1/key-wrap-key")
space_key = AESGCM(wk).decrypt(nonce, wrapped, b"nostuva/vault/v1/key-wrap\0" + desc[:71])
assert space_key == bytes([0x11]) * 32, space_key.hex()
print("descriptor ok", mem, ops, par)

blob = bytes.fromhex(v["FULL_BLOB"])
assert blob[:4] == b"NKZB" and blob[4] == 1 and len(blob) == struct.unpack(">I", blob[37:41])[0] == 4096
bid = blob[21:37]
bk = hkdf(space_key, b"nostuva/vault/v1/blob-key\0" + space_id + struct.pack(">I", epoch) + bid)
plain = AESGCM(bk).decrypt(blob[41:53], blob[53:], b"nostuva/vault/v1/sealed-blob\0" + blob[:53])
hl = struct.unpack(">I", plain[:4])[0]; header = json.loads(plain[4:4+hl])
rest = plain[4+hl:]; bl = struct.unpack(">I", rest[:4])[0]; body = rest[4:4+bl]; pad = rest[4+bl:]
assert not any(pad) and len(plain) == 4096 - 53 - 16
assert header["content_hash"] == hashlib.sha256(body).hexdigest()
assert json.loads(body)["body"]["memory"]["title"] == "vector title"
print("blob ok", header["memory_id"], header["vector"], len(pad), "pad bytes")

obj = bytes.fromhex(v["FULL_OBJECT"])
assert obj[:4] == b"NKZO" and obj[4] == 1
oid = obj[21:37]; osalt = obj[37:53]; padded, chunks = struct.unpack(">QI", obj[53:65]); assert (padded, chunks) == (8192, 1)
ok = hkdf(space_key, b"nostuva/vault/v1/object-key\0" + space_id + oid + bytes([1]) + struct.pack(">I", epoch), salt=osalt)
nonce = struct.pack(">I", 0) + bytes([1]) + bytes(7)
aad = b"nostuva/vault/v1/object-chunk\0" + obj[:65] + struct.pack(">II", 0, 1) + bytes([1])
chunk = AESGCM(ok).decrypt(nonce, obj[65:], aad)
n = struct.unpack(">Q", chunk[:8])[0]; assert n == 5000 and not any(chunk[8+n:])
assert chunk[8:8+n] == bytes((i*31 % 251) for i in range(5000))
print("object ok", n)

gc = bytes.fromhex(v["FULL_GC"]); signer = gc[-172:]; body = gc[:-172]
assert body[:4] == b"NKZG" and len(signer) == 4+32+8+64+64
idx = struct.unpack(">I", signer[:4])[0]; dpub = signer[4:36]; created = struct.unpack(">q", signer[36:44])[0]; cert = signer[44:108]; sig = signer[108:]
master = Ed25519PublicKey.from_public_bytes(bytes.fromhex(v["MASTER_PUB"]))
master.verify(cert, dpub + struct.pack("<I", idx) + struct.pack("<q", created))
Ed25519PublicKey.from_public_bytes(dpub).verify(sig, b"nostuva/vault/v1/gc-list\0" + body)
count = struct.unpack(">I", body[29:33])[0]; assert count == 3 and len(body) == 33 + 48
print("gc ok", idx, count)

seed = b"vector seed (synthetic)"
okm = HKDF(algorithm=hashes.SHA512(), length=32, salt=b"memories_identity_v1", info=b"ed25519_master").derive(seed)
assert Ed25519PrivateKey.from_private_bytes(okm).public_key().public_bytes_raw().hex() == v["MASTER_PUB"]
print("master key derivation ok")

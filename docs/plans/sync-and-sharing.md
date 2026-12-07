# Sync & Sharing Architecture Plan

> **Historical plan.** For current same-user sync, use the
> [runtime flow](../agents/flows.md#8-sync) and the
> [sync v2 schema and protocol](sync-v2-schema.md). The app uses iroh and
> immutable causal versions. The earlier Automerge and Veilid designs below
> are retired. Cross-user sharing remains future work.
>
> The original plan designed sharing alongside same-user synchronization to
> avoid a later migration or breaking change. It excluded DRM-like restrictions.
> The sections below preserve that design and its rationale.

---

## Table of Contents

1. [Design Principles](#1-design-principles)
2. [Identity and Cryptographic Foundations](#2-identity-and-cryptographic-foundations)
3. [CRDT Data Model](#3-crdt-data-model)
4. [Transport Layer](#4-transport-layer)
5. [Multi-Device Sync — Primary Focus](#5-multi-device-sync--primary-focus)
6. [Cross-User Sharing — Future](#6-cross-user-sharing--future)
7. [External Memories Model](#7-external-memories-model)
8. [Schema Additions](#8-schema-additions)
9. [Implementation Phases](#9-implementation-phases)
10. [Technology Reference](#10-technology-reference)

---

## 1. Design Principles

These constraints are non-negotiable and drive every decision below.

- **Privacy by default.** No plaintext ever leaves a device. No third party — including relay
  infrastructure — can read content or infer who communicates with whom.
- **No single point of failure.** No server, relay node, or peer can permanently break
  synchronization. Every dependency has a fallback.
- **Conflict-free convergence.** Any two devices that eventually exchange data reach
  identical state. No manual conflict resolution is ever required of the user.
- **Data integrity.** Every change is signed by a key the recipient can verify. Tampered or
  replayed data is rejected before it touches the database.
- **Anti-surveillance.** At the network level, an adversary observing traffic must not be
  able to determine which identities are communicating or what topology exists between
  devices.
- **Async-first.** Real-time presence and live cursors are explicitly out of scope.
  Synchronization operates on the assumption that peers may be offline for extended
  periods. Data is never lost due to missed windows.
- **Local-first.** Every device is fully functional with zero network access. Sync is an
  enhancement, not a requirement.

---

## 2. Identity and Cryptographic Foundations

### 2.1 Master Keypair

Every account is anchored to a single **Ed25519 keypair**.

- The **private key is derived from a BIP-39 seed phrase** (24 words, 256 bits of entropy).
- The seed phrase is generated locally on first launch and never leaves the device in
  plaintext.
- The user is required to write the seed phrase down during onboarding. There is no
  cloud backup of this phrase. If lost, the identity cannot be recovered — a new identity
  must be created.
- From the seed phrase, the master private key is derived deterministically:

  ```
  master_seed    = BIP-39-mnemonic-to-seed(phrase, passphrase="")
  master_priv    = HKDF-SHA512(master_seed, salt="memories_identity_v1", info="ed25519_master")
  master_pub     = Ed25519-public(master_priv)
  identity       = did:key:z{base58btc(0xED01 || master_pub)}
  ```

  The `0xED01` multicodec prefix identifies the key type in the `did:key` format without
  requiring any resolver or registry.

- An **X25519 keypair** (used for ECDH key agreement in sharing) is derived from the same
  seed:

  ```
  x25519_priv = HKDF-SHA512(master_seed, salt="memories_identity_v1", info="x25519_master")
  x25519_pub  = X25519-public(x25519_priv)
  ```

### 2.2 Device Keys

Each physical device holds a **device-specific Ed25519 keypair** derived from the master
seed with a device index:

```
device_index   = monotonically increasing integer, stored in local DB
device_priv    = HKDF-SHA512(master_seed, info="device/{device_index}/ed25519")
device_pub     = Ed25519-public(device_priv)
```

The device key is used for:

- Signing Automerge change sets posted to the sync layer
- Transport-layer peer identification in the Veilid network

A **device certificate** is produced by signing `(device_pub, device_index, created_at)`
with the master private key. Any other device holding the same master identity can verify
the certificate and accept the device as trusted without out-of-band confirmation.

### 2.3 Sync Encryption Key

Data at rest in the sync layer (Veilid DHT) is encrypted symmetrically. The key is
derived from the master seed:

```
sync_enc_key = HKDF-SHA512(master_seed, info="sync/aes256gcm/v1")
```

All devices of the same account independently derive the identical key, so any device can
read any other device's sync blobs without a key exchange ceremony.

### 2.4 Identity URL (for Future Contact Pairing)

When cross-user sharing is implemented, users will need to exchange public keys once
before the first share. This is done via a **signed identity URL**:

```
memories://id/{base64url(x25519_pub)}?sig={base64url(sig)}&ts={unix_ms}&hint={veilid_routing}
```

Where `sig` is an Ed25519 signature over `(x25519_pub || ts)` made with `master_priv`.

**Why this is safe to share openly:** the X25519 public key is, by definition, public.
Intercepting the URL does not compromise security. The signature proves the URL was
genuinely issued by the holder of `master_priv` and is not stale (timestamp check).

**MITM key substitution defense:** after exchanging identity URLs, both apps compute and
display a short **key fingerprint** derived as:

```
fingerprint = first 20 bytes of SHA-256(alice_x25519_pub || bob_x25519_pub)
displayed   = base32-encode(fingerprint)  →  e.g. "AGTF-RWPM-KXQZ-HNVB-JLDY"
```

Both parties verbally or visually confirm the displayed code matches. If an attacker
substituted either key, the code will differ. Verification is optional but recommended for
high-trust relationships.

Identity URLs expire after **24 hours** (enforced by the receiving app checking `ts`).
This limits the replay window if a URL is leaked.

---

## 3. CRDT Data Model

### 3.1 Why Automerge-rs

**Automerge-rs** (the Rust port of Automerge) is chosen over Yjs/Yrs for the following
reasons:

| Property         | Automerge-rs                                 | Yrs (Yjs in Rust)        |
| ---------------- | -------------------------------------------- | ------------------------ |
| Data model       | Arbitrary JSON (maps, lists, text, counters) | Optimized for rich text  |
| Sync style       | Async batch sync                             | Designed for real-time   |
| Binary diff size | Compact change sets                          | Compact but text-focused |
| Change history   | Full auditable history                       | Optional                 |
| JSON support     | Native                                       | Requires adaptation      |
| Live cursors     | Not supported                                | Primary feature          |

The app's data is inherently JSON-structured: TipTap note bodies, space membership
sets, graph node positions, and edge sets. Automerge is a natural fit. Yjs is the right
tool when character-by-character live editing is required; it is not needed here.

### 3.2 Document Scope

**One Automerge document per Memory:**

- Contains: `title`, `body` (TipTap JSON as Automerge Text), `description`, `source_url`,
  `source_kind`, `payload_json`, `updated_at`
- Does not contain: attachments (too large), tags (live in SQLite joins), system metadata
- Identified by: `memory.id` (existing UUID)
- Stored in SQLite as: `memory_crdt_docs.automerge_state` (binary blob)

**One Automerge document per Space (graph/membership):**

- Contains: membership set `{memory_id → {added_at}}`, node positions
  `{memory_id → {x, y}}`, edge set `{edge_id → {source, target, label, deleted}}`
- Does not contain: memory content (that is in each memory's own document)
- Identified by: `space.id`
- Stored in SQLite as: `space_crdt_docs.automerge_state` (binary blob)

This separation ensures:

- A shared memory can be synced independently of any space
- A shared space only carries graph structure, not the full content of every memory in it
- Automerge history does not balloon with unrelated changes

### 3.3 Conflict Resolution by Data Type

| Data                    | Automerge type                      | Conflict behavior                                 |
| ----------------------- | ----------------------------------- | ------------------------------------------------- |
| Note title              | `Text`                              | Concurrent insertions merge by character position |
| Note body (TipTap JSON) | `Text`                              | Same as title                                     |
| Space member set        | `Map<id, {added_at}>`               | Add-wins: a memory added by any peer stays        |
| Member deletion         | Tombstone field in map entry        | Last-write-wins on `deleted_at`                   |
| Node position `{x, y}`  | `Map<id, {x, y}>`                   | Last-write-wins per node (acceptable)             |
| Edge set                | `Map<edge_id, {src, tgt, deleted}>` | Add-wins for new edges; LWW tombstone for removal |

### 3.4 Materialization

The Automerge document is the **source of truth for collaborative state**. SQLite columns
(`memories.body`, `memories.title`, etc.) are **materialized views** of the Automerge
document.

On every Automerge apply:

1. Read the final state of the Automerge document
2. Write the materialized values back to the relevant SQLite columns
3. The FTS5 trigger fires automatically, keeping search consistent

This means the existing UI and query layers require no changes — they continue reading from
SQLite as they do today.

---

## 4. Transport Layer

### 4.1 Transport Abstraction

The sync protocol is written against a **transport-agnostic trait** in Rust:

```rust
trait SyncTransport: Send + Sync {
    async fn send_blob(&self, peer: &PeerAddr, blob: &[u8]) -> Result<(), TransportError>;
    async fn recv_blob(&self) -> Result<(PeerAddr, Vec<u8>), TransportError>;
    async fn post_to_store(&self, key: StoreKey, value: &[u8]) -> Result<(), TransportError>;
    async fn fetch_from_store(&self, key: StoreKey) -> Result<Option<Vec<u8>>, TransportError>;
}
```

Two implementations exist: `LanTransport` and `VeilidTransport`. The sync engine selects
between them based on peer reachability. Swapping the underlying transport later (e.g.,
adding a Willow Protocol implementation) requires no changes to the sync logic.

### 4.2 LAN Fast Path

Used when two devices belonging to the same account are on the same local network.

**Discovery:** each device advertises a DNS-SD / mDNS service record:

```
Service type: _memories-sync._tcp.local
TXT record:
  account_fp = first 8 bytes of SHA-256(master_pub), hex-encoded
  device_pub = base64url(device_pub)
  version    = protocol version integer
```

A device receiving an advertisement checks `account_fp`. If it matches its own, it
initiates a direct connection.

**Transport:** QUIC over the local network interface. The QUIC connection is mutually
authenticated using the device certificates (both sides present their device cert signed by
the master key; both verify the peer's cert against the same master public key).

**Why QUIC and not TCP:**

- Multiplexed streams without head-of-line blocking
- Built-in connection migration (handles IP changes without reconnecting)
- Zero-RTT resumption for repeated syncs

**LAN sync is the preferred path.** It is fast, completely private (traffic never leaves
the local network), and has no dependency on external infrastructure.

### 4.3 Veilid — Internet Path

Used when devices are on different networks or the LAN path is unavailable.

**What Veilid provides:**

- **Onion-routed transport:** packets traverse multiple unrelated nodes. No single node
  observes both sender and receiver. An adversary watching the network cannot determine
  which two identities are communicating or whether a relationship exists.
- **DHT ValueStore:** a distributed key-value store where values persist even when the
  posting node goes offline. This is the mechanism for async store-and-forward.
- **Hole-punching:** direct peer-to-peer QUIC connections are attempted before falling back
  to routed traffic.
- **Rust library (`veilid-core`):** designed to be embedded in applications, fits
  naturally in the Tauri Rust backend.

**DHT key derivation for a user's sync root:**

```
veilid_dht_key = first 32 bytes of SHA-256(master_pub || "sync_root_v1")
```

Only the account owner can write to this key (writes are signed with `master_priv`). Any
device that knows `master_pub` can compute the DHT key and read from it.

**What is stored in the DHT:**

The DHT entry at the sync root is a small index document (signed, then encrypted with
`sync_enc_key`):

```json
{
  "schema": 1,
  "devices": [
    {
      "device_index": 0,
      "device_pub": "...",
      "head_change_hash": "...",
      "posted_at": 1234567890000
    }
  ],
  "attachment_manifests": ["veilid_content_addr_1", "veilid_content_addr_2"]
}
```

Actual Automerge binary change sets are posted as separate DHT subkeys referenced by
their content hash. This keeps the index small and enables incremental fetching.

**Veilid is a maturing project (0.x at time of writing).** The transport abstraction
described in 4.1 ensures that if Veilid is replaced or supplemented later, the sync
protocol is unaffected.

### 4.4 Path Selection Logic

```
on_sync_trigger():
  if lan_peer_discovered():
    use LanTransport → direct QUIC
  elif veilid_reachable():
    use VeilidTransport → onion-routed / DHT
  else:
    queue changes locally, retry on next network event
```

Queued changes are never discarded. They accumulate in the local `pending_sync_changes`
table and are flushed the next time a transport becomes available.

---

## 5. Multi-Device Sync — Primary Focus

### 5.1 Device Pairing via Seed Phrase

Adding a second device to an account:

1. **On the new device:** user selects "Add existing account" and enters the 24-word seed
   phrase.
2. The app derives `master_priv`, `master_pub`, `sync_enc_key`, and `x25519_priv`
   deterministically.
3. The new device generates its `device_index` (starts at 0 on first device; on
   subsequent devices, the index is the count of existing device entries found in the DHT
   index after initial sync).
4. The new device signs its `device_pub` with `master_priv` to produce its device
   certificate.
5. The new device reads the DHT index, fetches all Automerge change sets, and performs
   a full sync.
6. From this point the device is fully operational and participates in ongoing sync.

**No approval step is required on existing devices.** Any device that can present a
certificate signed by the correct `master_priv` is trusted. The seed phrase is the sole
authentication factor.

**Seed phrase security guidance surfaced in UI:**

- The phrase is shown once, with a copy button and a mandatory "I have written this down"
  confirmation.
- The app never stores the seed phrase in plaintext anywhere after the keypair is derived.
- If a user loses all devices and the seed phrase, the identity and all cross-device sync
  state are unrecoverable. Local SQLite data on surviving devices is unaffected.

### 5.2 What Synchronizes

| Data                                              | Synced  | Notes                                       |
| ------------------------------------------------- | ------- | ------------------------------------------- |
| `memories` content (title, body, etc.)            | ✅      | Via per-memory Automerge doc                |
| `memory_tags`                                     | ✅      | Serialized into Automerge doc               |
| `spaces` membership + graph layout                | ✅      | Via per-space Automerge doc                 |
| `memory_links` (global edges)                     | ✅      | Automerge list in a global graph doc        |
| `attachments` (binary blobs)                      | ✅ lazy | Metadata always; bytes on demand            |
| `reminders` / `todo_meta`                         | ✅      | Serialized into memory Automerge doc        |
| `enrichment_jobs` / `memory_signals`              | ❌      | Machine-local; re-runs per device           |
| `memory_auto_tags`                                | ❌      | Derived from signals; re-derives per device |
| `encrypted_memory_blobs`                          | ❌      | Space encryption is device-local            |
| `spaces.kdf_salt` / `spaces.encrypted_master_key` | ❌      | Space lock credentials are device-local     |

The locked-space encryption state is intentionally excluded. Each device maintains its own
lock/unlock state. If the user locks a space on one device, other devices are unaffected.
This is correct behavior: the lock is a local-at-rest protection mechanism, not a sync
property.

### 5.3 Attachment Sync

Attachments are identified by `content_hash` (SHA-256 of the raw bytes), which already
exists in the schema. This makes attachment transfer naturally content-addressed and
deduplicated.

**Sync flow for attachments:**

1. When a memory Automerge document contains a reference to an attachment hash, the
   receiving device checks whether that hash exists locally in `attachments`.
2. If missing, the device emits an attachment request over whichever transport is active.
3. The peer (or any caching device that has the blob) responds with the raw bytes.
4. The receiver verifies `SHA-256(bytes) == content_hash` before writing to disk and
   inserting into `attachments`.

For the Veilid path, attachment blobs are posted as separate DHT entries (or via direct
Veilid connection streams for large files) keyed by their content hash. This allows any
device to serve an attachment it holds, not just the device that originally ingested it.

### 5.4 Change Propagation Flow

```
User edits memory M on Device A:
  1. MemoryAutoSaver fires → updateMemory() writes to SQLite
  2. Automerge document for M is updated with the change
  3. Automerge produces a binary change set blob
  4. Blob is signed with device_A.priv
  5. Blob is encrypted with sync_enc_key (AES-256-GCM)
  6. Blob is stored in pending_sync_changes (local queue)

Sync worker runs:
  7. If LAN peer available:
       Send blob directly via QUIC to Device B
  8. Else:
       Post blob to Veilid DHT at content-addressed subkey
       Update DHT index to point to new head

Device B receives / polls:
  9. Fetches and decrypts blob
  10. Verifies Ed25519 signature against Device A's device_pub (from DHT index)
  11. Applies Automerge change set to local doc for memory M
  12. Materializes updated fields to SQLite
  13. FTS triggers fire; search stays consistent
  14. Posts its own pending changes back
```

### 5.5 Convergence Guarantee

Because Automerge is a CRDT, the following holds unconditionally:

> If Device A and Device B both receive the full set of change sets ever produced for a
> document, they will have identical document state, regardless of the order in which
> those change sets were applied.

There is no "last one wins" or "server decides" logic. Convergence is a mathematical
property of the data structure.

---

## 6. Cross-User Sharing — Future

This section is designed now to ensure the schema, identity model, and transport layer
are ready. Implementation follows the multi-device milestone.

### 6.1 The Fundamental Model

Cross-user sharing is **asymmetric and capability-based**:

- The **owner** (sharer) controls what is shared, with whom, and for how long.
- The **recipient** can read and, in collaborative spaces, contribute changes.
- The **owner's original data** remains untouched. Sharing creates a separate encrypted
  package. Locking or unlocking a space on the owner's device has no effect on the share.
- The **recipient never enters a password** to access shared content. Access is granted
  purely through possession of the capability.

### 6.2 ECDH Key Exchange — No Password for Recipients

Alice shares memory M with Bob. They have previously exchanged identity URLs and each
holds the other's `x25519_pub`.

```
Alice (owner) side:
  1. Generate ephemeral X25519 keypair: (eph_priv, eph_pub)
  2. shared_secret = X25519(eph_priv, bob.x25519_pub)
  3. share_key = HKDF-SHA256(shared_secret, salt=random_16_bytes,
                              info="memories_share_v1")
  4. Encrypt memory M content with share_key (AES-256-GCM)
     → encrypted_blob
  5. Sign capability token with master_priv (see §6.3)
  6. Post encrypted_blob to Veilid DHT at content-addressed key
  7. Send capability token to Bob (via Nostr DM or out-of-band)

Bob (recipient) side:
  1. Receive capability token
  2. Verify Alice's signature on capability token using alice.master_pub
  3. Compute: shared_secret = X25519(bob.x25519_priv, eph_pub)
  4. Derive: share_key = HKDF-SHA256(shared_secret, same salt from token,
                                      info="memories_share_v1")
  5. Fetch encrypted_blob from Veilid DHT (address from capability token)
  6. Decrypt → plaintext of memory M
```

The share link / capability token does **not contain `share_key`**. It contains only
`eph_pub` and the Veilid content address. Only Bob, holding `bob.x25519_priv`, can derive
`share_key`. An intercepted capability token is useless to anyone other than Bob.

### 6.3 Capability Token Structure

```json
{
  "schema": 1,
  "resource_type": "memory",
  "resource_id": "memory_uuid",
  "issuer_did": "did:key:z...",
  "recipient_did": "did:key:z...",
  "eph_pub": "base64url(eph_pub)",
  "kdf_salt": "base64url(salt)",
  "veilid_content_address": "...",
  "veilid_routing_hint": "...",
  "issued_at": 1234567890000,
  "expires_at": null,
  "is_original_locked": true,
  "sync_updates": true,
  "attachment_hashes": ["sha256:...", "sha256:..."],
  "issuer_signature": "base64url(Ed25519-sign(master_priv, canonical_json_of_above))"
}
```

**`is_original_locked`:** set to `true` if the shared memory belongs to a locked space on
the owner's device at the time of sharing. This flag is informational on the recipient's
side — it is displayed in the UI as "Encrypted on sender's device" with a lock icon. It
has no effect on decryption (the share package is always independently decryptable by the
recipient).

**`expires_at`:** `null` by default (permanent access). The owner sets an expiry only
when explicitly configuring the share. Once set, the recipient's app refuses to render or
decrypt content after the timestamp, and refuses to fetch new updates. The capability is
not technically self-destructing — a malicious client could ignore this — but honest
clients enforce it.

**`sync_updates`:** when `true`, the recipient's app subscribes to Automerge change sets
posted by the owner at the Veilid address. This enables the memory to stay synchronized
over time without the recipient having to re-fetch manually.

### 6.4 Sharing a Locked Space Memory

If memory M belongs to a locked space on the owner's device:

1. The owner must have the space unlocked in the current session (master key in
   `SESSION_KEYS`).
2. The app reads the plaintext of M using the existing unlock mechanism.
3. The plaintext is then re-encrypted with the ECDH `share_key` as described in §6.2.
4. The original `encrypted_memory_blobs` row and the space master key are never read
   by or transmitted to the recipient. The share is a completely separate encrypted
   artifact.

The owner's space remains exactly as locked or unlocked as it was. The share operation
has zero side effects on local encryption state.

### 6.5 Sharing a Space (Graph + Membership)

When a whole space is shared:

1. A separate per-space Automerge document (membership + graph layout) is packaged.
2. Each memory in the space retains its own independent Automerge document.
3. The capability token has `"resource_type": "space"` and lists the member memory IDs.
4. The recipient fetches the space graph document first, then lazily fetches individual
   memory documents as the user browses the space.
5. Both owner and recipient can post Automerge changes to the space graph document
   (adding edges, moving nodes). Changes are signed and verified, then merged by
   Automerge.

### 6.6 Attachment Loading in Shares

When a capability token includes `attachment_hashes`:

- **Metadata is always included** in the encrypted memory package (filename, MIME type,
  dimensions, byte size).
- **Bytes are fetched on demand.** The recipient's app requests the raw blob from the
  owner's Veilid address (or any device of the owner's account that holds the blob) only
  when the user opens or interacts with the attachment.
- The recipient verifies `SHA-256(received_bytes) == attachment_hash` before displaying
  or caching.
- Fetched attachment bytes are cached locally in the `external_attachment_cache` table
  (see §8) so subsequent opens do not require a network round-trip.

### 6.7 Revocation

The owner can revoke a share by:

1. Posting a signed revocation notice to the Veilid DHT at a well-known key derived from
   the share's `resource_id` and `recipient_did`.
2. Stopping renewal of the DHT entry for the encrypted blob (DHT entries have TTLs and
   will eventually expire if not renewed).

The recipient's app checks for revocation notices before each decryption. If a revocation
is found and the signature is valid, the external memory ref status is updated to
`revoked` and the content is no longer displayed.

**Honest limitation:** a recipient who cached the decrypted content before revocation
retains that plaintext. Revocation is effective for content not yet locally cached and
for future update blobs. This is an inherent property of any capability-based system
without a trusted online oracle.

---

## 7. External Memories Model

Received shared content is kept in a **separate namespace** from the user's own memories.
It never silently appears in the main feed.

### 7.1 Conceptual States

```
external_memory_refs.status:

  "active"       → capability valid, sync running if sync_updates=true
  "expired"      → expires_at timestamp has passed
  "revoked"      → owner posted revocation notice
  "integrated"   → user copied content into their own memories table
```

### 7.2 UI Treatment

- A dedicated **"Received"** section, visually distinct from the main masonry grid.
- Each received memory card displays:
  - A subtle "external" border or badge
  - Sender display name / truncated DID
  - 🔒 lock icon with tooltip `"Original is encrypted on sender's device"` if
    `is_original_locked = true`
  - ⏱ countdown label if `expires_at` is set and approaching
  - Sync status indicator (last synced timestamp or "up to date")
- Per-card actions:
  - **Import** — creates a copy in `memories` with origin metadata preserved
  - **Unsubscribe** — sets `sync_updates = false`, stops fetching updates
  - **Remove** — deletes the external ref and all cached content

### 7.3 Importing

When the user chooses to import an external memory:

1. A new row is inserted into `memories` with the memory's content.
2. `payload_json` of the imported memory includes:
   ```json
   {
     "imported_from_did": "did:key:z...",
     "share_id": "...",
     "imported_at": 1234567890000
   }
   ```
3. A system tag `#imported` is attached automatically.
4. The `external_memory_refs.status` is set to `integrated` and
   `integrated_memory_id` is set to the new memory's ID.
5. From this point the memory is fully owned by the user. It no longer receives
   updates from the original owner.

---

## 8. Schema Additions

All additions are new migration files. The `001_initial.sql` schema is untouched.

### 8.1 `002_crdt_sync.sql` — Multi-Device Sync Foundation

```sql
-- Per-device identity and certificate store
CREATE TABLE IF NOT EXISTS device_identity (
  id INTEGER PRIMARY KEY CHECK (id = 1), -- singleton row
  device_index INTEGER NOT NULL,
  master_pub BLOB NOT NULL, -- Ed25519 public key bytes
  device_pub BLOB NOT NULL, -- Ed25519 public key bytes
  device_cert BLOB NOT NULL, -- master_priv signature over device_pub
  x25519_pub BLOB NOT NULL,
  created_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000)
);

-- Automerge document state per memory
CREATE TABLE IF NOT EXISTS memory_crdt_docs (
  memory_id TEXT PRIMARY KEY,
  automerge_state BLOB NOT NULL, -- Automerge binary document state
  head_hash TEXT NOT NULL, -- hex hash of latest change set (for quick comparison)
  updated_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  FOREIGN KEY (memory_id) REFERENCES memories (id) ON DELETE CASCADE
);

-- Automerge document state per space (graph + membership only)
CREATE TABLE IF NOT EXISTS space_crdt_docs (
  space_id TEXT PRIMARY KEY,
  automerge_state BLOB NOT NULL,
  head_hash TEXT NOT NULL,
  updated_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  FOREIGN KEY (space_id) REFERENCES spaces (id) ON DELETE CASCADE
);

-- Graph edges (global, cross-space)
CREATE TABLE IF NOT EXISTS memory_links (
  id TEXT PRIMARY KEY DEFAULT (lower(hex (randomblob (16)))),
  source_memory_id TEXT NOT NULL,
  target_memory_id TEXT NOT NULL,
  link_type TEXT NOT NULL DEFAULT 'related',
  label TEXT,
  created_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  deleted_at INTEGER,
  FOREIGN KEY (source_memory_id) REFERENCES memories (id) ON DELETE CASCADE,
  FOREIGN KEY (target_memory_id) REFERENCES memories (id) ON DELETE CASCADE,
  UNIQUE (source_memory_id, target_memory_id)
);

CREATE INDEX IF NOT EXISTS idx_memory_links_source ON memory_links (source_memory_id);

CREATE INDEX IF NOT EXISTS idx_memory_links_target ON memory_links (target_memory_id);

CREATE INDEX IF NOT EXISTS idx_memory_links_deleted ON memory_links (deleted_at);

-- 2D node positions per space (for mind map view)
CREATE TABLE IF NOT EXISTS space_memory_layouts (
  space_id TEXT NOT NULL,
  memory_id TEXT NOT NULL,
  x REAL NOT NULL DEFAULT 0,
  y REAL NOT NULL DEFAULT 0,
  is_pinned INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  PRIMARY KEY (space_id, memory_id),
  FOREIGN KEY (space_id) REFERENCES spaces (id) ON DELETE CASCADE,
  FOREIGN KEY (memory_id) REFERENCES memories (id) ON DELETE CASCADE
);

-- Outbound sync change queue (survives app restarts)
CREATE TABLE IF NOT EXISTS pending_sync_changes (
  id TEXT PRIMARY KEY DEFAULT (lower(hex (randomblob (16)))),
  resource_type TEXT NOT NULL, -- 'memory' | 'space' | 'links'
  resource_id TEXT NOT NULL,
  change_blob BLOB NOT NULL, -- encrypted Automerge change set
  change_hash TEXT NOT NULL, -- for deduplication
  created_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000)
);

CREATE INDEX IF NOT EXISTS idx_pending_sync_created ON pending_sync_changes (created_at ASC);

-- Known peer devices (same account)
CREATE TABLE IF NOT EXISTS account_devices (
  device_index INTEGER PRIMARY KEY,
  device_pub BLOB NOT NULL,
  device_cert BLOB NOT NULL,
  last_seen_at INTEGER,
  veilid_routing_hint TEXT,
  added_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000)
);
```

### 8.2 `003_external_sharing.sql` — Cross-User Sharing (Future)

```sql
-- Contact book: trusted external identities
CREATE TABLE IF NOT EXISTS contacts (
  id TEXT PRIMARY KEY DEFAULT (lower(hex (randomblob (16)))),
  did TEXT NOT NULL UNIQUE, -- did:key:z...
  x25519_pub BLOB NOT NULL,
  display_name TEXT,
  fingerprint TEXT NOT NULL, -- first 20 bytes of SHA-256(our_pub || their_pub), base32
  verified INTEGER NOT NULL DEFAULT 0, -- 1 if fingerprint verbally confirmed
  veilid_routing_hint TEXT,
  added_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  updated_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000)
);

-- Outbound shares created by this user
CREATE TABLE IF NOT EXISTS outbound_shares (
  id TEXT PRIMARY KEY DEFAULT (lower(hex (randomblob (16)))),
  resource_type TEXT NOT NULL, -- 'memory' | 'space'
  resource_id TEXT NOT NULL,
  recipient_did TEXT NOT NULL,
  eph_pub BLOB NOT NULL, -- ephemeral X25519 public key used for this share
  kdf_salt BLOB NOT NULL,
  veilid_content_address TEXT,
  capability_token_json TEXT NOT NULL, -- full signed capability token
  is_original_locked INTEGER NOT NULL DEFAULT 0,
  sync_updates INTEGER NOT NULL DEFAULT 1,
  expires_at INTEGER, -- null = permanent
  revoked_at INTEGER,
  created_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  last_renewed_at INTEGER -- last time Veilid DHT entry was renewed
);

CREATE INDEX IF NOT EXISTS idx_outbound_shares_resource ON outbound_shares (resource_type, resource_id);

CREATE INDEX IF NOT EXISTS idx_outbound_shares_recipient ON outbound_shares (recipient_did);

-- Inbound external memory references
CREATE TABLE IF NOT EXISTS external_memory_refs (
  id TEXT PRIMARY KEY DEFAULT (lower(hex (randomblob (16)))),
  share_id TEXT NOT NULL UNIQUE,
  source_did TEXT NOT NULL,
  source_display_name TEXT,
  capability_token_json TEXT NOT NULL,
  veilid_content_address TEXT,
  is_original_locked INTEGER NOT NULL DEFAULT 0,
  sync_updates INTEGER NOT NULL DEFAULT 1,
  status TEXT NOT NULL DEFAULT 'active', -- active | expired | revoked | integrated
  integrated_memory_id TEXT,
  first_seen_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  last_synced_at INTEGER,
  expires_at INTEGER,
  FOREIGN KEY (integrated_memory_id) REFERENCES memories (id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_ext_memory_refs_status ON external_memory_refs (status);

CREATE INDEX IF NOT EXISTS idx_ext_memory_refs_source ON external_memory_refs (source_did);

-- Inbound external space references
CREATE TABLE IF NOT EXISTS external_space_refs (
  id TEXT PRIMARY KEY DEFAULT (lower(hex (randomblob (16)))),
  share_id TEXT NOT NULL UNIQUE,
  source_did TEXT NOT NULL,
  source_display_name TEXT,
  capability_token_json TEXT NOT NULL,
  veilid_content_address TEXT,
  is_original_locked INTEGER NOT NULL DEFAULT 0,
  sync_updates INTEGER NOT NULL DEFAULT 1,
  status TEXT NOT NULL DEFAULT 'active',
  integrated_space_id TEXT,
  first_seen_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  last_synced_at INTEGER,
  expires_at INTEGER,
  FOREIGN KEY (integrated_space_id) REFERENCES spaces (id) ON DELETE SET NULL
);

-- Materialized (decrypted) content for received external memories
CREATE TABLE IF NOT EXISTS external_memory_content (
  ref_id TEXT PRIMARY KEY,
  type TEXT NOT NULL,
  title TEXT,
  body TEXT,
  description TEXT,
  source_url TEXT,
  payload_json TEXT,
  automerge_state BLOB, -- kept for ongoing sync; null if not sync_updates
  materialized_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  FOREIGN KEY (ref_id) REFERENCES external_memory_refs (id) ON DELETE CASCADE
);

-- Cache for on-demand attachment bytes received in shares
CREATE TABLE IF NOT EXISTS external_attachment_cache (
  attachment_hash TEXT PRIMARY KEY, -- SHA-256 hex of raw bytes
  ref_id TEXT NOT NULL, -- which external memory this belongs to
  storage_relpath TEXT NOT NULL, -- path under app_local_data_dir/ext_attachments/
  mime_type TEXT NOT NULL,
  byte_size INTEGER NOT NULL,
  cached_at INTEGER NOT NULL DEFAULT (unixepoch () * 1000),
  FOREIGN KEY (ref_id) REFERENCES external_memory_refs (id) ON DELETE CASCADE
);

-- Revocation notices received from owners
CREATE TABLE IF NOT EXISTS share_revocations (
  share_id TEXT PRIMARY KEY,
  issuer_did TEXT NOT NULL,
  revoked_at INTEGER NOT NULL,
  signature BLOB NOT NULL -- Ed25519 signature over (share_id || revoked_at)
);
```

---

## 9. Implementation Phases

### Phase 1 — Identity & Key Infrastructure

**Deliverables:**

- First-launch seed phrase generation (BIP-39, 24 words)
- Deterministic derivation of `master_priv`, `master_pub`, `x25519_priv`, `x25519_pub`,
  `sync_enc_key` from seed
- `device_identity` table populated; device certificate generated and signed
- Seed phrase displayed once with mandatory confirmation step
- Account recovery flow: enter seed phrase → derive all keys → mark device as linked
- Migration `002_crdt_sync.sql`

**Rust modules:**

- `src-tauri/src/identity/` — key derivation, certificate generation
- `src-tauri/src/identity/seed.rs` — BIP-39 encoding/decoding
- `src-tauri/src/identity/keys.rs` — HKDF derivations, Ed25519 / X25519 wrappers

### Phase 2 — Automerge Integration

**Deliverables:**

- `automerge-rs` added as a dependency
- Automerge document created or loaded for each memory on open
- Existing `updateMemory()` path also updates the Automerge document
- Materialization path: Automerge → SQLite columns
- `memory_crdt_docs` and `space_crdt_docs` tables populated
- Automerge document for `memory_links` and `space_memory_layouts`

**Rust modules:**

- `src-tauri/src/sync/crdt.rs` — Automerge document management
- `src-tauri/src/sync/materialize.rs` — CRDT state → SQLite materialization
- `src-tauri/src/sync/mod.rs` — sync engine trait + orchestration

### Phase 3 — LAN Sync

**Deliverables:**

- mDNS/DNS-SD advertisement of `_memories-sync._tcp.local` with account fingerprint
- Peer discovery and connection via QUIC
- Mutual authentication using device certificates
- Automerge binary diff exchange protocol
- `pending_sync_changes` queue flush on successful connection
- Attachment transfer on demand over the same QUIC connection

**Rust modules:**

- `src-tauri/src/sync/transport/lan.rs` — mDNS, QUIC, cert verification
- `src-tauri/src/sync/transport/mod.rs` — `SyncTransport` trait
- `src-tauri/src/sync/queue.rs` — pending change queue management

### Phase 4 — Veilid Internet Sync

**Deliverables:**

- `veilid-core` embedded in Tauri backend
- DHT key derivation from `master_pub`
- Encrypted change set posting to Veilid DHT
- DHT index document structure (devices, head hashes, attachment manifest)
- Polling / subscription for inbound changes from other devices
- Automatic path selection: LAN preferred, Veilid fallback
- Attachment blob posting and retrieval via Veilid

**Rust modules:**

- `src-tauri/src/sync/transport/veilid.rs` — Veilid node lifecycle, DHT operations
- Update `src-tauri/src/lib.rs` to initialize Veilid node at startup

### Phase 5 — Cross-User Sharing (Future)

**Deliverables:**

- Contact management: identity URL generation, parsing, and fingerprint display
- ECDH share key derivation (`eph_priv`, `eph_pub`, `X25519`, `HKDF`)
- Capability token construction and Ed25519 signing
- Encrypted share package posting to Veilid DHT
- Outbound share management UI (shares list, expiry configuration, revocation)
- `003_external_sharing.sql` migration

**Rust modules:**

- `src-tauri/src/sharing/capability.rs` — token construction, signing, verification
- `src-tauri/src/sharing/ecdh.rs` — X25519 key agreement, HKDF derivation
- `src-tauri/src/commands/sharing.rs` — Tauri commands

### Phase 6 — External Memories UX (Future)

**Deliverables:**

- "Received" section in the app, visually distinct from main feed
- External memory card component with:
  - Sender identity display
  - `is_original_locked` lock icon + tooltip
  - Expiry countdown
  - Sync status
- Import flow: creates copy in `memories` with `#imported` tag and origin metadata
- On-demand attachment fetch and caching
- Revocation notice polling and status update

---

## 10. Technology Reference

| Concern              | Technology                                    | Notes                                        |
| -------------------- | --------------------------------------------- | -------------------------------------------- |
| Identity keypair     | Ed25519 (`ring` or `ed25519-dalek` crate)     | Already partially available in Tauri         |
| Key agreement        | X25519 (`x25519-dalek` crate)                 | Derived from same seed as Ed25519 key        |
| Key derivation       | HKDF-SHA512 (`hkdf` crate)                    | For all sub-key derivations from master seed |
| Seed phrase          | BIP-39 (`bip39` crate)                        | 24 words, 256 bits entropy                   |
| Symmetric encryption | AES-256-GCM (`aes-gcm` crate)                 | Already in codebase                          |
| CRDT engine          | `automerge` (Rust)                            | Per-memory and per-space documents           |
| LAN transport        | mDNS (`mdns-sd` crate) + QUIC (`quinn` crate) | Direct, never leaves LAN                     |
| Internet transport   | Veilid (`veilid-core` crate)                  | Onion-routed, DHT store-and-forward          |
| Local DB             | SQLite via `sqlx` + `tauri-plugin-sql`        | Unchanged from current architecture          |
| Content addressing   | SHA-256                                       | Already used for `attachments.content_hash`  |

### Key Properties Delivered

| Goal                        | How                                                                              |
| --------------------------- | -------------------------------------------------------------------------------- |
| Anti-surveillance           | Veilid onion routing hides communicating parties                                 |
| No SPOF                     | Veilid is a distributed network; LAN path has no external dependency             |
| E2E encryption              | Content encrypted before any transport; Veilid sees only ciphertext              |
| Conflict-free               | Automerge CRDT guarantees convergence for all collaborative state                |
| Async / offline             | Veilid DHT stores blobs until recipient fetches; no simultaneous online required |
| LAN speed                   | Direct QUIC bypasses Veilid entirely when on same network                        |
| No passwords for recipients | ECDH share key derivation; only recipient's private key can derive it            |
| `is_original_locked`        | Informational flag in capability token; no effect on share encryption            |
| Permanent access by default | `expires_at: null`; expiry is opt-in during share configuration                  |
| Per-memory Automerge        | Each memory is an independent CRDT document                                      |
| Per-space graph Automerge   | Space membership and layout are a separate CRDT document                         |
| Attachment on demand        | Metadata in share package; bytes fetched lazily by content hash                  |
| Seed phrase recovery        | BIP-39 24-word phrase deterministically derives all keys                         |
| Transport agnostic          | `SyncTransport` trait allows swapping Veilid for alternatives later              |

### Technologies to Monitor

- **Willow Protocol** — being designed for exactly this use case (private capability-based
  sync for small groups). Not production-ready at time of writing but architecturally
  superior to a custom Automerge + Veilid combination if it matures before Phase 5.
- **Automerge 3.x** — ongoing improvements to binary format size and sync efficiency.
- **`veilid-core` stability** — currently 0.x; monitor for API stability milestones before
  committing Phase 4 to a specific version.

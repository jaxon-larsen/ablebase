// Verify Tauri updater signatures, which are minisign Ed25519 signatures over
// the installer bytes. Production code only needs verification.
import { createHash, createPublicKey, verify } from "node:crypto";

const SPKI_PREFIX = Buffer.from("302a300506032b6570032100", "hex");

function decodeKeyBlob(encoded, label) {
  const text = encoded.includes("untrusted comment:")
    ? encoded
    : Buffer.from(encoded.trim(), "base64").toString("utf8");
  const lines = text.trim().split(/\r?\n/).filter(Boolean);
  const payload = lines.find(line => !line.startsWith("untrusted comment:") && !line.startsWith("trusted comment:"));
  if (!payload) throw new Error("Missing " + label + " payload");
  return { text, lines, blob: Buffer.from(payload, "base64") };
}

function ed25519Key(raw) {
  return createPublicKey({
    key: Buffer.concat([SPKI_PREFIX, raw]),
    format: "der",
    type: "spki",
  });
}

export function parsePublicKey(encoded) {
  const { blob } = decodeKeyBlob(encoded, "public key");
  if (blob.length !== 42) throw new Error("Invalid minisign public key length");
  const algorithm = blob.subarray(0, 2).toString("utf8");
  if (algorithm !== "Ed") throw new Error("Unsupported minisign public key algorithm " + algorithm);
  return { keyId: blob.subarray(2, 10), publicKey: blob.subarray(10) };
}

export function parseSignature(encoded) {
  const raw = encoded.trim();
  const text = raw.includes("untrusted comment:")
    ? raw
    : Buffer.from(raw, "base64").toString("utf8");
  const lines = text.trim().split(/\r?\n/);
  if (lines.length < 4) throw new Error("Incomplete minisign signature");
  const signature = Buffer.from(lines[1], "base64");
  const trusted = lines[2].startsWith("trusted comment: ")
    ? lines[2].slice("trusted comment: ".length)
    : null;
  if (trusted === null) throw new Error("Missing trusted comment");
  const global = Buffer.from(lines[3], "base64");
  if (signature.length !== 74 || global.length !== 64) {
    throw new Error("Invalid minisign signature length");
  }
  return {
    algorithm: signature.subarray(0, 2).toString("utf8"),
    keyId: signature.subarray(2, 10),
    signature: signature.subarray(10),
    trusted,
    global,
  };
}

export function verifyMinisign(message, signatureEncoded, publicKeyEncoded) {
  const key = parsePublicKey(publicKeyEncoded);
  const parsed = parseSignature(signatureEncoded);
  if (!parsed.keyId.equals(key.keyId)) throw new Error("Signature key id does not match the public key");
  const data = Buffer.isBuffer(message) ? message : Buffer.from(message);
  const signed = parsed.algorithm === "ED"
    ? createHash("blake2b512").update(data).digest()
    : parsed.algorithm === "Ed"
      ? data
      : null;
  if (!signed) throw new Error("Unsupported minisign signature algorithm " + parsed.algorithm);
  const pub = ed25519Key(key.publicKey);
  if (!verify(null, signed, pub, parsed.signature)) {
    throw new Error("Updater signature verification failed");
  }
  const globalMessage = Buffer.concat([parsed.signature, Buffer.from(parsed.trusted, "utf8")]);
  if (!verify(null, globalMessage, pub, parsed.global)) {
    throw new Error("Updater trusted comment verification failed");
  }
  return parsed.trusted;
}

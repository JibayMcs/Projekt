import type { LinkMessage } from '@projekt/core';

/** Taille maximale acceptée pour un paquet (un datagramme OSC du plugin fait quelques dizaines d'octets). */
const MAX_PACKET = 2048;

/** Chaîne OSC terminée par un zéro, alignée sur 4 octets. Renvoie la chaîne et l'offset suivant, ou null. */
function readString(buf: Buffer, offset: number): { value: string; next: number } | null {
  if (offset >= buf.length) return null;
  const end = buf.indexOf(0, offset);
  if (end < 0) return null;
  const next = (end + 4) & ~3; // zéro final inclus, aligné sur 4
  if (next > buf.length) return null;
  return { value: buf.toString('utf8', offset, end), next };
}

/**
 * Décode un message OSC 1.0 simple (types i, f, s). Renvoie null pour tout ce qui n'en est pas un :
 * bundles, paquets tronqués, types inconnus. Ne lève jamais d'exception.
 */
export function decodeOsc(buf: Buffer): LinkMessage | null {
  try {
    if (buf.length < 4 || buf.length > MAX_PACKET || buf.length % 4 !== 0) return null;
    if (buf[0] !== 0x2f) return null; // « / » : un bundle commence par « #bundle »
    const addr = readString(buf, 0);
    if (!addr) return null;
    // Sans liste de types, le message n'a pas d'arguments.
    if (addr.next >= buf.length) return { address: addr.value, args: [] };
    const tags = readString(buf, addr.next);
    if (!tags || !tags.value.startsWith(',')) return null;
    let offset = tags.next;
    const args: (number | string)[] = [];
    for (const t of tags.value.slice(1)) {
      if (t === 'i') {
        if (offset + 4 > buf.length) return null;
        args.push(buf.readInt32BE(offset));
        offset += 4;
      } else if (t === 'f') {
        if (offset + 4 > buf.length) return null;
        args.push(buf.readFloatBE(offset));
        offset += 4;
      } else if (t === 's') {
        const s = readString(buf, offset);
        if (!s) return null;
        args.push(s.value);
        offset = s.next;
      } else return null;
    }
    return { address: addr.value, args };
  } catch {
    return null;
  }
}

function pad(s: Buffer): Buffer {
  return Buffer.concat([s, Buffer.alloc(4 - (s.length % 4))]);
}

/**
 * Encode un message OSC 1.0 (script de test et tests).
 * Un nombre entier devient un `i`, un autre nombre un `f` ; `{ f: x }` force un flottant.
 */
export function encodeOsc(address: string, args: (number | string | { f: number })[]): Buffer {
  let tags = ',';
  const data: Buffer[] = [];
  for (const a of args) {
    if (typeof a === 'string') {
      tags += 's';
      data.push(pad(Buffer.from(a)));
    } else if (typeof a === 'number' && Number.isInteger(a)) {
      tags += 'i';
      const b = Buffer.alloc(4);
      b.writeInt32BE(a);
      data.push(b);
    } else {
      tags += 'f';
      const b = Buffer.alloc(4);
      b.writeFloatBE(typeof a === 'number' ? a : a.f);
      data.push(b);
    }
  }
  return Buffer.concat([pad(Buffer.from(address)), pad(Buffer.from(tags)), ...data]);
}

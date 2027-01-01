// Creates a 30 s MKV with silent audio tracks and the requested languages, to test their analysis.
// SECONDS=90 changes the length, CHAPTERS="Intro:5,Part 1:20" adds chapters and VOICE=voice.wav (16 kHz, 16 bits, mono) is repeated as sound.
// Usage: node mkv.mjs output.mkv "eng:BTM DTS-HD Master" "spa:BTM DTS 5.1"
import fs from 'node:fs';
const [out, ...tracks] = process.argv.slice(2);
const hex = (h) => Buffer.from(h, 'hex');
const el = (id, body) => { const n = Buffer.alloc(8); n.writeBigUInt64BE(BigInt(body.length)); n[0] = 1; return Buffer.concat([hex(id), n, body]); };
const u = (id, v) => { const b = Buffer.alloc(4); b.writeUInt32BE(v); return el(id, b); };
const s = (id, v) => el(id, Buffer.from(v));
const f = (id, v) => { const b = Buffer.alloc(8); b.writeDoubleBE(v); return el(id, b); };
const rate = 16000, step = 1000, seconds = +(process.env.SECONDS || 30);
const u8 = (id, v) => { const b = Buffer.alloc(8); b.writeBigUInt64BE(BigInt(v)); return el(id, b); };
const voice = process.env.VOICE ? fs.readFileSync(process.env.VOICE).subarray(44) : null;
const sound = (k) => { const b = Buffer.alloc(rate * 2); if (voice) for (let i = 0; i < b.length; i++) b[i] = voice[(k * b.length + i) % (voice.length & ~1)]; return b; };
const chapters = (process.env.CHAPTERS || '').split(',').filter(Boolean).map((c, i) => { const [name, at] = c.split(':'); return el('b6', Buffer.concat([u('73c4', i + 1), u8('91', at * 1e9), el('80', Buffer.concat([s('85', name), s('437c', 'spa')]))])); });
const entries = tracks.map((t, i) => { const [lang, name = ''] = t.split(':'); return el('ae', Buffer.concat([u('d7', i + 1), u('73c5', i + 1), u('83', 2), s('22b59c', lang), s('536e', name), s('86', 'A_PCM/INT/LIT'), el('e1', Buffer.concat([f('b5', rate), u('9f', 1), u('6264', 16)]))])); });
const clusters = Array.from({ length: seconds }, (_, k) => el('1f43b675', Buffer.concat([u('e7', k * step), ...tracks.map((_, i) => el('a3', Buffer.concat([Buffer.from([0x80 | (i + 1), 0, 0, 0x80]), sound(k)])))])));
fs.writeFileSync(out, Buffer.concat([
  el('1a45dfa3', Buffer.concat([u('4286', 1), u('42f7', 1), u('42f2', 4), u('42f3', 8), s('4282', 'matroska'), u('4287', 4), u('4285', 2)])),
  el('18538067', Buffer.concat([el('1549a966', Buffer.concat([u('2ad7b1', 1000000), f('4489', seconds * 1000), s('4d80', 'prueba'), s('5741', 'prueba')])), el('1654ae6b', Buffer.concat(entries)), ...(chapters.length ? [el('1043a770', el('45b9', Buffer.concat(chapters)))] : []), ...clusters])),
]));

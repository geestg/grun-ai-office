// Tes prompt Operations: salinan SOUL di template dan di profile.example.yaml harus sama,
// dan aturan yang lulus uji Tahap 3 (v4e sampai v4j) tidak boleh hilang tanpa sengaja.
// Jalankan: node --test rooms/operations-performance/prompts/
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (p) => readFileSync(new URL(p, import.meta.url), 'utf8');
const profile = JSON.parse(read('../profile.example.yaml'));
const block = read('./briefing-template.md').match(/````text\n([\s\S]*?)\n````/)[1];

test('soul di profile.example.yaml sama dengan blok prompt di briefing-template.md', () => {
  assert.equal(profile.soul, block);
});

test('prompt memuat aturan yang lulus uji v4e', () => {
  for (const s of [
    'Jangan memanggil alat untuk sapaan, konfirmasi',
    'memakai template briefing lengkap enam bagian',
    "Sumber data: \"<source>\"",
    'Jangan meminjam peran dari kasus lain.',
    'hanya untuk kasus yang masih terbuka',
    'Bagian 2 memuat setiap kasus yang punya derived.priority_rank',
    'termasuk "(sintetis)"',
    'Kamar dibersihkan ÷ stylist',
    'Aturan skor dan prioritas masih usulan, belum dikonfirmasi pemilik proses.',
  ]) assert.ok(block.includes(s), s);
});

test('prompt memuat aturan v4f–v4j untuk data turunan baru', () => {
  for (const s of [
    'Indikator: hanya dari derived.indicators.',
    'Status "historis": tulis angkanya dan label "historis, terakhir <waktu WITA>"',
    'tulis setiap butir derived.escalation kasus itu apa adanya di kolom [Usulan]',
    'bukan keputusan: tulis sebagai syarat di [Usulan]',
    'memakai tanda kutip lurus ("), bukan kutip lengkung',
    'tulis confirmed_note apa adanya',
    'jangan menyusun label konfirmasi sendiri',
    'bila derived.cases_section = 0, tulis derived.cases_confirmed_note apa adanya',
  ]) assert.ok(block.includes(s), s);
  assert.ok(!block.includes('Tulis 0 hanya jika sumber mengonfirmasi nol.'), 'aturan nol lama (v4e) masih ada');
  for (const h of ['## 1. Ringkasan harian', '## 2. Guest Happiness', '## 3. Check-out', '## 4. Kesiapan',
    '## 5. Indikator Operations', '## 6. Kekosongan data']) assert.ok(block.includes(h), h);
});

test('prompt tidak memuat data pribadi', () => {
  assert.doesNotMatch(block, /@[a-z0-9.-]+\.[a-z]{2,}/i);
  assert.doesNotMatch(block, /\+?\d[\d\s-]{8,}\d/);
});

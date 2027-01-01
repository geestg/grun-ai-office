// Cuplikan Google Hotels sintetis untuk uji: bentuknya sama dengan `backend/fixtures/google-hotels-snapshot.json`, dengan
// harga buatan. `gaps` berisi selisih persen setiap penjual terhadap Situs Resmi; `null` berarti penjual itu tidak tampil.
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const OFFICIAL = 1_000_000;
const sample = new URL('../../backend/fixtures/google-hotels-snapshot.json', import.meta.url);
const next = (date) => new Date(Date.parse(date) + 86400e3).toISOString().slice(0, 10);

export async function writePrices(folder, { night, gaps, fetched = `${new Date().toISOString().slice(0, 19)}Z` }) {
  const base = JSON.parse(await readFile(sample, 'utf8'));
  for (const [property, sellers] of Object.entries(gaps)) {
    const offer = (source, amount, more = {}) => ({ source, total_rate: { extracted_after_taxes_fees: amount }, ...more });
    const response = { ...base.response, name: `Grün ${property}`,
      search_metadata: { ...base.response.search_metadata, processed_at: fetched },
      search_parameters: { ...base.response.search_parameters, check_in_date: night, check_out_date: next(night) },
      featured_prices: [offer('Situs Resmi', OFFICIAL, { official: true })],
      prices: Object.entries(sellers).filter(([, gap]) => gap !== null).map(([seller, gap]) => offer(seller, OFFICIAL * (1 + gap / 100))) };
    await writeFile(join(folder, `${property}-${night}.json`), JSON.stringify({ property, check_in: night, fetched_at: fetched, response }));
  }
}
export const PRICES = {
  Uluwatu: { Agoda: -4, 'Booking.com': 1, Traveloka: 6 },
  Canggu: { Agoda: -12, 'Booking.com': -3, Traveloka: 2 },
  Ubud: { Agoda: 3, 'Booking.com': 5, Traveloka: 8 },
};

# Fixture sintetis

Semua file di folder ini sintetis. Isinya disalin dari repo backend `geestg/grun-ai-office` (milik Asus, hanya dibaca) pada commit `d6473a679695bfef39f77d94ce0044a377bfd800`, dan tidak berisi data bisnis.

| File | Asal di repo backend |
| --- | --- |
| `sales-marketing.json` | `backend/fixtures/hermes-sales-report.json` |
| `operations-performance.json` | `backend/fixtures/hermes-operations-report.json` |
| `operations-lengkap.json` | `rooms/operations-performance/fixtures/derived/lengkap.json` |
| `operations-gagal-dibaca.json` | `rooms/operations-performance/fixtures/derived/gagal-dibaca.json` |

Jika fixture di backend berubah, salin ulang dari SHA backend yang dipakai untuk pengujian. Tes kontrak (`test/backend-contract.test.js`) akan gagal bila isi fixture berbeda dari yang dilayani backend.

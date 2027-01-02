# Usulan: pembatasan toolset Operations lewat profile.example.yaml (draf; commit lokal saja di operations-performance)

## Masalah (T8, menguatkan T1 dan T3)
- Sesi GUI/webapp Hermes selalu menambahkan CLIENT_SURFACE_TOOLSETS = {project, desktop_ui, catalog} di luar
  platform_toolsets (gateway/session_policy.py, source 'gui'). Akibatnya profil Operations punya 13 tool:
  read_room_report, 10 tool desktop_ui (read_terminal, close_terminal, focus_pane, ...), manage_catalog, dan desktop_project.
- Pada 14 Des 11:00:56, Luna memanggil read_terminal setelah pesan salah tempel. Hasilnya galat; tidak ada data yang terbaca.
- platform_toolsets.cli/webapp/api_server = [grun_reports] sudah ada, tetapi tidak menutup jalur ini.

## Perbaikan yang diuji lokal [PENYIMPANGAN LOKAL] (home Operations, 14 Des 11:18)
- A: agent.disabled_toolsets = [desktop_ui, catalog, project]. Dikurangkan paling akhir di tingkat tool
  (tools/toolsets.py::_select_tool_names; agent/tool_snapshot.py: "disabled_toolsets still strips it").
- B (terpisah): tools.tool_search.enabled = off, sama dengan Sales di hermes/configure.py, supaya read_room_report
  langsung terlihat (T3).

## Perubahan di branch operations-performance (khusus ruang Operations)
- rooms/operations-performance/profile.example.yaml: kunci baru "hermes_config" berisi A dan B.

## Perlu kode bersama (untuk Asus, via PR draft ke rust-core; belum dikerjakan)
- hermes/configure.py saat ini hanya membaca id, label, webapp_port, dan soul. Usulan: deep-merge info.get("hermes_config")
  ke cfg per ruang. Ini juga bisa menggantikan cabang khusus Sales untuk tool_search.
- hermes/register_rooms.py (dipanggil launcher) belum menerapkan kunci ini ke home yang sudah ada. Pertimbangkan saat
  menyiapkan launcher satu ruang (proposal 2026-12-14-launcher-satu-ruang.md).
- Dampak ke Sales: tidak ada selama profile Sales tidak memuat hermes_config.
- Uji: npm test. Profil Operations: daftar tools di request dump hanya read_room_report; D9, D10a/b/c.

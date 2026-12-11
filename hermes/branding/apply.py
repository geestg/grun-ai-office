"""Apply the GRÜN identity to the pinned upstream Webapp sources."""
from pathlib import Path
import json
import subprocess
import sys

BRAND = "GRÜN Resort by Glen Situmorang"
ROOT = Path(__file__).resolve().parents[2]


def replace(path, old, new):
    text = path.read_text()
    if new in text:
        return
    if text.count(old) != 1:
        raise ValueError(f"Unexpected text in {path}")
    path.write_text(text.replace(old, new))


def main():
    if len(sys.argv) != 2:
        raise SystemExit("Usage: apply.py HERMES_CHECKOUT")
    source = Path(sys.argv[1]).resolve()
    pin = json.loads((ROOT / "hermes/config.example.yaml").read_text())["upstream_commit"]
    if subprocess.check_output(["git", "-C", str(source), "rev-parse", "HEAD"], text=True).strip() != pin:
        raise SystemExit("Hermes checkout does not match the Webapp pin.")
    desktop = source / "apps/desktop"
    replace(desktop / "index.html", "<title>Hermes</title>", f"<title>{BRAND}</title>")
    replace(desktop / "index.html", 'name="theme-color" content="#0a0a0a"',
            'name="theme-color" content="#F6F3EA"')
    index = desktop / "index.html"
    icons = index.read_text().replace(
        'type="image/png" sizes="180x180" href="/apple-touch-icon.png"',
        'type="image/jpeg" href="/grun-logo.jpg"',
    ).replace('type="image/svg+xml" href="/grun-icon.svg"',
              'type="image/jpeg" href="/grun-logo.jpg"'
    ).replace('rel="shortcut icon" href="/apple-touch-icon.png"',
              'rel="shortcut icon" href="/grun-logo.jpg"'
    ).replace('rel="shortcut icon" href="/grun-icon.svg"',
              'rel="shortcut icon" href="/grun-logo.jpg"')
    index.write_text(icons)
    (desktop / "public/grun-logo.jpg").write_bytes(
        (ROOT / "hermes/theme/grun-logo.jpg").read_bytes())
    replace(desktop / "src/i18n/en_boot.ts", "webappTitle: 'Sign in to Hermes'",
            f"webappTitle: '{BRAND}'")
    replace(desktop / "src/components/boot-failure-overlay.tsx",
            '<h2 className="text-[0.9375rem] font-semibold tracking-tight">{copy.webappTitle}</h2>',
            '<h2 className="rounded bg-[#F6F3EA] px-2 py-1 text-xl font-semibold leading-tight text-[#233D2E]">{copy.webappTitle}</h2>')
    replace(source / "hermes_cli/web_routers/webapp.py",
            'return _handoff_page(request, "Opening Hermes", "Opening Hermes Webapp…", _LAUNCH_SCRIPT)',
            f'return _handoff_page(request, "{BRAND}", "Membuka {BRAND}…", _LAUNCH_SCRIPT)')
    replace(desktop / "src/store/browser-tab-title.ts", "const APP_NAME = 'Hermes'",
            f"const APP_NAME = '{BRAND}'")
    tab_title = desktop / "src/store/browser-tab-title.ts"
    replace(tab_title, "import { normalizeProfileKey } from './profile'",
            "import { $activeGatewayProfile, $profiles, normalizeProfileKey, profileLabel } from './profile'")
    replace(tab_title,
            "[$focusedStoredSessionId, $sessions, $sessionTiles, $workspaceOwnerLabels],\n  (focused, sessions, tiles) => {\n    if (!focused) {\n      return ''\n    }",
            "[$focusedStoredSessionId, $sessions, $sessionTiles, $workspaceOwnerLabels, $activeGatewayProfile, $profiles],\n"
            "  (focused, sessions, tiles, _labels, active, profiles) => {\n"
            "    const label = (key?: string | null) => {\n"
            "      const match = profiles.find(entry => normalizeProfileKey(entry.name) === normalizeProfileKey(key))\n"
            "      return match?.display_name?.trim() ? profileLabel(match) : ''\n"
            "    }\n"
            "    if (!focused) return label(active)")
    replace(tab_title, "      return ''\n    }\n\n    const caption",
            "      return label(row?.profile ?? tile?.ownerProfile ?? active)\n    }\n\n    const caption")
    replace(tab_title, "return caption === title && profile !== 'default' ? `${caption} — ${profile}` : caption",
            "const room = label(row?.profile ?? tile?.ownerProfile ?? active)\n"
            "    if (room) return caption.includes(room) ? caption : `${caption} — ${room}`\n"
            "    return caption === title && profile !== 'default' ? `${caption} — ${profile}` : caption")
    composer = desktop / "src/app/chat/composer/hooks/use-composer-placeholder.ts"
    replace(composer, "import { $activeGatewayProfile } from '@/store/profile'",
            "import { $activeGatewayProfile, $profiles, normalizeProfileKey, profileLabel } from '@/store/profile'")
    replace(composer, "  const transition = useStore($backendTransitions)",
            "  const rooms = useStore($profiles)\n"
            "  const room = rooms.find(entry => normalizeProfileKey(entry.name) === normalizeProfileKey(profile ?? activeProfile))\n"
            "  const roomPlaceholder = redesign && room?.display_name?.trim() ? `Ask ${profileLabel(room)}` : null\n"
            "  const transition = useStore($backendTransitions)")
    replace(composer, ": (newcomerPlaceholder ?? restingPlaceholder)",
            ": (roomPlaceholder ?? newcomerPlaceholder ?? restingPlaceholder)")
    profile_store = desktop / "src/store/profile.ts"
    replace(profile_store,
            "  if (connectionId === LOCAL_CONNECTION_ID) {\n    const key = normalizeProfileKey(profile ?? $newChatProfile.get())",
            "  if (hostHas('tabStartupProfile')) return LOCAL_CONNECTION_ID\n\n"
            "  if (connectionId === LOCAL_CONNECTION_ID) {\n    const key = normalizeProfileKey(profile ?? $newChatProfile.get())")
    sessions = desktop / "src/app/session/hooks/use-session-actions/index.ts"
    replace(sessions, "          $connection.get()?.mode !== 'remote' &&\n          $profiles.get().filter",
            "          ($connection.get()?.mode !== 'remote' || window.hermesDesktop?.profile?.remember !== undefined) &&\n"
            "          $profiles.get().filter")
    canonical = desktop / "src/api/canonical-protocol.ts"
    replace(canonical, "  private creates = new Map<string, string>()",
            "  private grunSessionRoutes = new Map<string, string>()\n"
            "  private creates = new Map<string, string>()")
    replace(canonical,
            "    const prepared = this.preparePayload(method, params)",
            "    if ((method === 'prompt.submit' || method === 'session.resume' || method === 'session.activate') &&\n"
            "        typeof params.session_id === 'string') {\n"
            "      const owner = this.grunSessionRoutes.get(params.session_id)\n"
            "      if (owner && (!params.profile || params.profile === 'default')) params = { ...params, profile: owner }\n"
            "    }\n"
            "    const prepared = this.preparePayload(method, params)")
    replace(canonical,
            "    if (method === 'session.resume' || method === 'session.create' || method === 'session.activate') { return this.snapshotResult(value, params.profile) }",
            "    const room = canonicalProfile(params.profile)\n"
            "    if (room === 'sales-marketing' || room === 'operations-performance') {\n"
            "      const ids = method === 'session.active_list' && Array.isArray(value.sessions)\n"
            "        ? value.sessions.map((session: { id?: unknown }) => session.id)\n"
            "        : ['session.create', 'session.resume', 'session.activate'].includes(method)\n"
            "          ? [value.session_id, value.stored_session_id] : []\n"
            "      for (const id of ids) {\n"
            "        if (typeof id !== 'string' || this.grunSessionRoutes.has(id)) continue\n"
            "        if (this.grunSessionRoutes.size >= 2048) {\n"
            "          const oldest = this.grunSessionRoutes.keys().next().value\n"
            "          if (oldest) this.grunSessionRoutes.delete(oldest)\n"
            "        }\n"
            "        this.grunSessionRoutes.set(id, room)\n"
            "      }\n"
            "    }\n"
            "    if (method === 'session.resume' || method === 'session.create' || method === 'session.activate') { return this.snapshotResult(value, params.profile) }")
    agent_row = desktop / "src/app/chat/sidebar/portal/portal-agent-groups.tsx"
    replace(agent_row, "import { $activeGatewayProfile } from '@/store/profile'",
            "import { $activeGatewayProfile, selectProfile } from '@/store/profile'")
    replace(agent_row, "            fallbackSummary={summary}\n            summary={collapsedRollup}",
            "            fallbackSummary={summary}\n"
            "            onOpen={['Sales & Marketing', 'Operations & Performance'].includes(agent.label)\n"
            "              ? () => selectProfile(agent.targetProfile || agent.profile)\n"
            "              : undefined}\n"
            "            summary={collapsedRollup}")
    nav = desktop / "src/app/chat/sidebar/simplified-global-nav.tsx"
    replace(nav, '>Hermes Agent</span>', f'>{BRAND}</span>')
    replace(desktop / "src/i18n/en.ts", "appName: 'Hermes', // Update-status",
            f"appName: '{BRAND}', // Update-status")
    style = desktop / "src/styles.css"
    text = style.read_text()
    if "\n@import './grun.css';" in text:
        style.write_text(text.replace("\n@import './grun.css';", ""))
    for name in ("grun.ts", "grun.css"):
        (desktop / "src/themes" / name).write_bytes((ROOT / "hermes/theme" / name).read_bytes())

    presets = desktop / "src/themes/presets.ts"
    replace(presets, "export const BUILTIN_THEMES", "import { grunTheme } from './grun'\n\nexport const BUILTIN_THEMES")
    replace(presets, "  portal: portalTheme,", "  grun: grunTheme,\n  portal: portalTheme,")
    replace(presets, "return portalShell ? PORTAL_SKIN_NAME : DEFAULT_SKIN_NAME",
            "return portalShell ? grunTheme.name : DEFAULT_SKIN_NAME")
    replace(desktop / "src/themes/context.tsx",
            "value === 'light' || value === 'dark' || value === 'system' ? value : 'system'",
            "value === 'light' || value === 'dark' || value === 'system' ? value : 'light'")
    replace(index, """const dark = window.matchMedia('(prefers-color-scheme: dark)').matches
            bg = dark ? '#111111' : '#f7f7f7'
            scheme = dark ? 'dark' : 'light'""", """bg = '#F6F3EA'
            scheme = 'light'""")
    first_run = desktop / "src/app/discovery/first-time-copy.ts"
    text = first_run.read_text()
    english, other_locales = text.split("const fr: FirstTimeCopy", 1)
    for old, new in (("eyebrow: 'Hermes Agent'", "eyebrow: 'GRÜN AI Office'"),
                     ("title: 'Welcome to Hermes'", f"title: 'Welcome to {BRAND}'"),
                     ("title: 'Welcome to Hermes Agent'", "title: 'Welcome to GRÜN AI Office'"),
                     ("titlePortal: 'Welcome to Hermes Portal'", "titlePortal: 'Welcome to GRÜN AI Office'"),
                     ("placeholderIdeas: 'Give Hermes a task'", "placeholderIdeas: 'Give GRÜN AI Office a task'")):
        english = english.replace(old, new, 1)
    first_run.write_text(english + "const fr: FirstTimeCopy" + other_locales)
    replace(desktop / "src/i18n/en.ts", "'Give Hermes a task'", "'Give GRÜN AI Office a task'")
    replace(desktop / "src/store/profile.ts", "DEFAULT_AGENT_DISPLAY_NAME = 'Hermes'",
            "DEFAULT_AGENT_DISPLAY_NAME = 'GRÜN AI Office'")
    statusbar = desktop / "src/app/shell/hooks/use-statusbar-items.tsx"
    statusbar_text = statusbar.read_text()
    browser_import = "import { isBrowserHostedDesktop } from '@/lib/platform'\n"
    if browser_import not in statusbar_text:
        statusbar.write_text(browser_import + statusbar_text)
    replace(statusbar, """      clientVersionItem,
      ...(backendVersionItem ? [backendVersionItem] : [])""",
            """      ...(isBrowserHostedDesktop()
        ? []
        : [clientVersionItem, ...(backendVersionItem ? [backendVersionItem] : [])])""")



if __name__ == "__main__":
    main()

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

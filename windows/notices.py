"""Write the license texts of every crate linked into the Windows app.

python windows/notices.py <output>
"""
import json, subprocess, sys
from pathlib import Path

manifest = Path(__file__).resolve().with_name('Cargo.toml')
data = json.loads(subprocess.run(
    ['cargo', 'metadata', '--locked', '--format-version', '1', '--manifest-path', str(manifest),
     '--filter-platform', 'x86_64-pc-windows-gnu'], check=True, capture_output=True, encoding='utf-8').stdout)
packages = {p['id']: p for p in data['packages']}
nodes = {n['id']: n for n in data['resolve']['nodes']}
root = data['resolve']['root']
linked, queue = set(), [root]
while queue:
    current = queue.pop()
    if current not in linked:
        linked.add(current)
        queue += [d['pkg'] for d in nodes[current]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
linked.remove(root)

parts, missing = ['Air Relay uses the following third-party software.\n'], []
for package in sorted((packages[i] for i in linked), key=lambda p: (p['name'], p['version'])):
    parts.append(f"{'=' * 72}\n{package['name']} {package['version']}\n"
                 f"License: {package['license'] or 'see below'}\n{package['repository'] or ''}\n")
    folder = Path(package['manifest_path']).parent
    files = sorted(f for f in folder.iterdir()
                   if f.is_file() and f.name.upper().startswith(('LICENSE', 'LICENCE', 'COPYING', 'NOTICE', 'COPYRIGHT')))
    if not files:
        missing.append(package['name'])
        parts.append(f"Authors: {', '.join(package['authors']) or 'see repository'}\n")
    parts += [f"--- {f.name}\n{f.read_text(encoding='utf-8', errors='replace')}\n" for f in files]
if 'nnnoiseless' in missing:
    raise SystemExit('The nnnoiseless license text is required for binary releases')
Path(sys.argv[1]).write_text('\n'.join(parts), encoding='utf-8')
print(f'{len(linked)} crates, no license file in: {", ".join(missing) or "none"}')

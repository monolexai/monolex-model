#!/usr/bin/env python3
"""Assemble the offline HTML on an authorized build host; no package dependencies."""
import argparse
import base64
import hashlib
import json
from pathlib import Path


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def embedded(value):
    return json.dumps(value, ensure_ascii=False, separators=(',', ':')).replace('<', '\\u003c')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--wasm', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--source-label', required=True)
    parser.add_argument('--source-revision', required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parent.parent
    seed = json.loads((root / 'examples/single-display.json').read_text())
    inputs = sorted(root.glob('crates/model-core/src/*.rs')) + sorted(root.glob('crates/model-web/src/*.rs')) + sorted(root.glob('web/*')) + sorted(root.glob('crates/*/Cargo.toml')) + [root / 'Cargo.toml', root / 'Cargo.lock', root / 'scripts/build_simulator.py', root / 'scripts/test_simulator.cjs', root / 'examples/single-display.json']
    inputs = [p for p in inputs if not any(part.startswith('._') for part in p.parts)]
    meta = {
        'schema': 'monolex-model.simulator-build.v1', 'source_label': args.source_label,
        'source_repository': 'https://github.com/monolexai/monolex-model',
        'source_revision': args.source_revision,
        'engine': 'monolex-model-core via monolex-model-web / wasm32-unknown-unknown',
        'state_schema': 3, 'single_active_display': True, 'wasm_sha256': sha(args.wasm), 'native_connections': 0,
        'sources': {str(p.relative_to(root)): sha(p) for p in inputs if p.is_file()},
    }
    html = (root / 'web/simulator.template.html').read_text()
    replacements = {
        '/*__STYLE__*/': (root / 'web/simulator.css').read_text(),
        '/*__SCRIPT__*/': (root / 'web/simulator.js').read_text(),
        '/*__WASM__*/': base64.b64encode(args.wasm.read_bytes()).decode('ascii'),
        '/*__SEED__*/': embedded(seed), '/*__META__*/': embedded(meta),
    }
    for marker, value in replacements.items():
        if html.count(marker) != 1:
            raise ValueError('Expected one template marker: ' + marker)
        html = html.replace(marker, value)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(html, encoding='utf-8')
    meta['html_sha256'] = sha(args.output)
    meta['html_bytes'] = args.output.stat().st_size
    args.output.with_suffix('.manifest.json').write_text(json.dumps(meta, ensure_ascii=False, indent=2) + '\n')
    print(json.dumps({'output': str(args.output), 'html_sha256': meta['html_sha256'], 'bytes': meta['html_bytes']}))


if __name__ == '__main__':
    main()
